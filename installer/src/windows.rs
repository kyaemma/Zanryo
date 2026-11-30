//! Windows integration is per-user only. Application data is never an install target.
use crate::package::{self, Receipt};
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
const UNINSTALL_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\fr.kyaemma.zanryo";

pub struct Paths {
    pub root: PathBuf,
    pub menu: PathBuf,
    pub startup: PathBuf,
    pub registry: String,
}
impl Paths {
    pub fn user() -> Result<Self> {
        let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").context("LOCALAPPDATA absent")?);
        let roaming = PathBuf::from(std::env::var_os("APPDATA").context("APPDATA absent")?);
        Ok(Self {
            root: local.join(r"Programs\Zanryo"),
            menu: roaming.join(r"Microsoft\Windows\Start Menu\Programs\Zanryo.lnk"),
            startup: roaming.join(r"Microsoft\Windows\Start Menu\Programs\Startup\Zanryo.lnk"),
            registry: UNINSTALL_KEY.into(),
        })
    }
    pub fn lock(&self) -> Result<File> {
        let parent = self
            .root
            .parent()
            .context("Dossier d'installation invalide")?;
        package::safe_path(parent)?;
        fs::create_dir_all(parent)?;
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(parent.join(".zanryo-install.lock"))?;
        lock.try_lock()
            .context("Une autre installation ou désinstallation est en cours")?;
        Ok(lock)
    }
}
fn ps(script: &str, vars: &[(&str, &std::ffi::OsStr)]) -> Result<()> {
    let mut cmd = Command::new("powershell.exe");
    cmd.creation_flags(NO_WINDOW)
        .args(["-NoProfile", "-NonInteractive", "-Command", script]);
    for (key, value) in vars {
        cmd.env(key, value);
    }
    let output = cmd.output()?;
    ensure!(
        output.status.success(),
        "Intégration Windows impossible : {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}
fn shortcut(path: &Path, root: &Path, create: bool) -> Result<()> {
    package::safe_path(path)?;
    if !create && !path.exists() {
        return Ok(());
    }
    fs::create_dir_all(path.parent().context("Chemin de raccourci invalide")?)?;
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
    key.set_value("DisplayName", &"Zanryo")?;
    key.set_value("DisplayVersion", &receipt.version)?;
    key.set_value("Publisher", &"kyaemma and Zanryo contributors")?;
    key.set_value("InstallLocation", &paths.root.to_string_lossy().as_ref())?;
    key.set_value(
        "DisplayIcon",
        &paths.root.join("icon.ico").to_string_lossy().as_ref(),
    )?;
    key.set_value(
        "UninstallString",
        &format!(
            "\"{}\" --uninstall",
            paths.root.join("uninstall.exe").display()
        ),
    )?;
    key.set_value("NoModify", &1u32)?;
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
        let _probe = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(entry.path())
            .context("Fichier verrouillé. Fermez Zanryo depuis le tray avant de réessayer")?;
    }
    Ok(())
}
pub fn install(
    paths: &Paths,
    stage: &Path,
    workspace: &Path,
    startup: bool,
    cancel: &AtomicBool,
) -> Result<()> {
    let _lock = paths.lock()?;
    package::owned_root(&paths.root)?;
    preflight(&paths.root)?;
    let receipt = Receipt {
        version: env!("CARGO_PKG_VERSION").into(),
        startup,
    };
    fs::copy(std::env::current_exe()?, stage.join("uninstall.exe"))?;
    fs::write(stage.join("install.json"), serde_json::to_vec(&receipt)?)?;
    let integration = IntegrationBackup::capture(paths)?;
    let backup = workspace.join("previous");
    if let Err(e) = package::replace(&paths.root, stage, &backup, cancel, || {
        register(paths, &receipt)
    }) {
        integration
            .restore(paths)
            .context("Restauration des raccourcis/registre impossible")?;
        return Err(e);
    }
    // Backup contains only recognised application files. No recursive user directory deletion.
    if backup.exists() {
        package::remove_owned_files(&backup).context("Nouvelle version installée, mais ancienne version encore verrouillée ; nettoyage à réessayer")?;
    }
    Ok(())
}
pub fn launch() -> Result<()> {
    let paths = Paths::user()?;
    package::owned_root(&paths.root)?.context("Installation absente")?;
    Command::new(paths.root.join("app.exe"))
        .current_dir(&paths.root)
        .spawn()?;
    Ok(())
}
fn message(text: &str, confirm: bool) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let text: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    let title: Vec<u16> = "Zanryo".encode_utf16().chain(Some(0)).collect();
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            if confirm {
                MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2
            } else {
                MB_OK | MB_ICONINFORMATION
            },
        ) == IDYES
    }
}
pub fn uninstall() -> Result<()> {
    if !message(
        "Désinstaller Zanryo pour cet utilisateur ? Fermez d'abord Zanryo depuis le tray. Vos données et connexions seront conservées.",
        true,
    ) {
        return Ok(());
    }
    let paths = Paths::user()?;
    uninstall_files(&paths)?;
    message(
        "Zanryo a été désinstallé. Vos données personnelles sont conservées.",
        false,
    );
    Ok(())
}
fn uninstall_files(paths: &Paths) -> Result<()> {
    let _lock = paths.lock()?;
    package::owned_root(&paths.root)?.context("Installation absente")?;
    preflight(&paths.root)?;
    shortcut(&paths.menu, &paths.root, false)?;
    shortcut(&paths.startup, &paths.root, false)?;
    package::remove_owned_files(&paths.root)?;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if hkcu.open_subkey(&paths.registry).is_ok() {
        hkcu.delete_subkey(&paths.registry)?;
    }
    Ok(())
}
/// Run removal from a private temporary copy so the installed uninstaller is not locked.
pub fn handle_uninstall_args() -> bool {
    let args: Vec<_> = std::env::args().collect();
    if args.iter().any(|s| s == "--uninstall-worker") {
        let Ok(exe) = std::env::current_exe() else {
            return true;
        };
        let valid = exe.parent() == Some(std::env::temp_dir().as_path())
            && exe.file_name().is_some_and(|n| {
                n.to_string_lossy().starts_with("zanryo-uninstall-")
                    && n.to_string_lossy().ends_with(".exe")
            });
        if !valid {
            message(
                "Le worker de désinstallation doit être une copie temporaire privée.",
                false,
            );
            return true;
        }
        if let Some(pid) = args.last().and_then(|s| s.parse::<u32>().ok()) {
            use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::*};
            unsafe {
                let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
                if !handle.is_null() {
                    WaitForSingleObject(handle, 10000);
                    CloseHandle(handle);
                }
            }
        } else {
            return true;
        }
        if let Err(e) = uninstall() {
            message(&format!("Désinstallation impossible : {e:#}"), false);
        }
        // The temporary copy cannot delete itself. A fixed script waits for this process;
        // its only deletion target is supplied as an environment value, never executable text.
        if let Ok(exe) = std::env::current_exe() {
            let _ = Command::new("powershell.exe").creation_flags(NO_WINDOW).args(["-NoProfile","-NonInteractive","-Command",r#"Wait-Process -Id $env:Z_PID -ErrorAction SilentlyContinue; Remove-Item -LiteralPath $env:Z_TEMP -ErrorAction SilentlyContinue"#]).env("Z_PID",std::process::id().to_string()).env("Z_TEMP",exe).spawn();
        }
        return true;
    }
    if args.iter().any(|s| s == "--uninstall") {
        let result = (|| -> Result<()> {
            let temp = tempfile::Builder::new()
                .prefix("zanryo-uninstall-")
                .suffix(".exe")
                .tempfile()?;
            fs::copy(std::env::current_exe()?, temp.path())?;
            let (_, path) = temp.keep()?;
            // The worker waits for this installed process to release its image.
            Command::new(path)
                .creation_flags(NO_WINDOW)
                .args(["--uninstall-worker", &std::process::id().to_string()])
                .spawn()?;
            Ok(())
        })();
        if let Err(e) = result {
            message(&format!("Désinstallation impossible : {e:#}"), false);
        }
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let mut receipt = Receipt {
            version: "test".into(),
            startup: false,
        };
        register(&paths, &receipt).unwrap();
        assert!(paths.menu.exists());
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
            true,
            &AtomicBool::new(false),
        )
        .unwrap();
        assert!(paths.root.join("uninstall.exe").exists());
        assert!(paths.startup.exists());
        install(
            &paths,
            &stage(&d, "stage2"),
            d.path(),
            false,
            &AtomicBool::new(false),
        )
        .unwrap();
        assert!(!paths.startup.exists());
        uninstall_files(&paths).unwrap();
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
            true,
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
                false,
                &AtomicBool::new(false)
            )
            .is_err()
        );
        assert_eq!(fs::read(paths.root.join("install.json")).unwrap(), old);
        assert!(paths.startup.exists());
        assert!(old_menu.exists());
        paths.menu = old_menu;
        uninstall_files(&paths).unwrap();
        before.restore(&paths).unwrap();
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
            false,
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
                false,
                &AtomicBool::new(false)
            )
            .is_err()
        );
        assert!(uninstall_files(&paths).is_err());
        assert!(paths.menu.exists());
        drop(lock);
        uninstall_files(&paths).unwrap();
    }
}
