//! Per-user Windows installer, GPUI card interface.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod flow;
mod package;
mod screen;
mod theme;
mod widgets;
mod windows;
use flow::Stage;
use gpui::{
    App, Application, AssetSource, Bounds, Context, SharedString, Task, TitlebarOptions, Window,
    WindowBounds, WindowOptions, div, prelude::*, px, size,
};
use std::{
    borrow::Cow,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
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
enum Event {
    Progress(u64, u64),
    Stage(Stage),
    Finished(Result<(), String>),
}
pub struct Installer {
    pub stage: Stage,
    pub progress: f32,
    pub status: String,
    pub launch_at_startup: bool,
    pub open_after: bool,
    pub show_options: bool,
    cancel: Arc<AtomicBool>,
    busy: Arc<AtomicBool>,
    _ticker: Option<Task<()>>,
}
impl Installer {
    fn new(cancel: Arc<AtomicBool>, busy: Arc<AtomicBool>) -> Self {
        Self {
            stage: Stage::Welcome,
            progress: 0.0,
            status: String::new(),
            launch_at_startup: false,
            open_after: true,
            show_options: false,
            cancel,
            busy,
            _ticker: None,
        }
    }
    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        self.cancel.store(true, Ordering::SeqCst);
        self.status = "Annulation demandée ; attente de l'opération en cours…".into();
        cx.notify();
    }
    pub fn install(&mut self, cx: &mut Context<Self>) {
        if self.busy.swap(true, Ordering::SeqCst) {
            return;
        }
        self.cancel.store(false, Ordering::SeqCst);
        self.stage = Stage::Download;
        self.progress = 0.0;
        self.status = "Connexion à GitHub…".into();
        let (tx, rx) = mpsc::channel();
        let cancel = self.cancel.clone();
        let startup = self.launch_at_startup;
        std::thread::spawn(move || {
            let result = std::panic::catch_unwind(|| -> anyhow::Result<()> {
                let p=package::embedded()?;
                anyhow::ensure!(windows::webview_available(),"WebView2 Runtime requis. Installez-le depuis https://developer.microsoft.com/microsoft-edge/webview2/ puis réessayez.");
                let paths=windows::Paths::user()?;
                let parent=paths.root.parent().unwrap();
                package::safe_path(parent)?; std::fs::create_dir_all(parent)?;
                let workspace=tempfile::Builder::new().prefix(".zanryo-stage-").tempdir_in(parent)?;
                let archive=workspace.path().join("package.zip");
                package::download(&p,&archive,&cancel,&mut |n,total|{let _=tx.send(Event::Progress(n,total));})?;
                let _=tx.send(Event::Stage(Stage::Verify));
                let stage=workspace.path().join("payload"); std::fs::create_dir(&stage)?;
                package::verify_extract(&p,&archive,&stage,&cancel)?;
                let _=tx.send(Event::Stage(Stage::Install));
                if let Err(e) = windows::install(&paths,&stage,workspace.path(),startup,&cancel) {
                    if workspace.path().join("previous").exists() {
                        let saved = workspace.keep();
                        return Err(e.context(format!("Sauvegarde précédente conservée dans {}", saved.display())));
                    }
                    return Err(e);
                }
                Ok(())
            }).unwrap_or_else(|_|Err(anyhow::anyhow!("Erreur interne de l'installation")));
            let _ = tx.send(Event::Finished(result.map_err(|e| format!("{e:#}"))));
        });
        self._ticker = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                let keep = this
                    .update(cx, |this, cx| {
                        let mut keep = true;
                        while let Ok(event) = rx.try_recv() {
                            match event {
                                Event::Progress(n, total) => {
                                    this.progress = n as f32 / total as f32;
                                    this.status = format!(
                                        "{:.1} / {:.1} Mo",
                                        n as f64 / 1048576.,
                                        total as f64 / 1048576.
                                    );
                                }
                                Event::Stage(stage) => {
                                    this.stage = stage;
                                    this.progress = 0.;
                                    this.status = String::new();
                                }
                                Event::Finished(result) => {
                                    this.busy.store(false, Ordering::SeqCst);
                                    keep = false;
                                    match result {
                                        Ok(()) => {
                                            this.stage = Stage::Done;
                                            if this.open_after {
                                                this.launch(cx);
                                            }
                                        }
                                        Err(e) => {
                                            this.stage = Stage::Error;
                                            this.status = e;
                                        }
                                    }
                                }
                            }
                        }
                        cx.notify();
                        keep
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        }));
        cx.notify();
    }
    pub fn launch(&mut self, cx: &mut Context<Self>) {
        if let Err(e) = windows::launch() {
            self.status = format!("Installé, mais lancement impossible : {e:#}");
        } else {
            self.status = "Zanryo lancé.".into();
        }
        cx.notify();
    }
}
impl Render for Installer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        widgets::set_scale(window.scale_factor());
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(c(RAIL))
            .font_family(FONT_UI)
            .text_color(c(TEXT))
            .child(screen::screen(self, window, cx))
    }
}
fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    if args.get(1).is_some_and(|s| s == "--verify-package") {
        let result = (|| -> anyhow::Result<()> {
            anyhow::ensure!(args.len() == 3, "Usage: --verify-package <archive>");
            let p = package::embedded()?;
            let temp = tempfile::tempdir()?;
            package::verify_extract(
                &p,
                std::path::Path::new(&args[2]),
                temp.path(),
                &AtomicBool::new(false),
            )
        })();
        if let Err(e) = &result {
            eprintln!("{e:#}");
        }
        std::process::exit(if result.is_ok() { 0 } else { 1 });
    }
    if windows::handle_uninstall_args() {
        return;
    }
    Application::new().with_assets(Assets).run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(640.), px(500.)), cx);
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
            |window, cx| {
                let cancel = Arc::new(AtomicBool::new(false));
                let busy = Arc::new(AtomicBool::new(false));
                let c = cancel.clone();
                let b = busy.clone();
                window.on_window_should_close(cx, move |_, _| {
                    if b.load(Ordering::SeqCst) {
                        c.store(true, Ordering::SeqCst);
                        false
                    } else {
                        true
                    }
                });
                cx.new(|_| Installer::new(cancel, busy))
            },
        )
        .expect("ouverture de la fenêtre");
        cx.on_window_closed(|cx| cx.quit()).detach();
    });
}
