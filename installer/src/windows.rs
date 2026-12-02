//! Windows integration is per-user only. Application data is never an install target.
use crate::{data, lang::tr, package::{self, Receipt}};
use anyhow::{Context, Result, ensure};
use std::os::windows::process::CommandExt;
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::AtomicBool,
};
use winreg::{RegKey, RegValue, enums::*};
const NO_WINDOW: u32 = 0x08000000;
const UNINSTALL_PARENT: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
#[cfg(not(feature = "qualification"))]
const DISPLAY_NAME: &str = "Zanryo";
#[cfg(feature = "qualification")]
const DISPLAY_NAME: &str = "Zanryo (qualification)";

pub struct Paths {
    pub root: PathBuf,
    pub menu: PathBuf,
    pub startup: PathBuf,
    pub registry: String,
}
impl Paths {
    pub fn user() -> Result<Self> {
        let (local, roaming) = data::profile()?;
        Ok(Self {
            root: local.join(r"Programs\Zanryo"),
            menu: roaming.join(r"Microsoft\Windows\Start Menu\Programs\Zanryo.lnk"),
            startup: roaming.join(r"Microsoft\Windows\Start Menu\Programs\Startup\Zanryo.lnk"),
            registry: format!(r"{UNINSTALL_PARENT}\{}", data::IDENTIFIER),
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
fn ps(script: &str, vars: &[(&str, &std::ffi::OsStr)]) -> Result<()> {
    let code = ps_code(script, vars)?;
    ensure!(code == 0, "{}", trf!("Intégration Windows impossible (code {})", "Windows integration failed (code {})", code));
    Ok(())
}
fn ps_code(script: &str, vars: &[(&str, &std::ffi::OsStr)]) -> Result<i32> {
    let mut cmd = Command::new("powershell.exe");
    cmd.creation_flags(NO_WINDOW)
        .args(["-NoProfile", "-NonInteractive", "-Command", script]);
    for (key, value) in vars {
        cmd.env(key, value);
    }
    let output = cmd.output()?;
    let code = output.status.code().unwrap_or(-1);
    ensure!(
        code == 0 || code == 3,
        "{}",
        trf!("Intégration Windows impossible : {}", "Windows integration failed: {}", String::from_utf8_lossy(&output.stderr))
    );
    Ok(code)
}
/// Retire un raccourci s’il mène bien à notre `app.exe` ; un raccourci étranger au même nom est
/// gardé (rend `false`) plutôt que de bloquer la désinstallation.
fn remove_shortcut(path: &Path, root: &Path) -> Result<bool> {
    package::safe_path(path)?;
    if !path.exists() {
        return Ok(true);
    }
    let code = ps_code(
        r#"$ErrorActionPreference='Stop'; $s=New-Object -ComObject WScript.Shell; $l=$s.CreateShortcut($env:Z_LINK); if (-not $l.TargetPath -or [IO.Path]::GetFullPath($l.TargetPath) -ne [IO.Path]::GetFullPath($env:Z_EXE)) { exit 3 }; Remove-Item -LiteralPath $env:Z_LINK"#,
        &[("Z_LINK", path.as_os_str()), ("Z_EXE", root.join("app.exe").as_os_str())],
    )?;
    Ok(code == 0)
}
fn shortcut(path: &Path, root: &Path, create: bool) -> Result<()> {
    package::safe_path(path)?;
    if !create && !path.exists() {
        return Ok(());
    }
    fs::create_dir_all(path.parent().context(tr("Chemin de raccourci invalide", "Invalid shortcut path"))?)?;
    ps(
        r#"$ErrorActionPreference='Stop'; $s=New-Object -ComObject WScript.Shell; $l=$s.CreateShortcut($env:Z_LINK); if ((Test-Path -LiteralPath $env:Z_LINK) -and [IO.Path]::GetFullPath($l.TargetPath) -ne [IO.Path]::GetFullPath($env:Z_EXE)) { throw 'Raccourci existant non géré' }; if ($env:Z_CREATE -eq 'yes') { $l.TargetPath=$env:Z_EXE; $l.WorkingDirectory=$env:Z_ROOT; $l.IconLocation=$env:Z_ICON; $l.Save() } else { Remove-Item -LiteralPath $env:Z_LINK }"#,
        &[
            ("Z_LINK", path.as_os_str()),
            ("Z_ROOT", root.as_os_str()),
            ("Z_EXE", root.join("app.exe").as_os_str()),
            ("Z_ICON", root.join("icon.ico").as_os_str()),
            (
                "Z_CREATE",
                std::ffi::OsStr::new(if create { "yes" } else { "no" }),
            ),
        ],
    )
}
pub fn register(paths: &Paths, receipt: &Receipt) -> Result<()> {
    shortcut(&paths.menu, &paths.root, true)?;
    shortcut(&paths.startup, &paths.root, receipt.startup)?;
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(&paths.registry)?;
    key.set_value("DisplayName", &DISPLAY_NAME)?;
    // Version de Zanryo Desktop, telle que les Paramètres Windows l’affichent ; l’installeur a la
    // sienne à part, puisqu’un même installeur pose plusieurs versions de Desktop.
    key.set_value("DisplayVersion", &receipt.desktop)?;
    key.set_value("InstallerVersion", &receipt.installer)?;
    key.set_value("Publisher", &"kyaemma and Zanryo contributors")?;
    key.set_value("InstallLocation", &paths.root.to_string_lossy().as_ref())?;
    key.set_value(
        "DisplayIcon",
        &paths.root.join("icon.ico").to_string_lossy().as_ref(),
    )?;
    let tool = paths.root.join("uninstall.exe");
    key.set_value("UninstallString", &format!("\"{}\" --uninstall", tool.display()))?;
    // « Modifier » dans les Paramètres Windows ouvre la maintenance (réinitialisation, réinstallation).
    key.set_value("ModifyPath", &format!("\"{}\" --maintenance", tool.display()))?;
    match key.delete_value("NoModify") {
        Ok(()) => (),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    key.set_value("NoRepair", &1u32)?;
    Ok(())
}
// Preserve exact pre-existing integration when any part of a transaction fails.
struct IntegrationBackup {
    links: Vec<(PathBuf, Option<Vec<u8>>)>,
    registry: Option<Vec<(String, RegValue)>>,
}
impl IntegrationBackup {
    fn capture(paths: &Paths) -> Result<Self> {
        let mut links = vec![];
        for path in [&paths.menu, &paths.startup] {
            package::safe_path(path)?;
            links.push((
                path.clone(),
                if path.exists() {
                    Some(fs::read(path)?)
                } else {
                    None
                },
            ));
        }
        let registry = match RegKey::predef(HKEY_CURRENT_USER).open_subkey(&paths.registry) {
            Ok(key) => Some(key.enum_values().collect::<std::io::Result<Vec<_>>>()?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        Ok(Self { links, registry })
    }
    fn restore(self, paths: &Paths) -> Result<()> {
        for (path, bytes) in self.links {
            if let Some(bytes) = bytes {
                fs::write(path, bytes)?;
            } else if path.exists() {
                fs::remove_file(path)?;
            }
        }
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Some(values) = self.registry {
            let (key, _) = hkcu.create_subkey(&paths.registry)?;
            let names = key
                .enum_values()
                .map(|v| v.map(|v| v.0))
                .collect::<std::io::Result<Vec<_>>>()?;
            for name in names {
                key.delete_value(name)?;
            }
            for (name, value) in values {
                key.set_raw_value(name, &value)?;
            }
        } else if hkcu.open_subkey(&paths.registry).is_ok() {
            hkcu.delete_subkey(&paths.registry)?;
        }
        Ok(())
    }
}
/// Le moteur web de Zanryo Desktop est-il là ? Sous Windows, WebView2 Runtime (Evergreen).
pub fn check_runtime() -> Result<()> {
    ensure!(
        webview_available(),
        "{}",
        tr(
            "WebView2 Runtime requis. Installez-le depuis https://developer.microsoft.com/microsoft-edge/webview2/ puis réessayez.",
            "WebView2 Runtime is required. Install it from https://developer.microsoft.com/microsoft-edge/webview2/ and try again."
        )
    );
    Ok(())
}
pub fn webview_available() -> bool {
    let key = r"Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].iter().any(|hive| {
        [KEY_WOW64_32KEY, KEY_WOW64_64KEY].iter().any(|view| {
            RegKey::predef(*hive)
                .open_subkey_with_flags(key, KEY_READ | view)
                .ok()
                .and_then(|k| k.get_value::<String, _>("pv").ok())
                .is_some_and(|v| {
                    v.split('.')
                        .filter_map(|s| s.parse::<u32>().ok())
                        .any(|n| n > 0)
                })
        })
    })
}
fn preflight(root: &Path) -> Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    if !root.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        // Seuls les fichiers ordinaires se verrouillent ; dossiers et liens inconnus restent hors champ.
        if !fs::symlink_metadata(entry.path())?.is_file() {
            continue;
        }
        let _probe = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(entry.path())
            .context(tr("Fichier verrouillé. Fermez Zanryo depuis la zone de notification avant de réessayer", "A file is locked. Quit Zanryo from the notification area before trying again"))?;
    }
    Ok(())
}
pub fn install(
    paths: &Paths,
    stage: &Path,
    workspace: &Path,
    receipt: &Receipt,
    cancel: &AtomicBool,
) -> Result<()> {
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
    fs::copy(std::env::current_exe()?, stage.join("uninstall.exe"))?;
    fs::write(stage.join("install.json"), serde_json::to_vec(receipt)?)?;
    let integration = IntegrationBackup::capture(paths)?;
    let backup = workspace.join("previous");
    if let Err(e) = package::replace(&paths.root, stage, &backup, cancel, || {
        register(paths, receipt)
    }) {
        integration
            .restore(paths)
            .context(tr("Restauration des raccourcis/registre impossible", "Cannot restore shortcuts/registry"))?;
        return Err(e);
    }
    // Backup contains only recognised application files. No recursive user directory deletion.
    if backup.exists() {
        package::remove_owned_files(&backup).context(tr("Nouvelle version installée, mais ancienne version encore verrouillée ; nettoyage à réessayer", "New version installed, but the old one is still locked; clean-up to retry"))?;
    }
    Ok(())
}
pub fn launch() -> Result<()> {
    let paths = Paths::user()?;
    package::owned_root(&paths.root)?.context(tr("Installation absente", "Not installed"))?;
    Command::new(paths.root.join("app.exe"))
        .current_dir(&paths.root)
        .spawn()?;
    Ok(())
}
fn message(text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let text: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    let title: Vec<u16> = "Zanryo".encode_utf16().chain(Some(0)).collect();
    // SAFETY: chaînes terminées par NUL, vivantes pendant l’appel.
    unsafe {
        MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONWARNING);
    }
}

/// Installation présente pour cet utilisateur, même partielle : `Some(None)` quand son reçu est
/// illisible ou absent.
pub fn installed(paths: &Paths) -> Option<Option<Receipt>> {
    match package::owned_root(&paths.root) {
        Ok(Some(receipt)) => return Some(Some(receipt)),
        Ok(None) => (),
        Err(_) => return Some(None),
    }
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(&paths.registry)
        .is_ok()
        .then_some(None)
}

/// Étapes de la désinstallation du programme, dans l’ordre.
pub fn uninstall_steps() -> [&'static str; 4] {
    [
        tr("Vérifications", "Checks"),
        tr("Raccourcis du menu Démarrer et du démarrage", "Start menu and startup shortcuts"),
        tr("Fichiers du programme", "Program files"),
        tr("Inscription dans les Paramètres Windows", "Windows Settings registration"),
    ]
}

/// Désinstalle le programme, sans toucher aux données. Rejouable : reprend une désinstallation
/// partielle sans erreur. Rend ce qui a été gardé parce que ce n’est pas à Zanryo.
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
    // L’inscription part avant `uninstall.exe` : tant qu’elle existe, il existe aussi.
    step(3);
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if hkcu.open_subkey(&paths.registry).is_ok() {
        hkcu.delete_subkey(&paths.registry)?;
    }
    package::finish_program_removal(&paths.root)?;
    let parent = paths.root.parent().context(tr("Dossier d'installation invalide", "Invalid installation folder"))?.to_path_buf();
    package::remove_stage_leftovers(&parent, &mut kept)?;
    drop(lock);
    let _ = fs::remove_file(parent.join(".zanryo-install.lock"));
    Ok(kept)
}

/// Réinitialise Zanryo : efface ses données locales, garde le programme installé.
pub fn reset(paths: &Paths, data: &data::DataPaths, step: &mut dyn FnMut(usize)) -> Result<data::Kept> {
    let _lock = paths.lock()?;
    data::remove(data, step)
}

/// Le programme en cours est-il le `uninstall.exe` installé ? Il ne peut alors pas s’effacer lui-même.
pub fn running_from_install(paths: &Paths) -> bool {
    let canon = |p: &Path| fs::canonicalize(p).ok();
    let exe = std::env::current_exe().ok().and_then(|e| e.parent().and_then(canon));
    exe.is_some() && exe == canon(&paths.root)
}

/// Relance la désinstallation depuis une copie temporaire privée, qui attend la fin de ce processus.
pub fn handoff_uninstall() -> Result<()> {
    let temp = tempfile::Builder::new()
        .prefix("zanryo-uninstall-")
        .suffix(".exe")
        .tempfile()?;
    fs::copy(std::env::current_exe()?, temp.path())?;
    let (_, path) = temp.keep()?;
    Command::new(path)
        .args(["--uninstall-worker", &std::process::id().to_string()])
        .spawn()?;
    Ok(())
}

pub enum Start {
    Install,
    Maintenance(Option<Receipt>),
    Uninstall,
    Exit,
}

/// Que faire au lancement : installer, maintenance, désinstallation (copie temporaire), ou rien.
pub fn start() -> Start {
    let args: Vec<_> = std::env::args().collect();
    if args.iter().any(|s| s == "--uninstall-worker") {
        let Ok(exe) = std::env::current_exe() else {
            return Start::Exit;
        };
        let name = exe
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let valid = exe.parent() == Some(std::env::temp_dir().as_path())
            && name.starts_with("zanryo-uninstall-")
            && name.ends_with(".exe");
        if !valid {
            message(tr("Le programme de désinstallation doit être une copie temporaire privée.", "The uninstaller must run from a private temporary copy."));
            return Start::Exit;
        }
        let Some(pid) = args.last().and_then(|s| s.parse::<u32>().ok()) else {
            return Start::Exit;
        };
        wait_for(pid);
        cleanup_workers(&exe);
        schedule_self_delete(&exe);
        return Start::Uninstall;
    }
    if args.iter().any(|s| s == "--uninstall") {
        if let Err(e) = handoff_uninstall() {
            message(&trf!("Désinstallation impossible : {:#}", "Uninstallation failed: {:#}", e));
        }
        return Start::Exit;
    }
    let installed = Paths::user().ok().and_then(|p| installed(&p));
    match installed {
        Some(receipt) => Start::Maintenance(receipt),
        None if args.iter().any(|s| s == "--maintenance") => Start::Maintenance(None),
        None => Start::Install,
    }
}

fn wait_for(pid: u32) {
    use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::*};
    // SAFETY: poignée ouverte pour la seule attente, refermée aussitôt.
    unsafe {
        let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !handle.is_null() {
            WaitForSingleObject(handle, 10000);
            CloseHandle(handle);
        }
    }
}

/// Copies temporaires laissées par une désinstallation précédente : seulement les nôtres, et
/// seulement celles qui ne tournent plus (Windows refuse d’effacer une image en cours d’exécution).
fn cleanup_workers(current: &Path) {
    let Ok(entries) = fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        if path != current
            && name.starts_with("zanryo-uninstall-")
            && name.ends_with(".exe")
            && entry.file_type().is_ok_and(|t| t.is_file())
        {
            let _ = fs::remove_file(path);
        }
    }
}

/// La copie temporaire ne peut pas s’effacer elle-même : un script fixe attend la fin de ce
/// processus, puis l’efface. Sa seule cible passe par une variable, jamais dans le texte exécuté.
fn schedule_self_delete(exe: &Path) {
    let _ = Command::new("powershell.exe")
        .creation_flags(NO_WINDOW)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            r#"Wait-Process -Id $env:Z_PID -ErrorAction SilentlyContinue; Remove-Item -LiteralPath $env:Z_TEMP -ErrorAction SilentlyContinue"#,
        ])
        .env("Z_PID", std::process::id().to_string())
        .env("Z_TEMP", exe)
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Aucun Zanryo de test ne tourne sous ce nom de mutex.
    const NO_APP: &str = "zanryo-installer-tests-not-running-sim";
    #[test]
    fn isolated_shortcuts_startup_registration_and_restore() {
        let d = tempfile::tempdir().unwrap();
        let name = d.path().file_name().unwrap().to_string_lossy();
        let paths = Paths {
            root: d.path().join("app"),
            menu: d.path().join("menu/Zanryo.lnk"),
            startup: d.path().join("startup/Zanryo.lnk"),
            registry: format!(r"Software\ZanryoInstallerTests\{name}"),
        };
        let backup = IntegrationBackup::capture(&paths).unwrap();
        fs::create_dir(&paths.root).unwrap();
        fs::write(paths.root.join("app.exe"), b"fixture").unwrap();
        let mut receipt = Receipt::new("0.1.0-beta.2", 3, false);
        register(&paths, &receipt).unwrap();
        assert!(paths.menu.exists());
        let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(&paths.registry).unwrap();
        assert_eq!(key.get_value::<String, _>("DisplayVersion").unwrap(), "0.1.0-beta.2");
        assert_eq!(key.get_value::<String, _>("InstallerVersion").unwrap(), env!("CARGO_PKG_VERSION"));
        drop(key);
        assert!(!paths.startup.exists());
        receipt.startup = true;
        register(&paths, &receipt).unwrap();
        assert!(paths.startup.exists());
        receipt.startup = false;
        register(&paths, &receipt).unwrap();
        assert!(!paths.startup.exists());
        backup.restore(&paths).unwrap();
        assert!(!paths.menu.exists());
        assert!(
            RegKey::predef(HKEY_CURRENT_USER)
                .open_subkey(&paths.registry)
                .is_err()
        );
    }
    fn isolated_paths(d: &tempfile::TempDir) -> Paths {
        let name = d.path().file_name().unwrap().to_string_lossy();
        Paths {
            root: d.path().join("app"),
            menu: d.path().join("menu/Zanryo.lnk"),
            startup: d.path().join("startup/Zanryo.lnk"),
            registry: format!(r"Software\ZanryoInstallerTests\{name}"),
        }
    }
    fn stage(d: &tempfile::TempDir, name: &str) -> PathBuf {
        let path = d.path().join(name);
        fs::create_dir(&path).unwrap();
        fs::write(path.join("app.exe"), b"MZfixture").unwrap();
        path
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
            fs::write(paths.root.join("app.exe"), b"MZnewer").unwrap();
            let installed = Receipt::new("0.1.0-beta.2", 5, false);
            let original = serde_json::to_vec(&installed).unwrap();
            fs::write(paths.root.join("install.json"), &original).unwrap();
            let integration = IntegrationBackup::capture(&paths).unwrap();
            // Another installer has finished while this older signed offer was downloading.
            let result = install(
                &paths, &stage(&d, "late"), d.path(), &incoming, &AtomicBool::new(false),
            );
            let after = fs::read(paths.root.join("install.json")).unwrap();
            integration.restore(&paths).unwrap();
            package::remove_owned_files(&paths.root).unwrap();
            assert!(result.is_err(), "a stale download replaced the newer installation");
            assert_eq!(after, original);
        }
    }
    #[test]
    fn full_isolated_install_reinstall_and_uninstall() {
        let d = tempfile::Builder::new()
            .prefix("zanryo test-é-")
            .tempdir()
            .unwrap();
        let mut paths = isolated_paths(&d);
        paths.root = d.path().join("Programs/Zanryo");
        let personal = d.path().join("personal.json");
        fs::write(&personal, b"keep").unwrap();
        install(
            &paths,
            &stage(&d, "stage1"),
            d.path(),
            &Receipt::new("0.1.0-beta.2", 1, true),
            &AtomicBool::new(false),
        )
        .unwrap();
        assert!(paths.root.join("uninstall.exe").exists());
        assert!(paths.startup.exists());
        install(
            &paths,
            &stage(&d, "stage2"),
            d.path(),
            &Receipt::new("0.1.0-beta.2", 1, false),
            &AtomicBool::new(false),
        )
        .unwrap();
        assert!(!paths.startup.exists());
        uninstall_program(&paths, NO_APP, &mut |_| ()).unwrap();
        assert!(!paths.root.exists());
        assert!(!paths.menu.exists());
        assert!(
            RegKey::predef(HKEY_CURRENT_USER)
                .open_subkey(&paths.registry)
                .is_err()
        );
        assert_eq!(fs::read(personal).unwrap(), b"keep");
    }
    #[test]
    fn real_integration_failure_restores_previous_installation() {
        let d = tempfile::tempdir().unwrap();
        let mut paths = isolated_paths(&d);
        let before = IntegrationBackup::capture(&paths).unwrap();
        install(
            &paths,
            &stage(&d, "stage1"),
            d.path(),
            &Receipt::new("0.1.0-beta.2", 1, true),
            &AtomicBool::new(false),
        )
        .unwrap();
        let old = fs::read(paths.root.join("install.json")).unwrap();
        let old_menu = paths.menu.clone();
        let blocked = d.path().join("blocked");
        fs::write(&blocked, b"not a directory").unwrap();
        paths.menu = blocked.join("link.lnk");
        assert!(
            install(
                &paths,
                &stage(&d, "stage2"),
                d.path(),
                &Receipt::new("0.1.0-beta.2", 1, false),
                &AtomicBool::new(false)
            )
            .is_err()
        );
        assert_eq!(fs::read(paths.root.join("install.json")).unwrap(), old);
        assert!(paths.startup.exists());
        assert!(old_menu.exists());
        paths.menu = old_menu;
        uninstall_program(&paths, NO_APP, &mut |_| ()).unwrap();
        before.restore(&paths).unwrap();
    }
    #[test]
    fn partial_uninstall_resumes_and_foreign_shortcut_is_kept() {
        let d = tempfile::tempdir().unwrap();
        let paths = isolated_paths(&d);
        install(&paths, &stage(&d, "stage1"), d.path(), &Receipt::new("0.1.0-beta.2", 1, false), &AtomicBool::new(false)).unwrap();
        let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(&paths.registry).unwrap();
        let modify: String = key.get_value("ModifyPath").unwrap();
        assert!(modify.ends_with("--maintenance"));
        assert!(key.get_value::<u32, _>("NoModify").is_err());
        drop(key);
        // Un raccourci « Zanryo » d’un autre programme, au même endroit : gardé.
        let other = d.path().join("Other");
        fs::create_dir(&other).unwrap();
        shortcut(&paths.startup, &other, true).unwrap();
        // Désinstallation interrompue : le reçu et le programme ont déjà disparu.
        fs::remove_file(paths.root.join("install.json")).unwrap();
        fs::remove_file(paths.root.join("app.exe")).unwrap();
        // Restes d’une installation interrompue, à côté du dossier du programme.
        let leftover = paths.root.parent().unwrap().join(".zanryo-stage-x");
        fs::create_dir_all(leftover.join("payload")).unwrap();
        fs::write(leftover.join("payload/app.exe"), b"MZ").unwrap();
        let kept = uninstall_program(&paths, NO_APP, &mut |_| ()).unwrap();
        assert_eq!(kept, [paths.startup.clone()]);
        assert!(paths.startup.exists() && !paths.menu.exists());
        assert!(!paths.root.exists() && !leftover.exists());
        assert!(RegKey::predef(HKEY_CURRENT_USER).open_subkey(&paths.registry).is_err());
        // Déjà désinstallé : relancer ne fait rien et ne signale pas d’erreur.
        uninstall_program(&paths, NO_APP, &mut |_| ()).unwrap();
        fs::remove_file(&paths.startup).unwrap();
    }
    #[test]
    fn uninstall_waits_for_zanryo_to_close() {
        use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::CreateMutexW};
        let d = tempfile::tempdir().unwrap();
        let paths = isolated_paths(&d);
        install(&paths, &stage(&d, "stage1"), d.path(), &Receipt::new("0.1.0-beta.2", 1, false), &AtomicBool::new(false)).unwrap();
        let name = format!("zanryo-installer-tests-{}-sim", std::process::id());
        let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        let mutex = unsafe { CreateMutexW(std::ptr::null(), 1, wide.as_ptr()) };
        assert!(uninstall_program(&paths, &name, &mut |_| ()).is_err());
        assert!(paths.root.join("app.exe").exists() && paths.menu.exists());
        unsafe { CloseHandle(mutex) };
        uninstall_program(&paths, &name, &mut |_| ()).unwrap();
        assert!(!paths.root.exists());
    }
    #[test]
    fn running_application_refuses_replacement_and_removal() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = tempfile::tempdir().unwrap();
        let paths = isolated_paths(&d);
        install(
            &paths,
            &stage(&d, "stage1"),
            d.path(),
            &Receipt::new("0.1.0-beta.2", 1, false),
            &AtomicBool::new(false),
        )
        .unwrap();
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(paths.root.join("app.exe"))
            .unwrap();
        assert!(
            install(
                &paths,
                &stage(&d, "stage2"),
                d.path(),
                &Receipt::new("0.1.0-beta.2", 1, false),
                &AtomicBool::new(false)
            )
            .is_err()
        );
        assert!(uninstall_program(&paths, NO_APP, &mut |_| ()).is_err());
        assert!(paths.menu.exists());
        drop(lock);
        uninstall_program(&paths, NO_APP, &mut |_| ()).unwrap();
    }
}
