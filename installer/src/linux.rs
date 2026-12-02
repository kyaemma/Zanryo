//! Linux integration is per-user only, like Windows. Application data is never an install target.
//!
//! - program: `$XDG_DATA_HOME/zanryo/program` (`~/.local/share/zanryo/program` by default);
//! - application menu: `$XDG_DATA_HOME/applications/<identifier>.desktop`, with a « Manage Zanryo »
//!   action that opens the maintenance screen (the Linux side of Windows Settings → Modify);
//! - start at login (opt-in): `$XDG_CONFIG_HOME/autostart/<identifier>.desktop`.
//!
//! No root rights, no package manager. WebKitGTK 4.1 comes from the distribution and is checked
//! before installing, as WebView2 is under Windows.
use crate::{
    data,
    lang::tr,
    package::{self, APP, ICON, Receipt, UNINSTALLER},
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::AtomicBool,
};
#[cfg(not(feature = "qualification"))]
const DISPLAY_NAME: &str = "Zanryo";
#[cfg(feature = "qualification")]
const DISPLAY_NAME: &str = "Zanryo (qualification)";
/// Shared library Zanryo Desktop is linked against (Tauri 2, webkit2gtk-4.1).
const WEBKIT: &str = "libwebkit2gtk-4.1.so.0";
/// Argument of the child process that checks WebKitGTK; see [`probe_runtime`].
pub const PROBE: &str = "--probe-runtime";

pub struct Paths {
    pub root: PathBuf,
    pub menu: PathBuf,
    pub startup: PathBuf,
}
impl Paths {
    pub fn user() -> Result<Self> {
        let (data_home, config_home) = data::profile()?;
        Ok(Self {
            root: data_home.join("zanryo/program"),
            menu: data_home.join(format!("applications/{}.desktop", data::IDENTIFIER)),
            startup: config_home.join(format!("autostart/{}.desktop", data::IDENTIFIER)),
        })
    }
    pub fn lock(&self) -> Result<File> {
        let parent = self
            .root
            .parent()
            .context(tr("Dossier d'installation invalide", "Invalid installation folder"))?;
        package::safe_path(parent)?;
        fs::create_dir_all(parent)?;
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(parent.join(".zanryo-install.lock"))?;
        lock.try_lock()
            .context(tr("Une autre installation ou désinstallation est en cours", "Another installation or uninstallation is in progress"))?;
        Ok(lock)
    }
}

/// Valeur de type « string » d’une entrée .desktop : antislash et caractères de contrôle.
fn desktop_value(text: &str) -> Result<String> {
    ensure!(
        !text.chars().any(char::is_control),
        "{}",
        trf!("Chemin non pris en charge : {:?}", "Unsupported path: {:?}", text)
    );
    Ok(text.replace('\\', "\\\\"))
}
/// Un argument de la clé `Exec` : entre guillemets, `"` `` ` `` `$` `\` échappés, puis échappement
/// de la valeur elle-même et `%` doublé (spécification Desktop Entry, « The Exec key »).
fn exec_arg(path: &Path) -> Result<String> {
    let text = path
        .to_str()
        .context(tr("Chemin d'installation non UTF-8", "Installation path is not UTF-8"))?;
    let mut quoted = String::from("\"");
    for c in text.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    quoted.push('"');
    Ok(desktop_value(&quoted)?.replace('%', "%%"))
}
/// Ligne qui signe nos entrées : un raccourci sans elle, ou pour un autre dossier, n’est pas à nous.
fn marker(root: &Path) -> Result<String> {
    Ok(format!(
        "X-Zanryo-Root={}",
        desktop_value(root.to_str().context(tr("Chemin d'installation non UTF-8", "Installation path is not UTF-8"))?)?
    ))
}
fn entry(root: &Path, autostart: bool) -> Result<String> {
    let app = exec_arg(&root.join(APP))?;
    let mut text = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Version=1.5\n\
         Name={DISPLAY_NAME}\n\
         Comment=What you have left on Codex, Claude, Antigravity and Grok, at a glance\n\
         Comment[fr]=Ce qu'il vous reste sur Codex, Claude, Antigravity et Grok, d'un coup d'œil\n\
         Exec={app}\n\
         Path={}\n\
         Icon={}\n\
         Terminal=false\n\
         Categories=Utility;\n\
         StartupNotify=true\n\
         {}\n",
        desktop_value(&root.to_string_lossy())?,
        desktop_value(&root.join(ICON).to_string_lossy())?,
        marker(root)?,
    );
    if autostart {
        text.push_str("X-GNOME-Autostart-enabled=true\n");
    } else {
        // Clic droit sur Zanryo dans le menu : maintenance (mise à jour, réinitialisation, désinstallation).
        text.push_str(&format!(
            "Actions=manage;\n\n\
             [Desktop Action manage]\n\
             Name=Manage Zanryo\n\
             Name[fr]=Gérer Zanryo\n\
             Exec={} --maintenance\n",
            exec_arg(&root.join(UNINSTALLER))?
        ));
    }
    Ok(text)
}
/// `None` : absent ; `Some(true)` : une entrée posée par cet installeur pour ce dossier ;
/// `Some(false)` : autre chose au même nom (lien, dossier, entrée d’un autre programme).
fn ours(path: &Path, root: &Path) -> Result<Option<bool>> {
    // Les dossiers parents ne doivent pas être des liens ; l’entrée elle-même, si c’en est un,
    // n’est simplement pas à nous : jamais suivie, jamais effacée.
    package::safe_path(path.parent().context(tr("Chemin de raccourci invalide", "Invalid shortcut path"))?)?;
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    if !meta.is_file() || package::is_link(&meta) || meta.len() > 64 * 1024 {
        return Ok(Some(false));
    }
    let text = fs::read_to_string(path).unwrap_or_default();
    let marker = marker(root)?;
    Ok(Some(text.lines().any(|line| line == marker)))
}
/// Écriture atomique : un menu ne voit jamais une entrée à moitié écrite.
fn write_entry(path: &Path, text: &str) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let parent = path.parent().context(tr("Chemin de raccourci invalide", "Invalid shortcut path"))?;
    package::safe_path(parent)?;
    fs::create_dir_all(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(text.as_bytes())?;
    file.as_file().sync_all()?;
    file.as_file().set_permissions(fs::Permissions::from_mode(0o644))?;
    file.persist(path)?;
    Ok(())
}
/// Retire un raccourci s’il est bien à nous ; un raccourci étranger au même nom est gardé (rend
/// `false`) plutôt que de bloquer la désinstallation.
fn remove_shortcut(path: &Path, root: &Path) -> Result<bool> {
    match ours(path, root)? {
        None => Ok(true),
        Some(false) => Ok(false),
        Some(true) => {
            fs::remove_file(path)?;
            Ok(true)
        }
    }
}
fn shortcut(path: &Path, root: &Path, create: bool, autostart: bool) -> Result<()> {
    match ours(path, root)? {
        Some(false) => bail!(
            "{}",
            trf!("Raccourci existant non géré : {}", "Existing shortcut not managed by Zanryo: {}", path.display())
        ),
        None if !create => Ok(()),
        _ if create => write_entry(path, &entry(root, autostart)?),
        _ => Ok(fs::remove_file(path)?),
    }
}
pub fn register(paths: &Paths, receipt: &Receipt) -> Result<()> {
    shortcut(&paths.menu, &paths.root, true, false)?;
    shortcut(&paths.startup, &paths.root, receipt.startup, true)?;
    Ok(())
}
// Preserve exact pre-existing integration when any part of a transaction fails.
struct IntegrationBackup {
    links: Vec<(PathBuf, Option<Vec<u8>>)>,
}
impl IntegrationBackup {
    fn capture(paths: &Paths) -> Result<Self> {
        let mut links = vec![];
        for path in [&paths.menu, &paths.startup] {
            package::safe_path(path)?;
            links.push((path.clone(), if path.exists() { Some(fs::read(path)?) } else { None }));
        }
        Ok(Self { links })
    }
    fn restore(self, _paths: &Paths) -> Result<()> {
        for (path, bytes) in self.links {
            if let Some(bytes) = bytes {
                fs::write(path, bytes)?;
            } else if path.exists() {
                fs::remove_file(path)?;
            }
        }
        Ok(())
    }
}

/// Distribution courante, d’après `/etc/os-release` : `ID` puis `ID_LIKE`.
fn distribution() -> Vec<String> {
    let text = fs::read_to_string("/etc/os-release")
        .or_else(|_| fs::read_to_string("/usr/lib/os-release"))
        .unwrap_or_default();
    let mut ids = vec![];
    for key in ["ID=", "ID_LIKE="] {
        if let Some(value) = text.lines().find_map(|l| l.strip_prefix(key)) {
            ids.extend(value.trim_matches('"').split_whitespace().map(str::to_owned));
        }
    }
    ids
}
/// Commande d’installation de WebKitGTK 4.1 pour cette distribution, si on la connaît.
fn webkit_command(ids: &[String]) -> Option<&'static str> {
    let has = |names: &[&str]| ids.iter().any(|id| names.contains(&id.as_str()));
    if has(&["debian", "ubuntu"]) {
        Some("sudo apt install libwebkit2gtk-4.1-0")
    } else if has(&["fedora", "rhel", "centos"]) {
        Some("sudo dnf install webkit2gtk4.1")
    } else if has(&["arch"]) {
        Some("sudo pacman -S webkit2gtk-4.1")
    } else if has(&["suse", "opensuse"]) || ids.iter().any(|id| id.starts_with("opensuse")) {
        Some("sudo zypper install libwebkit2gtk-4_1-0")
    } else if has(&["alpine"]) {
        Some("sudo apk add webkit2gtk-4.1")
    } else {
        None
    }
}
/// Processus enfant lancé par [`check_runtime`] : charge WebKitGTK comme le fera Zanryo
/// (`RTLD_NOW` : toutes ses dépendances doivent se résoudre). Code 0 si tout est là.
/// Dans un processus à part pour ne jamais charger GTK dans la fenêtre de l’installeur.
pub fn probe_runtime() -> i32 {
    let name = std::ffi::CString::new(WEBKIT).unwrap();
    // SAFETY: nom terminé par NUL ; le module chargé est refermé aussitôt, puis le processus sort.
    unsafe {
        let handle = libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
        if handle.is_null() {
            let error = libc::dlerror();
            if !error.is_null() {
                eprintln!("{}", std::ffi::CStr::from_ptr(error).to_string_lossy());
            }
            return 1;
        }
        libc::dlclose(handle);
    }
    0
}
/// WebKitGTK 4.1 est-il installé ? Sinon, dit quoi installer pour cette distribution.
pub fn check_runtime() -> Result<()> {
    let output = Command::new(std::env::current_exe()?)
        .arg(PROBE)
        .stdin(Stdio::null())
        .output()?;
    if output.status.success() {
        return Ok(());
    }
    match webkit_command(&distribution()) {
        Some(command) => bail!(
            "{}",
            trf!(
                "WebKitGTK 4.1 requis, absent de ce système. Installez-le avec « {} », puis réessayez.",
                "WebKitGTK 4.1 is required and missing on this system. Install it with “{}”, then try again.",
                command
            )
        ),
        None => bail!(
            "{}",
            tr(
                "WebKitGTK 4.1 requis, absent de ce système. Installez le paquet webkit2gtk-4.1 de votre distribution, puis réessayez.",
                "WebKitGTK 4.1 is required and missing on this system. Install your distribution's webkit2gtk-4.1 package, then try again."
            )
        ),
    }
}

/// Un processus Zanryo tourne-t-il depuis ce dossier ? Sous Linux, rien n’empêche de remplacer un
/// exécutable en cours : c’est cette vérification qui le refuse, comme le verrou de Windows.
fn running_from(root: &Path) -> bool {
    let Ok(root) = fs::canonicalize(root) else {
        return false;
    };
    let me = std::process::id().to_string();
    let Ok(processes) = fs::read_dir("/proc") else {
        return false;
    };
    processes.flatten().any(|process| {
        let name = process.file_name();
        let Some(pid) = name.to_str() else {
            return false;
        };
        if pid == me || !pid.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        // Un exécutable remplacé ou effacé se lit « <chemin> (deleted) ».
        fs::read_link(process.path().join("exe")).is_ok_and(|exe| {
            exe.parent() == Some(root.as_path())
                && exe
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n == APP || n.strip_prefix(APP).is_some_and(|rest| rest.starts_with(' ')))
        })
    })
}
fn preflight(root: &Path) -> Result<()> {
    ensure!(
        !running_from(root),
        "{}",
        tr(
            "Zanryo est ouvert. Quittez-le depuis la zone de notification avant de réessayer",
            "Zanryo is running. Quit it from the notification area before trying again"
        )
    );
    Ok(())
}
pub fn install(
    paths: &Paths,
    stage: &Path,
    workspace: &Path,
    receipt: &Receipt,
    cancel: &AtomicBool,
) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let _lock = paths.lock()?;
    if let Some(installed) = package::owned_root(&paths.root)? {
        // The signed offer was checked before downloading. Another installer may
        // have committed a newer version since then: recheck under the install lock.
        ensure!(
            receipt.serial >= installed.serial,
            "{}",
            tr("Une publication plus récente a été installée pendant le téléchargement. Réessayez.",
               "A newer release was installed during the download. Try again.")
        );
        if let Ok(current) = semver::Version::parse(&installed.desktop) {
            ensure!(
                semver::Version::parse(&receipt.desktop)? >= current,
                "{}",
                tr("Une version plus récente a été installée pendant le téléchargement. Retour en arrière refusé.",
                   "A newer version was installed during the download. Downgrade refused.")
            );
        }
    }
    preflight(&paths.root)?;
    let tool = stage.join(UNINSTALLER);
    fs::copy(std::env::current_exe()?, &tool)?;
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o755))?;
    fs::write(stage.join("install.json"), serde_json::to_vec(receipt)?)?;
    let integration = IntegrationBackup::capture(paths)?;
    let backup = workspace.join("previous");
    if let Err(e) = package::replace(&paths.root, stage, &backup, cancel, || {
        register(paths, receipt)
    }) {
        integration
            .restore(paths)
            .context(tr("Restauration des raccourcis impossible", "Cannot restore shortcuts"))?;
        return Err(e);
    }
    // Backup contains only recognised application files. No recursive user directory deletion.
    if backup.exists() {
        package::remove_owned_files(&backup).context(tr("Nouvelle version installée, mais l'ancienne n'a pas pu être retirée ; nettoyage à réessayer", "New version installed, but the old one could not be removed; clean-up to retry"))?;
    }
    Ok(())
}
pub fn launch() -> Result<()> {
    use std::os::unix::process::CommandExt;
    let paths = Paths::user()?;
    package::owned_root(&paths.root)?.context(tr("Installation absente", "Not installed"))?;
    // Détaché de l’installeur : fermer l’installeur, ou son terminal, ne ferme pas Zanryo.
    Command::new(paths.root.join(APP))
        .current_dir(&paths.root)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()?;
    Ok(())
}

/// Installation présente pour cet utilisateur, même partielle : `Some(None)` quand son reçu est
/// illisible ou absent.
pub fn installed(paths: &Paths) -> Option<Option<Receipt>> {
    match package::owned_root(&paths.root) {
        Ok(Some(receipt)) => return Some(Some(receipt)),
        Ok(None) => (),
        Err(_) => return Some(None),
    }
    matches!(ours(&paths.menu, &paths.root), Ok(Some(true))).then_some(None)
}

/// Étapes de la désinstallation du programme, dans l’ordre.
pub fn uninstall_steps() -> [&'static str; 3] {
    [
        tr("Vérifications", "Checks"),
        tr("Raccourcis du menu des applications et du démarrage", "Application menu and login shortcuts"),
        tr("Fichiers du programme", "Program files"),
    ]
}

/// Désinstalle le programme, sans toucher aux données. Rejouable : reprend une désinstallation
/// partielle sans erreur. Rend ce qui a été gardé parce que ce n’est pas à Zanryo.
/// Sous Linux, `uninstall` peut s’effacer pendant qu’il tourne : pas de copie temporaire.
pub fn uninstall_program(paths: &Paths, mutex: &str, step: &mut dyn FnMut(usize)) -> Result<Vec<PathBuf>> {
    step(0);
    let lock = paths.lock()?;
    data::ensure_closed(mutex)?;
    preflight(&paths.root)?;
    step(1);
    let mut kept = vec![];
    for link in [&paths.menu, &paths.startup] {
        if !remove_shortcut(link, &paths.root)? {
            kept.push(link.clone());
        }
    }
    step(2);
    package::remove_program_files(&paths.root, &mut kept)?;
    package::finish_program_removal(&paths.root)?;
    let parent = paths.root.parent().context(tr("Dossier d'installation invalide", "Invalid installation folder"))?.to_path_buf();
    package::remove_stage_leftovers(&parent, &mut kept)?;
    drop(lock);
    let _ = fs::remove_file(parent.join(".zanryo-install.lock"));
    // `~/.local/share/zanryo` part aussi s’il est vide ; sinon il reste, avec ce qui y a été gardé.
    let _ = fs::remove_dir(&parent);
    Ok(kept)
}

/// Réinitialise Zanryo : efface ses données locales, garde le programme installé.
pub fn reset(paths: &Paths, data: &data::DataPaths, step: &mut dyn FnMut(usize)) -> Result<data::Kept> {
    let _lock = paths.lock()?;
    data::remove(data, step)
}

pub enum Start {
    Install,
    Maintenance(Option<Receipt>),
    Uninstall,
    /// Utilisé sous Windows seulement (copie temporaire du désinstalleur).
    #[allow(dead_code)]
    Exit,
}

/// Que faire au lancement : installer, maintenance ou désinstallation.
/// `--uninstall` ouvre directement la confirmation de désinstallation (terminal, scripts).
pub fn start() -> Start {
    let args: Vec<_> = std::env::args().collect();
    if args.iter().any(|s| s == "--uninstall") {
        return Start::Uninstall;
    }
    let installed = Paths::user().ok().and_then(|p| installed(&p));
    match installed {
        Some(receipt) => Start::Maintenance(receipt),
        None if args.iter().any(|s| s == "--maintenance") => Start::Maintenance(None),
        None => Start::Install,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package::MAGIC;
    /// Aucun Zanryo de test ne possède ce nom D-Bus.
    const NO_APP: &str = "zanryo-installer-tests-not-running.SingleInstance";
    fn isolated_paths(d: &tempfile::TempDir) -> Paths {
        Paths {
            root: d.path().join("app"),
            menu: d.path().join("menu/fr.kyaemma.zanryo.desktop"),
            startup: d.path().join("startup/fr.kyaemma.zanryo.desktop"),
        }
    }
    fn stage(d: &tempfile::TempDir, name: &str) -> PathBuf {
        let path = d.path().join(name);
        fs::create_dir(&path).unwrap();
        fs::write(path.join(APP), [MAGIC, b"fixture".as_slice()].concat()).unwrap();
        path
    }
    fn sleeper() -> PathBuf {
        ["/bin/sleep", "/usr/bin/sleep"].iter().map(PathBuf::from).find(|p| p.exists()).expect("sleep")
    }

    #[test]
    fn desktop_entries_escape_paths() {
        assert_eq!(exec_arg(Path::new("/home/a b/app")).unwrap(), r#""/home/a b/app""#);
        // `$`, guillemet et antislash : échappés pour l’argument, puis l’antislash pour la valeur.
        assert_eq!(exec_arg(Path::new("/x/$y\"z\\w")).unwrap(), r#""/x/\\$y\\"z\\\\w""#);
        assert_eq!(exec_arg(Path::new("/100%/app")).unwrap(), r#""/100%%/app""#);
        assert!(exec_arg(Path::new("/x\ny/app")).is_err());
        let text = entry(Path::new("/home/é x/zanryo/program"), false).unwrap();
        assert!(text.contains("Exec=\"/home/é x/zanryo/program/app\"\n"));
        assert!(text.contains("Exec=\"/home/é x/zanryo/program/uninstall\" --maintenance\n"));
        assert!(text.contains("Icon=/home/é x/zanryo/program/icon.png\n"));
        assert!(!entry(Path::new("/p"), true).unwrap().contains("Actions="));
    }

    #[test]
    fn isolated_shortcuts_startup_and_restore() {
        let d = tempfile::tempdir().unwrap();
        let paths = isolated_paths(&d);
        let backup = IntegrationBackup::capture(&paths).unwrap();
        fs::create_dir(&paths.root).unwrap();
        fs::write(paths.root.join(APP), b"fixture").unwrap();
        let mut receipt = Receipt::new("0.1.0-beta.2", 3, false);
        register(&paths, &receipt).unwrap();
        assert_eq!(ours(&paths.menu, &paths.root).unwrap(), Some(true));
        assert!(!paths.startup.exists());
        receipt.startup = true;
        register(&paths, &receipt).unwrap();
        assert_eq!(ours(&paths.startup, &paths.root).unwrap(), Some(true));
        receipt.startup = false;
        register(&paths, &receipt).unwrap();
        assert!(!paths.startup.exists());
        backup.restore(&paths).unwrap();
        assert!(!paths.menu.exists());
    }

    #[test]
    fn late_download_cannot_replace_a_newer_installation() {
        for incoming in [
            Receipt::new("0.1.0-beta.1", 6, false),
            Receipt::new("0.1.0-beta.2", 4, false),
        ] {
            let d = tempfile::tempdir().unwrap();
            let paths = isolated_paths(&d);
            fs::create_dir(&paths.root).unwrap();
            fs::write(paths.root.join(APP), [MAGIC, b"newer".as_slice()].concat()).unwrap();
            let installed = Receipt::new("0.1.0-beta.2", 5, false);
            let original = serde_json::to_vec(&installed).unwrap();
            fs::write(paths.root.join("install.json"), &original).unwrap();
            let result = install(&paths, &stage(&d, "late"), d.path(), &incoming, &AtomicBool::new(false));
            assert!(result.is_err(), "a stale download replaced the newer installation");
            assert_eq!(fs::read(paths.root.join("install.json")).unwrap(), original);
        }
    }

    #[test]
    fn full_isolated_install_reinstall_and_uninstall() {
        let d = tempfile::Builder::new().prefix("zanryo test-é-").tempdir().unwrap();
        let mut paths = isolated_paths(&d);
        paths.root = d.path().join("data/zanryo/program");
        let personal = d.path().join("personal.json");
        fs::write(&personal, b"keep").unwrap();
        install(&paths, &stage(&d, "stage1"), d.path(), &Receipt::new("0.1.0-beta.2", 1, true), &AtomicBool::new(false)).unwrap();
        assert!(paths.root.join(UNINSTALLER).exists());
        assert_eq!(ours(&paths.startup, &paths.root).unwrap(), Some(true));
        assert!(matches!(installed(&paths), Some(Some(_))));
        install(&paths, &stage(&d, "stage2"), d.path(), &Receipt::new("0.1.0-beta.2", 1, false), &AtomicBool::new(false)).unwrap();
        assert!(!paths.startup.exists());
        uninstall_program(&paths, NO_APP, &mut |_| ()).unwrap();
        assert!(!paths.root.exists());
        // Le dossier parent, vide, part aussi.
        assert!(!paths.root.parent().unwrap().exists());
        assert!(!paths.menu.exists());
        assert!(installed(&paths).is_none());
        assert_eq!(fs::read(personal).unwrap(), b"keep");
    }

    #[test]
    fn real_integration_failure_restores_previous_installation() {
        let d = tempfile::tempdir().unwrap();
        let mut paths = isolated_paths(&d);
        install(&paths, &stage(&d, "stage1"), d.path(), &Receipt::new("0.1.0-beta.2", 1, true), &AtomicBool::new(false)).unwrap();
        let old = fs::read(paths.root.join("install.json")).unwrap();
        let old_menu = paths.menu.clone();
        let blocked = d.path().join("blocked");
        fs::write(&blocked, b"not a directory").unwrap();
        paths.menu = blocked.join("link.desktop");
        assert!(
            install(&paths, &stage(&d, "stage2"), d.path(), &Receipt::new("0.1.0-beta.2", 1, false), &AtomicBool::new(false))
                .is_err()
        );
        assert_eq!(fs::read(paths.root.join("install.json")).unwrap(), old);
        assert!(paths.startup.exists());
        assert!(old_menu.exists());
        paths.menu = old_menu;
        uninstall_program(&paths, NO_APP, &mut |_| ()).unwrap();
    }

    #[test]
    fn partial_uninstall_resumes_and_foreign_shortcut_is_kept() {
        let d = tempfile::tempdir().unwrap();
        let paths = isolated_paths(&d);
        install(&paths, &stage(&d, "stage1"), d.path(), &Receipt::new("0.1.0-beta.2", 1, false), &AtomicBool::new(false)).unwrap();
        assert!(fs::read_to_string(&paths.menu).unwrap().contains("--maintenance"));
        // Une entrée « Zanryo » d’un autre programme, au même endroit : gardée.
        let other = d.path().join("Other");
        fs::create_dir(&other).unwrap();
        shortcut(&paths.startup, &other, true, true).unwrap();
        // Désinstallation interrompue : le reçu et le programme ont déjà disparu.
        fs::remove_file(paths.root.join("install.json")).unwrap();
        fs::remove_file(paths.root.join(APP)).unwrap();
        // Restes d’une installation interrompue, à côté du dossier du programme.
        let leftover = paths.root.parent().unwrap().join(".zanryo-stage-x");
        fs::create_dir_all(leftover.join("payload")).unwrap();
        fs::write(leftover.join("payload").join(APP), MAGIC).unwrap();
        // Le menu montre encore une installation, partielle.
        assert!(matches!(installed(&paths), Some(None)));
        let kept = uninstall_program(&paths, NO_APP, &mut |_| ()).unwrap();
        assert_eq!(kept, [paths.startup.clone()]);
        assert!(paths.startup.exists() && !paths.menu.exists());
        assert!(!paths.root.exists() && !leftover.exists());
        // Déjà désinstallé : relancer ne fait rien et ne signale pas d’erreur.
        uninstall_program(&paths, NO_APP, &mut |_| ()).unwrap();
        // Une entrée étrangère bloque l’installation plutôt que d’être écrasée.
        assert!(install(&paths, &stage(&d, "stage2"), d.path(), &Receipt::new("0.1.0-beta.2", 1, true), &AtomicBool::new(false)).is_err());
        assert!(!paths.root.exists());
    }

    #[test]
    fn symlinked_shortcut_is_never_followed() {
        let d = tempfile::tempdir().unwrap();
        let paths = isolated_paths(&d);
        let target = d.path().join("elsewhere.desktop");
        fs::write(&target, b"[Desktop Entry]\n").unwrap();
        fs::create_dir_all(paths.menu.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&target, &paths.menu).unwrap();
        // Un lien au nom de notre entrée : étranger, ni suivi ni effacé, quelle que soit la langue.
        assert_eq!(ours(&paths.menu, &paths.root).unwrap(), Some(false));
        assert!(!remove_shortcut(&paths.menu, &paths.root).unwrap());
        assert!(fs::symlink_metadata(&paths.menu).unwrap().file_type().is_symlink());
        assert_eq!(fs::read(&target).unwrap(), b"[Desktop Entry]\n");
    }

    #[test]
    fn uninstall_waits_for_zanryo_to_close() {
        let d = tempfile::tempdir().unwrap();
        let paths = isolated_paths(&d);
        install(&paths, &stage(&d, "stage1"), d.path(), &Receipt::new("0.1.0-beta.2", 1, false), &AtomicBool::new(false)).unwrap();
        let name = format!("zanryo-installer-tests-{}.SingleInstance", std::process::id());
        let bus = zbus::blocking::Connection::session().expect("bus D-Bus de session (dbus-run-session en CI)");
        bus.request_name(name.as_str()).unwrap();
        assert!(uninstall_program(&paths, &name, &mut |_| ()).is_err());
        assert!(paths.root.join(APP).exists() && paths.menu.exists());
        bus.release_name(name.as_str()).unwrap();
        uninstall_program(&paths, &name, &mut |_| ()).unwrap();
        assert!(!paths.root.exists());
    }

    #[test]
    fn running_application_refuses_replacement_and_removal() {
        let d = tempfile::tempdir().unwrap();
        let paths = isolated_paths(&d);
        install(&paths, &stage(&d, "stage1"), d.path(), &Receipt::new("0.1.0-beta.2", 1, false), &AtomicBool::new(false)).unwrap();
        // Un vrai processus lancé depuis le dossier du programme, sans nom D-Bus.
        fs::copy(sleeper(), paths.root.join(APP)).unwrap();
        let mut child = Command::new(paths.root.join(APP)).arg("30").spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(running_from(&paths.root));
        assert!(install(&paths, &stage(&d, "stage2"), d.path(), &Receipt::new("0.1.0-beta.2", 1, false), &AtomicBool::new(false)).is_err());
        assert!(uninstall_program(&paths, NO_APP, &mut |_| ()).is_err());
        assert!(paths.menu.exists());
        child.kill().unwrap();
        child.wait().unwrap();
        uninstall_program(&paths, NO_APP, &mut |_| ()).unwrap();
        assert!(!paths.root.exists());
    }

    #[test]
    fn distribution_hints() {
        let ids = |s: &str| s.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(webkit_command(&ids("linuxmint ubuntu debian")), Some("sudo apt install libwebkit2gtk-4.1-0"));
        assert_eq!(webkit_command(&ids("fedora")), Some("sudo dnf install webkit2gtk4.1"));
        assert_eq!(webkit_command(&ids("endeavouros arch artix")), Some("sudo pacman -S webkit2gtk-4.1"));
        assert_eq!(webkit_command(&ids("opensuse-tumbleweed suse opensuse")), Some("sudo zypper install libwebkit2gtk-4_1-0"));
        assert_eq!(webkit_command(&ids("nixos")), None);
    }
}
