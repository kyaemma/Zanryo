//! Installeur Zanryo — maquettes GPUI.
//!
//! Trois variantes de la même fenêtre, à comparer avec la barre de démonstration en bas. Le
//! téléchargement est simulé : rien n’est encore récupéré ni installé.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod flow;
mod screen;
mod theme;
mod widgets;

use flow::Stage;
use gpui::{
    App, Application, AssetSource, Bounds, Context, SharedString, Task, TitlebarOptions, Window,
    WindowBounds, WindowOptions, div, prelude::*, px, size,
};
use std::{
    borrow::Cow,
    time::{Duration, Instant},
};
use theme::*;

struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        let bytes: &'static [u8] = match path {
            "icons/check.svg" => include_bytes!("../assets/icons/check.svg"),
            "icons/close.svg" => include_bytes!("../assets/icons/close.svg"),
            "icons/min.svg" => include_bytes!("../assets/icons/min.svg"),
            "icons/folder.svg" => include_bytes!("../assets/icons/folder.svg"),
            "icons/alert.svg" => include_bytes!("../assets/icons/alert.svg"),
            _ => return Ok(None),
        };
        Ok(Some(Cow::Borrowed(bytes)))
    }

    fn list(&self, _path: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

pub struct Installer {
    pub stage: Stage,
    /// Avancement de l’étape en cours, de 0 à 1.
    pub progress: f32,
    pub launch_at_startup: bool,
    pub open_after: bool,
    pub show_options: bool,
    started: Instant,
    _ticker: Option<Task<()>>,
}

impl Installer {
    fn new() -> Self {
        Self {
            stage: Stage::Welcome,
            progress: 0.0,
            launch_at_startup: true,
            open_after: true,
            show_options: false,
            started: Instant::now(),
            _ticker: None,
        }
    }

    /// Lance (ou relance) la simulation à partir de l’étape donnée.
    pub fn run_from(&mut self, stage: Stage, cx: &mut Context<Self>) {
        self.stage = stage;
        self.progress = 0.0;
        self.started = Instant::now();
        if !stage.busy() {
            self._ticker = None;
            cx.notify();
            return;
        }
        self._ticker = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                let keep = this.update(cx, |this, cx| this.tick(cx)).unwrap_or(false);
                if !keep {
                    break;
                }
            }
        }));
        cx.notify();
    }

    fn tick(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(total) = self.stage.duration() else {
            return false;
        };
        self.progress = (self.started.elapsed().as_secs_f32() / total.as_secs_f32()).min(1.0);
        if self.progress >= 1.0 {
            self.stage = self.stage.next();
            self.progress = 0.0;
            self.started = Instant::now();
        }
        cx.notify();
        self.stage.busy()
    }

    /// `--stage download|verify|install|done|error`, `--options`, `--play` : ouvre directement un état, pour
    /// les captures d’écran des maquettes.
    fn apply_args(&mut self, cx: &mut Context<Self>) {
        let args: Vec<String> = std::env::args().collect();
        let value = |flag: &str| {
            args.iter()
                .position(|a| a == flag)
                .and_then(|i| args.get(i + 1))
                .cloned()
        };
        if args.iter().any(|a| a == "--options") {
            self.show_options = true;
        }
        if args.iter().any(|a| a == "--play") {
            self.run_from(Stage::Download, cx);
            return;
        }
        if let Some(s) = value("--stage") {
            let stage = match s.as_str() {
                "download" => Stage::Download,
                "verify" => Stage::Verify,
                "install" => Stage::Install,
                "done" => Stage::Done,
                "error" => Stage::Error,
                _ => Stage::Welcome,
            };
            self.show(stage, cx);
        }
    }

    /// Fige une étape pour la regarder (barre de démonstration).
    fn show(&mut self, stage: Stage, cx: &mut Context<Self>) {
        self._ticker = None;
        self.stage = stage;
        self.progress = if stage == Stage::Download { 0.55 } else { 0.5 };
        cx.notify();
    }

    fn demo_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pill = |id: SharedString, label: &'static str, on: bool| {
            div()
                .id(id)
                .h(px(24.))
                .px(px(10.))
                .flex()
                .items_center()
                .rounded(px(999.))
                .text_size(px(11.5))
                .cursor_pointer()
                .when(on, |d| d.bg(ca(0xc68aac2e)).text_color(c(ACCENT_HI)))
                .when(!on, |d| {
                    d.text_color(c(TEXT_3)).hover(|s| s.text_color(c(TEXT)))
                })
                .child(label)
        };
        let mut stages = div().flex().gap(px(2.));
        for s in Stage::ALL {
            stages = stages.child(
                pill(
                    format!("s-{}", s.short()).into(),
                    s.short(),
                    self.stage == s,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.show(s, cx))),
            );
        }
        div()
            .flex_none()
            .px(px(10.))
            .h(px(40.))
            .flex()
            .items_center()
            .justify_between()
            .border_t_1()
            .border_color(c(LINE))
            .bg(c(BG))
            .child(stages)
            .child(
                pill("replay".into(), "▶ Rejouer", false)
                    .on_click(cx.listener(|this, _, _, cx| this.run_from(Stage::Download, cx))),
            )
    }
}

impl Render for Installer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        widgets::set_scale(window.scale_factor());
        let body = screen::screen(self, window, cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(c(RAIL))
            .font_family(FONT_UI)
            .text_color(c(TEXT))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .child(div().flex_1().min_w_0().h_full().child(body)),
            )
            .child(self.demo_bar(cx))
    }
}

fn main() {
    Application::new().with_assets(Assets).run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(640.), px(460.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Installer Zanryo".into()),
                    appears_transparent: true,
                    traffic_light_position: None,
                }),
                is_resizable: false,
                ..Default::default()
            },
            |_, cx| {
                cx.new(|cx| {
                    let mut installer = Installer::new();
                    installer.apply_args(cx);
                    installer
                })
            },
        )
        .expect("ouverture de la fenêtre");
        cx.on_window_closed(|cx| cx.quit()).detach();
    });
}
