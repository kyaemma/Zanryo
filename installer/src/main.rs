//! Per-user Windows installer, GPUI card interface: installation, maintenance (reset) and
//! uninstallation, the latter opened by Windows Settings through a private temporary copy.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[macro_use]
mod lang;
mod data;
mod flow;
mod package;
mod screen;
mod theme;
mod widgets;
mod windows;
use flow::{Action, Stage};
use lang::tr;
use gpui::{
    App, Application, AssetSource, Bounds, Context, SharedString, Task, TitlebarOptions, Window,
    WindowBounds, WindowOptions, div, prelude::*, px, size,
};
use std::{
    borrow::Cow,
    path::PathBuf,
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
    Step(usize),
    Finished(Result<Vec<PathBuf>, String>),
}
/// Comment la fenêtre a été ouverte.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Zanryo n’est pas installé : accueil de l’installation.
    Install,
    /// Zanryo est installé : réinstaller, réinitialiser ou désinstaller.
    Maintenance,
    /// Ouvert par Paramètres Windows → Désinstaller (copie temporaire) : confirmation directe.
    Uninstall,
}
pub struct Installer {
    pub mode: Mode,
    pub stage: Stage,
    pub action: Action,
    pub installed_version: String,
    pub progress: f32,
    pub status: String,
    pub launch_at_startup: bool,
    pub open_after: bool,
    pub show_options: bool,
    /// Désinstallation : « Supprimer également mes données locales », désactivé par défaut.
    pub remove_data: bool,
    /// Réinitialisation : case « J’ai compris » qui débloque le bouton.
    pub acknowledged: bool,
    /// Zanryo tourne-t-il ? Relevé à l’ouverture d’une confirmation.
    pub app_open: bool,
    pub step: usize,
    pub steps: Vec<&'static str>,
    /// Éléments laissés en place parce qu’ils ne viennent pas de Zanryo.
    pub kept: Vec<PathBuf>,
    pub can_reinstall: bool,
    /// Aperçu de développement : affiche un écran, n’exécute aucune action.
    preview: bool,
    cancel: Arc<AtomicBool>,
    busy: Arc<AtomicBool>,
    _ticker: Option<Task<()>>,
}
impl Installer {
    fn new(mode: Mode, version: String, cancel: Arc<AtomicBool>, busy: Arc<AtomicBool>) -> Self {
        let mut this = Self {
            mode,
            stage: Stage::Welcome,
            action: Action::Install,
            installed_version: version,
            progress: 0.0,
            status: String::new(),
            launch_at_startup: false,
            open_after: true,
            show_options: false,
            remove_data: false,
            acknowledged: false,
            app_open: false,
            step: 0,
            steps: Vec::new(),
            kept: Vec::new(),
            can_reinstall: package::embedded().is_ok(),
            preview: false,
            cancel,
            busy,
            _ticker: None,
        };
        if mode == Mode::Uninstall {
            this.confirm(Action::Uninstall);
        }
        this
    }
    fn mutex() -> String {
        data::DataPaths::user().map(|d| d.mutex).unwrap_or_default()
    }
    /// Ouvre la confirmation d’une réinitialisation ou d’une désinstallation.
    pub fn confirm(&mut self, action: Action) {
        self.action = action;
        self.stage = Stage::Confirm;
        self.status.clear();
        self.remove_data = false;
        self.acknowledged = false;
        self.app_open = data::app_running(&Self::mutex());
    }
    /// Retour au choix de la maintenance ; fermeture quand on vient des Paramètres Windows.
    pub fn back(&mut self, cx: &mut Context<Self>) {
        if self.mode == Mode::Uninstall {
            cx.quit();
            return;
        }
        self.stage = Stage::Welcome;
        self.action = Action::Install;
        self.status.clear();
        cx.notify();
    }
    pub fn recheck(&mut self, cx: &mut Context<Self>) {
        self.app_open = data::app_running(&Self::mutex());
        cx.notify();
    }
    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        self.cancel.store(true, Ordering::SeqCst);
        self.status = tr("Annulation demandée ; attente de l'opération en cours…", "Cancelling; waiting for the current step…").into();
        cx.notify();
    }
    pub fn install(&mut self, cx: &mut Context<Self>) {
        self.action = Action::Install;
        self.stage = Stage::Download;
        self.progress = 0.0;
        self.status = tr("Connexion à GitHub…", "Connecting to GitHub…").into();
        let cancel = self.cancel.clone();
        let startup = self.launch_at_startup;
        self.run(cx, move |tx| {
            let p = package::embedded()?;
            anyhow::ensure!(windows::webview_available(), "{}", tr("WebView2 Runtime requis. Installez-le depuis https://developer.microsoft.com/microsoft-edge/webview2/ puis réessayez.", "WebView2 Runtime is required. Install it from https://developer.microsoft.com/microsoft-edge/webview2/ and try again."));
            let paths = windows::Paths::user()?;
            let parent = paths.root.parent().unwrap();
            package::safe_path(parent)?;
            std::fs::create_dir_all(parent)?;
            let workspace = tempfile::Builder::new().prefix(".zanryo-stage-").tempdir_in(parent)?;
            let archive = workspace.path().join("package.zip");
            package::download(&p, &archive, &cancel, &mut |n, total| {
                let _ = tx.send(Event::Progress(n, total));
            })?;
            let _ = tx.send(Event::Stage(Stage::Verify));
            let stage = workspace.path().join("payload");
            std::fs::create_dir(&stage)?;
            package::verify_extract(&p, &archive, &stage, &cancel)?;
            let _ = tx.send(Event::Stage(Stage::Install));
            if let Err(e) = windows::install(&paths, &stage, workspace.path(), startup, &cancel) {
                if workspace.path().join("previous").exists() {
                    let saved = workspace.keep();
                    return Err(e.context(trf!("Sauvegarde précédente conservée dans {}", "Previous version kept in {}", saved.display())));
                }
                return Err(e);
            }
            Ok(Vec::new())
        });
    }
    /// Réinitialisation : efface les données locales, garde le programme.
    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.action = Action::Reset;
        self.steps = data::steps().to_vec();
        self.start_steps();
        self.run(cx, move |tx| {
            let paths = windows::Paths::user()?;
            let data = data::DataPaths::user()?;
            let kept = windows::reset(&paths, &data, &mut |i| {
                let _ = tx.send(Event::Step(i));
            })?;
            Ok(kept.0)
        });
    }
    /// Désinstallation, avec ou sans les données locales.
    pub fn uninstall(&mut self, cx: &mut Context<Self>) {
        if self.preview {
            return;
        }
        // Le `uninstall.exe` installé ne peut pas s’effacer : la suite passe par une copie temporaire.
        if windows::Paths::user().is_ok_and(|p| windows::running_from_install(&p)) {
            match windows::handoff_uninstall() {
                Ok(()) => cx.quit(),
                Err(e) => {
                    self.stage = Stage::Error;
                    self.status = format!("{e:#}");
                    cx.notify();
                }
            }
            return;
        }
        self.action = Action::Uninstall;
        let with_data = self.remove_data;
        self.steps = windows::uninstall_steps().to_vec();
        if with_data {
            self.steps.extend(data::steps());
        }
        self.start_steps();
        self.run(cx, move |tx| {
            let paths = windows::Paths::user()?;
            let data = data::DataPaths::user()?;
            let mut kept = windows::uninstall_program(&paths, &data.mutex, &mut |i| {
                let _ = tx.send(Event::Step(i));
            })?;
            if with_data {
                let offset = windows::uninstall_steps().len();
                let more = data::remove(&data, &mut |i| {
                    let _ = tx.send(Event::Step(offset + i));
                })
                .map_err(|e| e.context(tr("Programme désinstallé, mais les données locales n'ont pas toutes été supprimées", "Program uninstalled, but some local data could not be deleted")))?;
                kept.extend(more.0);
            }
            Ok(kept)
        });
    }
    fn start_steps(&mut self) {
        self.stage = Stage::Working;
        self.step = 0;
        self.status.clear();
        self.kept.clear();
    }
    /// Lance un travail en arrière-plan et relaie ses événements à la fenêtre.
    fn run(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce(&mpsc::Sender<Event>) -> anyhow::Result<Vec<PathBuf>> + Send + 'static,
    ) {
        if self.preview || self.busy.swap(true, Ordering::SeqCst) {
            return;
        }
        self.cancel.store(false, Ordering::SeqCst);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&tx)))
                .unwrap_or_else(|_| Err(anyhow::anyhow!(tr("Erreur interne", "Internal error"))));
            let _ = tx.send(Event::Finished(result.map_err(|e| format!("{e:#}"))));
        });
        self._ticker = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(50)).await;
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
                                Event::Step(i) => this.step = i,
                                Event::Finished(result) => {
                                    this.busy.store(false, Ordering::SeqCst);
                                    keep = false;
                                    match result {
                                        Ok(kept) => {
                                            this.kept = kept;
                                            this.status.clear();
                                            this.stage = Stage::Done;
                                            if this.action == Action::Install && this.open_after {
                                                this.launch(cx);
                                            }
                                        }
                                        Err(e) => {
                                            this.stage = Stage::Error;
                                            this.status = e;
                                            this.app_open = data::app_running(&Self::mutex());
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
    /// Relance l’action qui a échoué.
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        match self.action {
            Action::Install => self.install(cx),
            Action::Reset => self.reset(cx),
            Action::Uninstall => self.uninstall(cx),
        }
    }
    pub fn launch(&mut self, cx: &mut Context<Self>) {
        if self.preview {
            return;
        }
        if let Err(e) = windows::launch() {
            self.status = trf!("Lancement impossible : {:#}", "Cannot launch: {:#}", e);
        } else {
            self.status = tr("Zanryo lancé.", "Zanryo launched.").into();
        }
        cx.notify();
    }
}
/// Écrans figés pour la relecture visuelle, en build de développement seulement :
/// `zanryo-installer --preview <écran>`. Aucune action n’est exécutée.
#[cfg(debug_assertions)]
fn preview(name: &str, cancel: Arc<AtomicBool>, busy: Arc<AtomicBool>) -> Installer {
    let mode = if name == "welcome" { Mode::Install } else { Mode::Maintenance };
    let mut s = Installer::new(mode, "0.1.0-beta.1".into(), cancel, busy);
    s.preview = true;
    s.can_reinstall = true;
    let (stage, action) = match name.split('-').next().unwrap_or_default() {
        "reset" | "open" => (Stage::Confirm, Action::Reset),
        "uninstall" => (Stage::Confirm, Action::Uninstall),
        "working" if name.ends_with("reset") => (Stage::Working, Action::Reset),
        "working" => (Stage::Working, Action::Uninstall),
        "done" if name.contains("reset") => (Stage::Done, Action::Reset),
        "done" => (Stage::Done, Action::Uninstall),
        "error" => (Stage::Error, Action::Uninstall),
        _ => (Stage::Welcome, Action::Install),
    };
    if stage == Stage::Confirm {
        s.confirm(action);
    }
    s.stage = stage;
    s.action = action;
    s.app_open = name.starts_with("open");
    s.acknowledged = name.ends_with("ack");
    s.remove_data = name.contains("data");
    if stage == Stage::Working {
        s.steps = if action == Action::Reset {
            data::steps().to_vec()
        } else {
            let mut v = windows::uninstall_steps().to_vec();
            v.extend(data::steps());
            v
        };
        s.step = 2;
    }
    if name.ends_with("kept") {
        s.kept = vec![PathBuf::from(r"C:\Users\vous\AppData\Roaming\fr.kyaemma.zanryo\notes.txt")];
    }
    if stage == Stage::Error {
        s.status = data::ensure_closed_message().into();
        s.app_open = true;
    }
    s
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
    let forced = args
        .iter()
        .position(|a| a == "--lang")
        .and_then(|i| args.get(i + 1))
        .map(|s| s.to_string_lossy().into_owned());
    lang::init(forced.as_deref());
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
    #[cfg(debug_assertions)]
    let preview_name = args
        .iter()
        .position(|a| a == "--preview")
        .and_then(|i| args.get(i + 1))
        .map(|s| s.to_string_lossy().into_owned());
    #[cfg(not(debug_assertions))]
    let preview_name: Option<String> = None;
    let (mode, version) = if preview_name.is_some() {
        (Mode::Maintenance, String::new())
    } else {
        match windows::start() {
        windows::Start::Exit => return,
        windows::Start::Install => (Mode::Install, String::new()),
        windows::Start::Maintenance(v) => (Mode::Maintenance, v),
        windows::Start::Uninstall => (Mode::Uninstall, String::new()),
        }
    };
    Application::new().with_assets(Assets).run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(640.), px(560.)), cx);
        let title = match mode {
            Mode::Install => tr("Installer Zanryo", "Install Zanryo"),
            Mode::Maintenance => "Zanryo",
            Mode::Uninstall => tr("Désinstaller Zanryo", "Uninstall Zanryo"),
        };
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some(title.into()),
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
                #[cfg(debug_assertions)]
                if let Some(name) = &preview_name {
                    return cx.new(|_| preview(name, cancel, busy));
                }
                cx.new(|_| Installer::new(mode, version, cancel, busy))
            },
        )
        .expect("ouverture de la fenêtre");
        cx.on_window_closed(|cx| cx.quit()).detach();
    });
}
