//! Tray icon, native menu, compact popover and the close-window behaviour.
//!
//! The popover is a second webview of the same app that only reads the snapshot the Rust runtime
//! already keeps: there is no second collection loop and no secret in it. Windows gets the popover;
//! elsewhere (Linux) tray click events are not reliably delivered, so the native menu is the only
//! entry point and no custom window is created.
use crate::{
    model::{CloseAction, UiPrefs, close_action},
    placement::{Rect, popover_position},
    runtime::Runtime,
};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder,
    Window, WindowEvent,
    menu::{MenuBuilder, MenuItemBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

pub const POPOVER: &str = "tray";
const TRAY_ID: &str = "zanryo";
const WIDTH: f64 = 360.0;
const MIN_HEIGHT: f64 = 170.0;
const MAX_HEIGHT: f64 = 560.0;
const MARGIN: f64 = 8.0;
/// A blur this close before the press began still counts as caused by that press: Windows may move
/// focus away from the popover just before the tray reports the button going down.
const PRESS_SLACK: Duration = Duration::from_millis(150);
/// Without a recorded press, a click that follows a blur-hide by less than this is the click that
/// dismissed the popover.
const REOPEN_GUARD: Duration = Duration::from_millis(350);
/// The release that ends a double click is ignored if it comes within this delay.
const DOUBLE_TAIL: Duration = Duration::from_secs(2);

/// Whether this platform gets the custom popover. Linux has no reliable tray click events.
pub const fn popover_supported() -> bool {
    cfg!(windows)
}

#[derive(Default)]
struct Popover {
    anchor: Option<Rect>,
    height: f64,
    blurred_at: Option<Instant>,
    /// Last left press on the tray icon.
    pressed_at: Option<Instant>,
    /// Last left double click, until the release that ends it.
    double_at: Option<Instant>,
    /// The window was just created: it is shown once its page says it is ready.
    pending: bool,
    tooltip: String,
}

/// Mirrors the persisted preferences in atomics so the synchronous window-event handler never
/// has to wait on the runtime lock, and records whether a tray icon really exists.
pub struct TrayState {
    pub close_to_tray: AtomicBool,
    pub notice_seen: AtomicBool,
    pub available: AtomicBool,
    popover: Mutex<Popover>,
}
impl TrayState {
    pub fn new(prefs: &UiPrefs) -> Self {
        Self {
            close_to_tray: AtomicBool::new(prefs.close_to_tray()),
            notice_seen: AtomicBool::new(prefs.close_notice_seen),
            available: AtomicBool::new(false),
            popover: Mutex::new(Popover {
                height: 300.0,
                ..Default::default()
            }),
        }
    }
    fn lock(&self) -> std::sync::MutexGuard<'_, Popover> {
        self.popover.lock().unwrap_or_else(|e| e.into_inner())
    }
}

pub fn init(app: &AppHandle) -> tauri::Result<()> {
    let popover = popover_supported();
    let open = MenuItemBuilder::with_id("open", "Ouvrir Zanryo").build(app)?;
    let quit = MenuItemBuilder::with_id("quit", "Quitter Zanryo").build(app)?;
    let menu = MenuBuilder::new(app)
        .item(&open)
        .separator()
        .item(&quit)
        .build()?;
    // Dedicated asset: the bare mark without background, cropped tight so it reads at 16–24 px.
    // The application icon (icons/icon.*) is untouched.
    let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png"))?;
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip("Zanryo")
        .menu(&menu)
        // Without a popover the menu is the whole interface, so any click opens it.
        .show_menu_on_left_click(!popover)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_main(app),
            "quit" => app.exit(0),
            _ => {}
        });
    if popover {
        // One click toggles the popover; a double click toggles the main window. Windows reports a
        // double click as press, release, double click, release: the last release is not a click.
        builder = builder.on_tray_icon_event(|tray, event| {
            let app = tray.app_handle().clone();
            match event {
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Down,
                    ..
                } => app.state::<TrayState>().lock().pressed_at = Some(Instant::now()),
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    rect,
                    ..
                } => {
                    let (position, size) = (
                        rect.position.to_physical::<i32>(1.0),
                        rect.size.to_physical::<i32>(1.0),
                    );
                    let icon = Rect {
                        x: position.x,
                        y: position.y,
                        w: size.width,
                        h: size.height,
                    };
                    // Window creation waits for the main thread, which is the one running this handler.
                    tauri::async_runtime::spawn(async move { toggle(&app, icon) });
                }
                TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                } => {
                    app.state::<TrayState>().lock().double_at = Some(Instant::now());
                    tauri::async_runtime::spawn(async move { toggle_main(&app) });
                }
                _ => {}
            }
        });
    }
    builder.build(app)?;
    app.state::<TrayState>()
        .available
        .store(true, Ordering::SeqCst);
    Ok(())
}

pub fn show_main(app: &AppHandle) {
    hide_popover(app, false);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Double click: opens the main window, or hides it to the tray when it is already open. The popover
/// opened by the first click of the double click is closed, even if it is still loading.
fn toggle_main(app: &AppHandle) {
    app.state::<TrayState>().lock().pending = false;
    hide_popover(app, false);
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let open = window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false);
    if open {
        let _ = window.hide();
    } else {
        show_main(app);
    }
}

/// The release that ends a double click belongs to it, not to a new click.
fn ends_double_click(double_at: Option<Instant>, now: Instant) -> bool {
    double_at.is_some_and(|at| now.saturating_duration_since(at) < DOUBLE_TAIL)
}

/// The popover lost focus because of this very press on the tray icon: the click closed it and must
/// not reopen it, however long the button was held.
fn dismissed_by_press(
    blurred_at: Option<Instant>,
    pressed_at: Option<Instant>,
    now: Instant,
) -> bool {
    let Some(blurred) = blurred_at else {
        return false;
    };
    match pressed_at {
        Some(pressed) => blurred + PRESS_SLACK >= pressed,
        None => now.saturating_duration_since(blurred) < REOPEN_GUARD,
    }
}

fn toggle(app: &AppHandle, icon: Rect) {
    let state = app.state::<TrayState>();
    let now = Instant::now();
    let (blurred_at, pressed_at, double_at) = {
        let mut popover = state.lock();
        (
            popover.blurred_at,
            popover.pressed_at,
            popover.double_at.take(),
        )
    };
    if ends_double_click(double_at, now) {
        return;
    }
    if let Some(window) = app.get_webview_window(POPOVER) {
        if window.is_visible().unwrap_or(false) {
            hide_popover(app, false);
            return;
        }
        if dismissed_by_press(blurred_at, pressed_at, now) {
            return;
        }
        state.lock().anchor = Some(icon);
        let _ = place_and_show(app);
        return;
    }
    {
        let mut popover = state.lock();
        popover.anchor = Some(icon);
        popover.pending = true;
    }
    let built = WebviewWindowBuilder::new(app, POPOVER, WebviewUrl::App("tray".into()))
        .title("Zanryo")
        .inner_size(WIDTH, 300.0)
        .decorations(false)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .shadow(true)
        .visible(false)
        .background_color(tauri::window::Color(16, 17, 22, 255))
        .build();
    match built {
        Ok(window) => round_corners(&window),
        Err(_) => state.lock().pending = false,
    }
}

/// Windows 11 rounds the popover like its own flyouts and drops the grey 1 px frame it draws
/// around undecorated windows; the native shadow stays. Older Windows ignores both attributes.
#[cfg(windows)]
fn round_corners(window: &tauri::WebviewWindow) {
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
        DwmSetWindowAttribute,
    };
    let Ok(hwnd) = window.hwnd() else {
        return;
    };
    let corner = DWMWCP_ROUND;
    let border = DWMWA_COLOR_NONE;
    // SAFETY: the handle belongs to a live window and each value outlives its call.
    unsafe {
        DwmSetWindowAttribute(
            hwnd.0 as _,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&raw const corner).cast(),
            size_of_val(&corner) as u32,
        );
        DwmSetWindowAttribute(
            hwnd.0 as _,
            DWMWA_BORDER_COLOR as u32,
            (&raw const border).cast(),
            size_of_val(&border) as u32,
        );
    }
}

#[cfg(not(windows))]
fn round_corners(_: &tauri::WebviewWindow) {}

/// The popover page calls this once mounted: the window is then shown with its content ready.
pub fn ready(app: &AppHandle) {
    let pending = std::mem::take(&mut app.state::<TrayState>().lock().pending);
    if pending {
        let _ = place_and_show(app);
    }
}

pub fn resize(app: &AppHandle, height: f64) {
    if !height.is_finite() {
        return;
    }
    let visible = {
        let state = app.state::<TrayState>();
        state.lock().height = height.clamp(MIN_HEIGHT, MAX_HEIGHT);
        app.get_webview_window(POPOVER)
            .is_some_and(|w| w.is_visible().unwrap_or(false))
    };
    // The bottom edge stays anchored to the icon: placement is recomputed, never just resized.
    if visible {
        let _ = place_and_show(app);
    }
}

fn place_and_show(app: &AppHandle) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window(POPOVER) else {
        return Ok(());
    };
    let (anchor, height) = {
        let state = app.state::<TrayState>();
        let popover = state.lock();
        (popover.anchor, popover.height)
    };
    let center = anchor.map(|a| (a.x + a.w / 2, a.y + a.h / 2));
    let monitor = center
        .and_then(|(x, y)| {
            app.monitor_from_point(f64::from(x), f64::from(y))
                .ok()
                .flatten()
        })
        .or_else(|| app.primary_monitor().ok().flatten());
    let Some(monitor) = monitor else {
        return window.show();
    };
    let scale = monitor.scale_factor();
    let work = monitor.work_area();
    let work = Rect {
        x: work.position.x,
        y: work.position.y,
        w: work.size.width as i32,
        h: work.size.height as i32,
    };
    let size = (
        (WIDTH * scale).round() as i32,
        (height * scale).round() as i32,
    );
    // Without an anchor (never happens from a click) fall back to the bottom-right corner.
    let icon = anchor.unwrap_or(Rect {
        x: work.right() - 1,
        y: work.bottom() + 1,
        w: 1,
        h: 1,
    });
    let (x, y) = popover_position(icon, work, size, (MARGIN * scale).round() as i32);
    // Move first so the window is on the target monitor (and its DPI) before it is sized.
    window.set_position(PhysicalPosition::new(x, y))?;
    window.set_size(PhysicalSize::new(size.0 as u32, size.1 as u32))?;
    window.set_position(PhysicalPosition::new(x, y))?;
    window.show()?;
    window.set_focus()?;
    let _ = app.emit_to(POPOVER, "zanryo:tray-visible", true);
    Ok(())
}

/// Hides the popover. `by_blur` records the moment so the tray click that caused the blur does not
/// immediately reopen it.
pub fn hide_popover(app: &AppHandle, by_blur: bool) {
    if let Some(window) = app.get_webview_window(POPOVER) {
        if window.is_visible().unwrap_or(false) {
            let _ = window.hide();
            let _ = app.emit_to(POPOVER, "zanryo:tray-visible", false);
        }
        if by_blur {
            app.state::<TrayState>().lock().blurred_at = Some(Instant::now());
        }
    }
}

pub fn on_window_event(window: &Window, event: &WindowEvent) {
    let app = window.app_handle();
    match (window.label(), event) {
        (POPOVER, WindowEvent::Focused(false)) => hide_popover(app, true),
        ("main", WindowEvent::CloseRequested { api, .. }) => {
            let state = app.state::<TrayState>();
            let action = close_action(
                state.available.load(Ordering::SeqCst),
                state.close_to_tray.load(Ordering::SeqCst),
                state.notice_seen.load(Ordering::SeqCst),
            );
            api.prevent_close();
            match action {
                CloseAction::Quit => app.exit(0),
                CloseAction::HideSilently => {
                    let _ = window.hide();
                }
                CloseAction::HideWithNotice => {
                    let _ = app.emit_to("main", "zanryo:close-notice", ());
                }
            }
        }
        _ => {}
    }
}

/// Keeps the tray tooltip in step with the snapshot, without touching the icon when nothing changed.
pub fn watch_tooltip(app: &AppHandle, runtime: Arc<Runtime>) {
    use tauri::Listener;
    let handle = app.clone();
    app.listen("zanryo:changed", move |_| {
        let (handle, runtime) = (handle.clone(), runtime.clone());
        tauri::async_runtime::spawn(async move {
            let text = runtime.snapshot().await.tooltip();
            let state = handle.state::<TrayState>();
            {
                let mut popover = state.lock();
                if popover.tooltip == text {
                    return;
                }
                popover.tooltip = text.clone();
            }
            if let Some(tray) = handle.tray_by_id(TRAY_ID) {
                let _ = tray.set_tooltip(Some(text));
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_that_blurred_the_popover_closes_it_even_when_held() {
        let t = Instant::now();
        let ms = Duration::from_millis;
        // Blur just before or after the press: this press dismissed the popover.
        assert!(dismissed_by_press(Some(t + ms(10)), Some(t), t + ms(2000)));
        assert!(dismissed_by_press(Some(t), Some(t + ms(100)), t + ms(200)));
        // Blur from an earlier click elsewhere: this press opens the popover again.
        assert!(!dismissed_by_press(
            Some(t),
            Some(t + ms(5000)),
            t + ms(5100)
        ));
        assert!(!dismissed_by_press(None, Some(t), t));
        // No press recorded: short guard only.
        assert!(dismissed_by_press(Some(t), None, t + ms(100)));
        assert!(!dismissed_by_press(Some(t), None, t + ms(1000)));
    }

    #[test]
    fn the_release_ending_a_double_click_is_not_a_click() {
        let t = Instant::now();
        assert!(ends_double_click(Some(t), t + Duration::from_millis(300)));
        assert!(!ends_double_click(Some(t), t + Duration::from_secs(3)));
        assert!(!ends_double_click(None, t));
    }
}
