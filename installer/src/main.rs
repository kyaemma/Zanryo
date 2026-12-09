//! Per-user Windows installer, GPUI card interface: installation, maintenance (update, reset) and
//! uninstallation. Windows Settings launches both modes through a private temporary copy.
//! Which Desktop version to install comes from a signed release manifest (`release.rs`).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[macro_use]
mod lang;
mod data;
mod diagnostic;
mod flow;
mod handoff;
mod package;
mod release;
mod screen;
mod theme;
mod widgets;
mod windows;
use data::AppState;
use flow::{Action, Offer, Stage, UninstallData};
use gpui::{
    App, Application, AssetSource, Bounds, Context, SharedString, Task, TitlebarOptions, Window,
    WindowBounds, WindowOptions, div, prelude::*, px, size,
};
use lang::{ErrorKind, Recovery, UiError, tr};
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
    Offer(release::Release),
    Finished(Result<Vec<PathBuf>, UiError>),
}
/// Comment la fenêtre a été ouverte.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Zanryo n’est pas installé : accueil de l’installation.
    Install,
    /// Zanryo est installé : réinstaller, réinitialiser ou désinstaller.
    Maintenance,
    Migration,
    Blocked,
    /// Ouvert par Paramètres Windows → Désinstaller (copie temporaire) : confirmation directe.
    Uninstall,
}
pub struct Installer {
    pub mode: Mode,
    pub stage: Stage,
    pub action: Action,
    /// Reçu de l’installation en place ; `None` si absente ou illisible.
    pub installed: Option<package::Receipt>,
    /// Publication signée disponible sur le canal.
    pub offer: Offer,
    pub progress: f32,
    pub status: String,
    pub error: Option<UiError>,
    pub launch_at_startup: bool,
    pub open_after: bool,
    pub show_options: bool,
    /// Reporte le choix exécuté sur l’écran de résultat.
    pub uninstall_data: UninstallData,
    /// Confirmation des opérations qui effacent les données locales.
    pub acknowledged: bool,
    /// Zanryo tourne-t-il ? Relevé à l’ouverture d’une confirmation.
    pub app_state: AppState,
    pub step: usize,
    pub steps: Vec<&'static str>,
    /// Éléments laissés en place parce qu’ils ne viennent pas de Zanryo.
    pub kept: Vec<PathBuf>,
    /// Aperçu de développement : affiche un écran, n’exécute aucune action.
    preview: bool,
    cancel: Arc<AtomicBool>,
    busy: Arc<AtomicBool>,
    _ticker: Option<Task<()>>,
    _peek: Option<Task<()>>,
    _app_watch: Option<Task<()>>,
}
impl Installer {
    fn new(mode: Mode, installed: Option<package::Receipt>, cancel: Arc<AtomicBool>, busy: Arc<AtomicBool>) -> Self {
        let mut this = Self {
            mode,
            stage: Stage::Welcome,
            action: Action::Install,
            installed,
            offer: Offer::Checking,
            progress: 0.0,
            status: String::new(),
            error: None,
            launch_at_startup: false,
            open_after: mode != Mode::Migration,
            show_options: false,
            uninstall_data: UninstallData::Keep,
            acknowledged: false,
            app_state: AppState::Closed,
            step: 0,
            steps: Vec::new(),
            kept: Vec::new(),
            preview: false,
            cancel,
            busy,
            _ticker: None,
            _peek: None,
            _app_watch: None,
        };
        if mode == Mode::Uninstall {
            this.confirm(Action::Uninstall);
        } else if mode == Mode::Migration {
            this.app_state = data::app_state(&Self::mutex());
        } else if mode == Mode::Blocked {
            this.stage = Stage::Error;
        }
        this
    }
    pub fn installed_version(&self) -> &str {
        self.installed.as_ref().map(|r| r.desktop.as_str()).unwrap_or_default()
    }
    /// Une mise à jour signée plus récente que la version installée.
    pub fn update(&self) -> Option<&release::Release> {
        match &self.offer {
            Offer::Ready(r) if r.newer_than(self.installed_version()) => Some(r),
            _ => None,
        }
    }
    /// Cherche la publication signée du canal, en arrière-plan, pour l’afficher.
    /// L’installation la vérifie de nouveau elle-même : ceci n’est qu’un aperçu.
    pub fn check_release(&mut self, cx: &mut Context<Self>) {
        if self.preview
            || matches!(self.mode, Mode::Uninstall | Mode::Blocked)
            || self.error.is_some_and(|e| e.kind == ErrorKind::Conflict)
        {
            return;
        }
        self.offer = Offer::Checking;
        let installed = self.installed.clone();
        let migration = self.mode == Mode::Migration;
        self._peek = Some(cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move {
                    let result = release::fetch(installed.as_ref()).and_then(|release| {
                        if migration {
                            windows::ensure_migration_version(&release.version())?;
                        }
                        Ok(release)
                    });
                    diagnostic::wrap(result, ErrorKind::Release)
                        .map_err(|e| diagnostic::ui(&e).message().to_owned())
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.offer = match found {
                    Ok(r) => Offer::Ready(r),
                    Err(e) => Offer::Unavailable(e),
                };
                cx.notify();
            });
        }));
        cx.notify();
    }
    fn mutex() -> String {
        data::DataPaths::user().map(|d| d.mutex).unwrap_or_default()
    }
    /// Ouvre la confirmation d’une réinitialisation ou d’une désinstallation.
    pub fn confirm(&mut self, action: Action) {
        self.action = action;
        self.stage = Stage::Confirm;
        self.status.clear();
        self.error = None;
        self.uninstall_data = UninstallData::Keep;
        self.acknowledged = false;
        self.app_state = data::app_state(&Self::mutex());
    }
    /// Retour au choix de la maintenance ; fermeture quand on vient des Paramètres Windows.
    pub fn back(&mut self, cx: &mut Context<Self>) {
        if self.stage == Stage::ConfirmErase {
            self.confirm(Action::Uninstall);
            cx.notify();
            return;
        }
        if self.mode == Mode::Uninstall {
            cx.quit();
            return;
        }
        self.stage = Stage::Welcome;
        self.action = Action::Install;
        self.status.clear();
        self.error = None;
        cx.notify();
    }
    pub fn prepare_data_erase(&mut self, cx: &mut Context<Self>) {
        if self.stage == Stage::Confirm && self.action == Action::Uninstall {
            self.acknowledged = false;
            self.stage = Stage::ConfirmErase;
            cx.notify();
        }
    }

    fn watches_app(&self) -> bool {
        matches!(self.stage, Stage::Confirm | Stage::ConfirmErase)
            || (self.mode == Mode::Migration && self.stage == Stage::Welcome)
    }

    fn watch_app(&mut self, cx: &mut Context<Self>) {
        self._app_watch = Some(cx.spawn(async move |entity, cx| {
            let mutex = Self::mutex();
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(500))
                    .await;
                if entity
                    .update(cx, |this, cx| {
                        if this.watches_app() {
                            let running = data::app_state(&mutex);
                            if this.app_state != running {
                                this.app_state = running;
                                cx.notify();
                            }
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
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
        self.status = tr("Vérification de la publication signée…", "Checking the signed release…").into();
        let cancel = self.cancel.clone();
        // Démarrage avec Windows : l’option de l’accueil, ou ce que l’installation en place avait.
        let startup = match (&self.installed, self.mode) {
            (Some(r), Mode::Maintenance) => r.startup,
            _ => self.launch_at_startup,
        };
        let migration = self.mode == Mode::Migration;
        self.run(cx, move |tx| {
            let preparing = (|| {
                anyhow::ensure!(
                    windows::webview_available(),
                    diagnostic::Diagnostic::new(ErrorKind::WebView)
                );
                let paths = windows::Paths::user()?;
                let data = data::DataPaths::user()?;
                data::ensure_closed(&data.mutex)?;
                // Always re-read the GPUI receipt for signed release checks. The historical
                // build has no GPUI receipt and is handled only after explicit migration.
                let installed = diagnostic::wrap(
                    package::owned_root(&paths.root),
                    ErrorKind::UnknownInstallation,
                )?;
                if migration && installed.is_some() {
                    return Err(diagnostic::Diagnostic::new(ErrorKind::Conflict).into());
                }
                let release =
                    diagnostic::wrap(release::fetch(installed.as_ref()), ErrorKind::Release)?;
                if migration {
                    windows::ensure_migration_version(&release.version())?;
                }
                let _ = tx.send(Event::Offer(release.clone()));
                let p = release.desktop;
                let receipt = package::Receipt::new(&p.version, release.serial, startup);
                let parent = paths
                    .root
                    .parent()
                    .ok_or_else(|| diagnostic::Diagnostic::new(ErrorKind::UnknownInstallation))?;
                package::safe_path(parent)?;
                std::fs::create_dir_all(parent)?;
                let workspace = tempfile::Builder::new()
                    .prefix(".zanryo-stage-")
                    .tempdir_in(parent)?;
                let archive = workspace.path().join("package.zip");
                diagnostic::wrap(
                    package::download(&p, &archive, &cancel, &mut |n, total| {
                        let _ = tx.send(Event::Progress(n, total));
                    }),
                    ErrorKind::Package,
                )?;
                let _ = tx.send(Event::Stage(Stage::Verify));
                let stage = workspace.path().join("payload");
                std::fs::create_dir(&stage)?;
                diagnostic::wrap(
                    package::verify_extract(&p, &archive, &stage, &cancel),
                    ErrorKind::Package,
                )?;
                Ok((paths, data, receipt, workspace, stage))
            })();
            let (paths, data, receipt, workspace, stage) = preparing.map_err(|e| {
                if migration {
                    diagnostic::recovery(e, ErrorKind::Unexpected, Recovery::Unchanged)
                } else {
                    e
                }
            })?;
            let _ = tx.send(Event::Stage(Stage::Install));
            if migration {
                let result = windows::migrate(
                    &paths,
                    &stage,
                    workspace.path(),
                    &receipt,
                    &cancel,
                    &data.mutex,
                );
                if diagnostic::ui_recovery(&result) == Some(Recovery::Incomplete)
                    || workspace.path().join("legacy-previous/app.exe").exists()
                    || workspace
                        .path()
                        .join("legacy-previous/uninstall.exe")
                        .exists()
                {
                    let _ = workspace.keep();
                }
                return result;
            }
            data::ensure_closed(&data.mutex)?;
            if let Err(e) = windows::install(&paths, &stage, workspace.path(), &receipt, &cancel) {
                if workspace.path().join("previous").exists() {
                    let _ = workspace.keep();
                    return Err(e.context(diagnostic::Diagnostic::new(ErrorKind::ReinstallBackup)));
                }
                return Err(e);
            }
            Ok(Vec::new())
        });
    }
    /// Réinitialisation : efface les données locales, garde le programme.
    pub fn reset(&mut self, cx: &mut Context<Self>) {
        if self.preview
            || self.stage != Stage::Confirm
            || self.action != Action::Reset
            || !self.acknowledged
            || self.busy.load(Ordering::SeqCst)
        {
            return;
        }
        self.acknowledged = false;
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
    pub fn uninstall(&mut self, choice: UninstallData, cx: &mut Context<Self>) {
        if self.preview
            || self.action != Action::Uninstall
            || !choice.confirmed(self.stage, self.acknowledged)
            || self.busy.load(Ordering::SeqCst)
        {
            return;
        }
        self.app_state = data::app_state(&Self::mutex());
        if self.app_state != AppState::Closed {
            cx.notify();
            return;
        }
        self.acknowledged = false;
        self.uninstall_data = choice;
        let with_data = choice == UninstallData::Erase;
        self.steps = windows::uninstall_steps().to_vec();
        if with_data {
            self.steps.extend(data::steps());
        }
        self.start_steps();
        self.run(cx, move |tx| {
            let paths = windows::Paths::user()?;
            let data = data::DataPaths::user()?;
            windows::uninstall(&paths, &data, choice, &mut |i| {
                let _ = tx.send(Event::Step(i));
            })
        });
    }
    fn start_steps(&mut self) {
        self.stage = Stage::Working;
        self.step = 0;
        self.status.clear();
        self.error = None;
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
        self.error = None;
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&tx)))
                .unwrap_or_else(|_| Err(anyhow::anyhow!(tr("Erreur interne", "Internal error"))));
            let _ = tx.send(Event::Finished(result.map_err(|e| diagnostic::ui(&e))));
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
                                Event::Offer(r) => this.offer = Offer::Ready(r),
                                Event::Finished(result) => {
                                    this.busy.store(false, Ordering::SeqCst);
                                    keep = false;
                                    match result {
                                        Ok(kept) => {
                                            this.kept = kept;
                                            this.status.clear();
                                            this.stage = Stage::Done;
                                            if this.action == Action::Install {
                                                this.installed = windows::Paths::user()
                                                    .ok()
                                                    .and_then(|p| package::owned_root(&p.root).ok().flatten());
                                            }
                                            if this.action == Action::Install && this.open_after {
                                                this.launch(cx);
                                            }
                                        }
                                        Err(e) => {
                                            this.stage = Stage::Error;
                                            this.error = Some(e);
                                            this.status.clear();
                                            this.app_state = data::app_state(&Self::mutex());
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
            Action::Reset | Action::Uninstall => {
                self.confirm(self.action);
                cx.notify();
            }
        }
    }
    pub fn launch(&mut self, cx: &mut Context<Self>) {
        if self.preview {
            return;
        }
        if windows::launch().is_err() {
            self.status = tr(
                "Lancement impossible. Ouvrez Zanryo depuis le menu Démarrer.",
                "Could not launch Zanryo. Open it from the Start menu.",
            )
            .into();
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
    let mode = if name.starts_with("welcome") { Mode::Install } else { Mode::Maintenance };
    let installed = (mode == Mode::Maintenance).then(|| package::Receipt::new("0.1.0-beta.1", 1, true));
    let mut s = Installer::new(mode, installed, cancel, busy);
    s.preview = true;
    let sample = |version: &str| release::Release {
        serial: 2,
        expires: "2027-05-31".into(),
        desktop: package::Package {
            version: version.into(),
            url: format!("https://github.com/kyaemma/Zanryo/releases/download/v{0}/Zanryo-{0}-windows-x64.zip", version),
            sha256: "0".repeat(64),
            size: 19_293_184,
        },
    };
    s.offer = if name.ends_with("checking") {
        Offer::Checking
    } else if name.ends_with("unavailable") {
        Offer::Unavailable(tr("Publication introuvable sur GitHub. Vérifiez votre connexion, puis réessayez.", "Release not found on GitHub. Check your connection, then try again.").into())
    } else if name == "maintenance" {
        Offer::Ready(sample("0.1.0-beta.1"))
    } else {
        Offer::Ready(sample("0.1.0-beta.2"))
    };
    let (stage, action) = match name.split('-').next().unwrap_or_default() {
        "reset" | "open" => (Stage::Confirm, Action::Reset),
        "uninstall" if name.contains("data") => (Stage::ConfirmErase, Action::Uninstall),
        "uninstall" => (Stage::Confirm, Action::Uninstall),
        "working" if name.ends_with("reset") => (Stage::Working, Action::Reset),
        "working" => (Stage::Working, Action::Uninstall),
        "done" if name.contains("reset") => (Stage::Done, Action::Reset),
        "done" => (Stage::Done, Action::Uninstall),
        "error" => (Stage::Error, Action::Uninstall),
        "download" => (Stage::Download, Action::Install),
        _ => (Stage::Welcome, Action::Install),
    };
    if matches!(stage, Stage::Confirm | Stage::ConfirmErase) {
        s.confirm(action);
    }
    s.stage = stage;
    s.action = action;
    if name.starts_with("open") {
        s.app_state = AppState::Open;
    }
    s.acknowledged = name.ends_with("ack");
    if name.contains("data") {
        s.uninstall_data = UninstallData::Erase;
    }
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
        s.app_state = AppState::Open;
    }
    if stage == Stage::Download {
        s.progress = 0.42;
        s.status = "7.7 / 18.4 Mo".into();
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
/// Commandes de publication, sans fenêtre (code de sortie, messages sur la sortie d’erreur) :
/// - `--release-key` : identifiant de la clé publique embarquée ;
/// - `--check-release <manifeste> <zip>` : règles du manifeste et paquet, sans signature
///   (avant de signer, et en CI où aucune clé privée n’existe) ;
/// - `--verify-release <manifeste> <signature> [<zip>]` : signature avec la clé embarquée,
///   règles, puis paquet s’il est fourni. Rien n’est installé.
fn cli(args: &[std::ffi::OsString]) -> Option<i32> {
    use std::path::Path;
    // `--lang fr|en` peut précéder la commande.
    let start = if args.get(1).is_some_and(|a| a == "--lang") { 3 } else { 1 };
    let command = args.get(start)?.to_str()?;
    if !matches!(command, "--release-key" | "--check-release" | "--verify-release") {
        return None;
    }
    let rest: Vec<&Path> = args[start + 1..].iter().map(Path::new).collect();
    let result = (|| -> anyhow::Result<String> {
        let zip_check = |release: &release::Release, zip: Option<&&Path>| -> anyhow::Result<()> {
            if let Some(zip) = zip {
                let size = std::fs::metadata(zip)?.len();
                anyhow::ensure!(size == release.desktop.size, "{}", tr("Taille du paquet invalide", "Invalid package size"));
                let temp = tempfile::tempdir()?;
                package::verify_extract(&release.desktop, zip, temp.path(), &AtomicBool::new(false))?;
            }
            Ok(())
        };
        let summary = |r: &release::Release| {
            trf!(
                "Zanryo Desktop {} · n° {} · expire le {} · {} octets",
                "Zanryo Desktop {} · no. {} · expires {} · {} bytes",
                r.desktop.version,
                r.serial,
                r.expires,
                r.desktop.size
            )
        };
        match command {
            "--release-key" => Ok(format!("minisign public key: {}", release::key_id(release::embedded_key_text()?)?)),
            "--check-release" => {
                anyhow::ensure!(rest.len() == 2, "Usage: --check-release <manifest> <zip>");
                let r = release::check(&std::fs::read(rest[0])?, &release::Rules::current(None))?;
                zip_check(&r, rest.get(1))?;
                Ok(format!("{} {}", summary(&r), tr("(non signé)", "(unsigned)")))
            }
            _ => {
                anyhow::ensure!((2..=3).contains(&rest.len()), "Usage: --verify-release <manifest> <signature> [<zip>]");
                let key = release::embedded_key()?;
                let r = release::open(
                    &key,
                    &std::fs::read(rest[0])?,
                    &std::fs::read_to_string(rest[1])?,
                    &release::Rules::current(None),
                )?;
                zip_check(&r, rest.get(2))?;
                Ok(trf!(
                    "{} · signature valide ({})",
                    "{} · valid signature ({})",
                    summary(&r),
                    release::key_id(release::embedded_key_text()?)?
                ))
            }
        }
    })();
    match result {
        Ok(line) => {
            println!("{line}");
            Some(0)
        }
        Err(e) => {
            eprintln!("{e:#}");
            Some(1)
        }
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
    if let Some(code) = cli(&args) {
        std::process::exit(code);
    }
    #[cfg(debug_assertions)]
    let preview_name = args
        .iter()
        .position(|a| a == "--preview")
        .and_then(|i| args.get(i + 1))
        .map(|s| s.to_string_lossy().into_owned());
    #[cfg(not(debug_assertions))]
    let preview_name: Option<String> = None;
    let (mode, installed, startup, error, kept_legacy_dir) = if preview_name.is_some() {
        (Mode::Maintenance, None, false, None, false)
    } else {
        match windows::start(&args[1..], forced.as_deref()) {
            windows::Start::Exit => return,
            windows::Start::Install { kept_legacy_dir } => {
                (Mode::Install, None, false, None, kept_legacy_dir)
            }
            windows::Start::Maintenance(r, conflict) => (
                Mode::Maintenance,
                Some(r),
                false,
                conflict.then(|| diagnostic::Diagnostic::new(ErrorKind::Conflict).ui()),
                false,
            ),
            windows::Start::Migration(startup) => (Mode::Migration, None, startup, None, false),
            windows::Start::Blocked(error) => (Mode::Blocked, None, false, Some(error), false),
            windows::Start::Uninstall => (Mode::Uninstall, None, false, None, false),
        }
    };
    Application::new().with_assets(Assets).run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(640.), px(560.)), cx);
        let title = match mode {
            Mode::Install => tr("Installer Zanryo", "Install Zanryo"),
            Mode::Maintenance | Mode::Blocked => "Zanryo",
            Mode::Migration => tr("Migrer Zanryo", "Migrate Zanryo"),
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
                cx.new(|cx| {
                    let mut s = Installer::new(mode, installed, cancel, busy);
                    s.launch_at_startup = startup;
                    s.error = error;
                    if kept_legacy_dir {
                        s.status = tr(
                            "Des fichiers sont présents dans l’ancien dossier. Ils seront conservés.",
                            "Files remain in the old folder. They will be kept.",
                        ).into();
                    }
                    s.check_release(cx);
                    s.watch_app(cx);
                    s
                })
            },
        )
        .expect("ouverture de la fenêtre");
        cx.on_window_closed(|cx| cx.quit()).detach();
    });
}
