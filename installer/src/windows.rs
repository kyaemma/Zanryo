//! Windows integration is per-user only. Application data is never an install target.
use crate::{
    data,
    diagnostic::{self, Diagnostic},
    flow::UninstallData,
    handoff,
    lang::{ErrorKind, UiError, tr},
    package::{self, Receipt},
};
mod legacy;
#[cfg(all(test, feature = "qualification"))]
mod legacy_tests;
use anyhow::{Context, Result, ensure};
use legacy::LegacyPaths;
pub use legacy::{Detected, detect, ensure_migration_version, migrate};
use std::os::windows::process::CommandExt;
use std::{
    ffi::OsString,
    fs::{self, File},
    num::NonZeroU32,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::AtomicBool,
};
use winreg::{RegKey, RegValue, enums::*, types::ToRegValue};
const NO_WINDOW: u32 = 0x08000000;
const UNINSTALL_PARENT: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
#[cfg(not(feature = "qualification"))]
const DISPLAY_NAME: &str = "Zanryo";
#[cfg(feature = "qualification")]
const DISPLAY_NAME: &str = concat!("Zanryo (qualification", env!("ZANRYO_QUALIFY_LABEL"), ")");

pub struct Paths {
    pub root: PathBuf,
    pub menu: PathBuf,
    pub startup: PathBuf,
    pub registry: String,
    legacy: LegacyPaths,
}
impl Paths {
    pub fn user() -> Result<Self> {
        let (local, roaming) = data::profile()?;
        Ok(Self {
            root: local.join(r"Programs\Zanryo"),
            menu: roaming.join(r"Microsoft\Windows\Start Menu\Programs\Zanryo.lnk"),
            startup: roaming.join(r"Microsoft\Windows\Start Menu\Programs\Startup\Zanryo.lnk"),
            registry: format!(r"{UNINSTALL_PARENT}\{}", data::IDENTIFIER),
            legacy: LegacyPaths::user(&local, &roaming)?,
        })
    }
    pub fn lock(&self) -> Result<File> {
        let parent = self
            .root
            .parent()
            .context(tr("Dossier d'installation invalide", "Invalid installation folder"))?;
        package::safe_path(parent)?;
        fs::create_dir_all(parent)?;
        let lock_path = parent.join(".zanryo-install.lock");
        package::safe_path(&lock_path)?;
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock_path)?;
        lock.try_lock().context(Diagnostic::new(ErrorKind::Busy))?;
        Ok(lock)
    }
}
fn ps_output(script: &str, vars: &[(&str, &std::ffi::OsStr)]) -> Result<std::process::Output> {
    let script = format!(
        "[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); \
         $OutputEncoding=[Console]::OutputEncoding; $ErrorActionPreference='Stop'; \
         try {{ {script} }} catch {{ \
            [Console]::Error.WriteLine(('0x{{0:X8}}' -f $_.Exception.HResult)); exit 1 \
         }}"
    );
    let mut cmd = Command::new("powershell.exe");
    cmd.creation_flags(NO_WINDOW)
        .args(["-NoProfile", "-NonInteractive", "-Command", &script]);
    for (key, value) in vars {
        cmd.env(key, value);
    }
    diagnostic::wrap(cmd.output().map_err(Into::into), ErrorKind::Integration)
}

fn ps_code(script: &str, vars: &[(&str, &std::ffi::OsStr)]) -> Result<i32> {
    let output = ps_output(script, vars)?;
    let code = output.status.code().unwrap_or(-1);
    if matches!(code, 0 | 3) {
        return Ok(code);
    }
    // Only the fixed HRESULT emitted by the wrapper is retained. The host can also write
    // startup failures to stderr, so never display or log that stream.
    let hresult = std::str::from_utf8(&output.stderr)
        .ok()
        .and_then(|s| s.trim().strip_prefix("0x"))
        .filter(|s| s.len() == 8)
        .and_then(|s| u32::from_str_radix(s, 16).ok());
    let kind = match hresult {
        Some(0x80070020 | 0x80070021) => ErrorKind::Locked,
        _ => ErrorKind::Integration,
    };
    Err(anyhow::anyhow!(
        "PowerShell exit {code}, HRESULT {hresult:?}"
    ))
    .context(Diagnostic::new(kind))
}

fn path_exists(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn shortcut_exists(path: &Path) -> Result<bool> {
    package::safe_path(path)?;
    if !path_exists(path)? {
        return Ok(false);
    }
    ensure!(
        package::plain_file(path)?,
        Diagnostic::new(ErrorKind::ForeignShortcut)
    );
    Ok(true)
}

fn shortcut_points_to(path: &Path, root: &Path) -> Result<bool> {
    if !shortcut_exists(path)? {
        return Ok(false);
    }
    let code = ps_code(
        r#"$s=New-Object -ComObject WScript.Shell; $l=$s.CreateShortcut($env:Z_LINK);
        if (-not $l.TargetPath -or $l.Arguments -or -not [string]::Equals([IO.Path]::GetFullPath($l.TargetPath), [IO.Path]::GetFullPath($env:Z_EXE), [StringComparison]::OrdinalIgnoreCase)) { exit 3 }"#,
        &[("Z_LINK", path.as_os_str()), ("Z_EXE", root.join("app.exe").as_os_str())],
    )?;
    Ok(code == 0)
}

/// Retire un raccourci s’il mène bien à notre app.exe ; garde les raccourcis étrangers.
fn remove_shortcut(path: &Path, root: &Path) -> Result<bool> {
    if !shortcut_exists(path)? {
        return Ok(true);
    }
    if !shortcut_points_to(path, root)? {
        return Ok(false);
    }
    diagnostic::wrap(
        fs::remove_file(path).map_err(Into::into),
        ErrorKind::Integration,
    )?;
    Ok(true)
}

fn shortcut(path: &Path, root: &Path, create: bool) -> Result<()> {
    write_shortcut(path, root, root, create)
}

fn write_shortcut(path: &Path, root: &Path, previous: &Path, create: bool) -> Result<()> {
    let exists = shortcut_exists(path)?;
    if !create && !exists {
        return Ok(());
    }
    fs::create_dir_all(path.parent().context("Shortcut parent")?)?;
    let code = ps_code(
        r#"$s=New-Object -ComObject WScript.Shell; $l=$s.CreateShortcut($env:Z_LINK);
        if ((Test-Path -LiteralPath $env:Z_LINK) -and
            (-not $l.TargetPath -or $l.Arguments -or -not [string]::Equals([IO.Path]::GetFullPath($l.TargetPath), [IO.Path]::GetFullPath($env:Z_OLD_EXE), [StringComparison]::OrdinalIgnoreCase))) { exit 3 };
        if ($env:Z_CREATE -eq 'yes') { $l.TargetPath=$env:Z_EXE; $l.WorkingDirectory=$env:Z_ROOT; $l.IconLocation=$env:Z_ICON; $l.Save() }
        else { Remove-Item -LiteralPath $env:Z_LINK }"#,
        &[
            ("Z_LINK", path.as_os_str()),
            ("Z_ROOT", root.as_os_str()),
            ("Z_EXE", root.join("app.exe").as_os_str()),
            ("Z_OLD_EXE", previous.join("app.exe").as_os_str()),
            ("Z_ICON", root.join("icon.ico").as_os_str()),
            (
                "Z_CREATE",
                std::ffi::OsStr::new(if create { "yes" } else { "no" }),
            ),
        ],
    )?;
    ensure!(code == 0, Diagnostic::new(ErrorKind::ForeignShortcut));
    Ok(())
}
pub fn register(paths: &Paths, receipt: &Receipt) -> Result<()> {
    shortcut(&paths.menu, &paths.root, true)?;
    shortcut(&paths.startup, &paths.root, receipt.startup)?;
    register_settings(paths, receipt)
}
fn register_settings(paths: &Paths, receipt: &Receipt) -> Result<()> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(&paths.registry)?;
    for (name, value) in settings_values(paths, receipt) {
        key.set_raw_value(name, &value)?;
    }
    match key.delete_value("NoModify") {
        Ok(()) => (),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    Ok(())
}

fn settings_values(paths: &Paths, receipt: &Receipt) -> [(&'static str, RegValue); 9] {
    let tool = paths.root.join("uninstall.exe");
    [
        ("DisplayName", DISPLAY_NAME.to_reg_value()),
        ("DisplayVersion", receipt.desktop.to_reg_value()),
        ("InstallerVersion", receipt.installer.to_reg_value()),
        ("Publisher", "kyaemma".to_reg_value()),
        (
            "InstallLocation",
            paths.root.to_string_lossy().as_ref().to_reg_value(),
        ),
        (
            "DisplayIcon",
            paths
                .root
                .join("icon.ico")
                .to_string_lossy()
                .as_ref()
                .to_reg_value(),
        ),
        (
            "ModifyPath",
            format!("\"{}\" --maintenance", tool.display()).to_reg_value(),
        ),
        (
            "UninstallString",
            format!("\"{}\" --uninstall", tool.display()).to_reg_value(),
        ),
        ("NoRepair", 1u32.to_reg_value()),
    ]
}

fn recognized_settings(paths: &Paths) -> Result<bool> {
    let Some(key) = open_registry(&paths.registry)? else {
        return Ok(false);
    };
    let expected = format!(
        "\"{}\" --uninstall",
        paths.root.join("uninstall.exe").display()
    );
    Ok(key
        .get_value::<String, _>("DisplayName")
        .is_ok_and(|value| value == DISPLAY_NAME)
        && key
            .get_value::<String, _>("InstallLocation")
            .is_ok_and(|value| value == paths.root.to_string_lossy())
        && key
            .get_value::<String, _>("UninstallString")
            .is_ok_and(|value| value == expected))
}

fn guard_current_settings(paths: &Paths) -> Result<()> {
    ensure!(
        open_registry(&paths.registry)?.is_none() || recognized_settings(paths)?,
        Diagnostic::new(ErrorKind::UnknownInstallation)
    );
    Ok(())
}

fn prepare_stage(stage: &Path, receipt: &Receipt) -> Result<()> {
    fs::copy(std::env::current_exe()?, stage.join("uninstall.exe"))?;
    fs::write(stage.join("install.json"), serde_json::to_vec(receipt)?)?;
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
            let bytes = shortcut_exists(path)?.then(|| fs::read(path)).transpose()?;
            links.push((path.clone(), bytes));
        }
        let registry = registry_values(&paths.registry)?;
        Ok(Self { links, registry })
    }
    fn restore(self, paths: &Paths) -> Result<()> {
        let mut result = Ok(());
        for (path, bytes) in self.links {
            let restored = (|| {
                package::safe_path(&path)?;
                if let Some(bytes) = bytes {
                    fs::write(&path, bytes)?;
                } else if shortcut_exists(&path)? {
                    fs::remove_file(&path)?;
                }
                Ok(())
            })();
            result = result.and(restored);
        }
        let restored = restore_registry(&paths.registry, self.registry);
        result.and(restored)
    }
}

fn open_registry(path: &str) -> std::io::Result<Option<RegKey>> {
    match RegKey::predef(HKEY_CURRENT_USER).open_subkey(path) {
        Ok(key) => Ok(Some(key)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn registry_values(path: &str) -> Result<Option<Vec<(String, RegValue)>>> {
    Ok(open_registry(path)?
        .map(|key| key.enum_values().collect::<std::io::Result<_>>())
        .transpose()?)
}

fn restore_registry(path: &str, snapshot: Option<Vec<(String, RegValue)>>) -> Result<()> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Some(values) = snapshot {
        let (key, _) = hkcu.create_subkey(path)?;
        let names = key
            .enum_values()
            .map(|v| v.map(|v| v.0))
            .collect::<std::io::Result<Vec<_>>>()?;
        for name in names {
            if !values.iter().any(|(previous, _)| previous == &name) {
                key.delete_value(name)?;
            }
        }
        for (name, value) in values {
            key.set_raw_value(name, &value)?;
        }
    } else if open_registry(path)?.is_some() {
        hkcu.delete_subkey(path)?;
    }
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
    package::safe_path(root)?;
    if !root.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        // Only files the transaction can remove or replace need to be writable.
        if !package::INSTALLED
            .iter()
            .any(|name| entry.file_name() == *name)
            || !package::plain_file(&entry.path())?
        {
            continue;
        }
        let _probe = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(entry.path())?;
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
    legacy::guard_current_mutation(paths)?;
    guard_current_settings(paths)?;
    let mut receipt = receipt.clone();
    if let Some(installed) = diagnostic::wrap(
        package::owned_root(&paths.root),
        ErrorKind::UnknownInstallation,
    )? {
        receipt.migrated_desktop = installed.migrated_desktop;
        receipt.migrated_run = installed.migrated_run;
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
    } else {
        ensure!(
            open_registry(&paths.registry)?.is_none(),
            Diagnostic::new(ErrorKind::UnknownInstallation)
        );
    }
    preflight(&paths.root)?;
    prepare_stage(stage, &receipt)?;
    for link in [&paths.menu, &paths.startup] {
        ensure!(
            !shortcut_exists(link)? || shortcut_points_to(link, &paths.root)?,
            Diagnostic::new(ErrorKind::ForeignShortcut)
        );
    }
    let integration = IntegrationBackup::capture(paths)?;
    let backup = workspace.join("previous");
    if let Err(e) = package::replace(&paths.root, stage, &backup, cancel, || {
        diagnostic::wrap(register(paths, &receipt), ErrorKind::Integration)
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
    legacy::current_receipt(&paths)?.context(tr("Installation absente", "Not installed"))?;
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

/// Étapes de la désinstallation du programme, dans l’ordre.
pub fn uninstall_steps() -> [&'static str; 4] {
    [
        tr("Vérifications", "Checks"),
        tr("Raccourcis du menu Démarrer et du démarrage", "Start menu and startup shortcuts"),
        tr("Fichiers du programme", "Program files"),
        tr("Inscription dans les Paramètres Windows", "Windows Settings registration"),
    ]
}

pub fn uninstall(
    paths: &Paths,
    data: &data::DataPaths,
    choice: UninstallData,
    step: &mut dyn FnMut(usize),
) -> Result<Vec<PathBuf>> {
    let _lock = paths.lock()?;
    if choice == UninstallData::Erase {
        data.check_erase_paths()?;
    }
    let mut kept = remove_program(paths, &data.mutex, step)?;
    if choice == UninstallData::Erase {
        let offset = uninstall_steps().len();
        let data = data::remove(data, &mut |i| step(offset + i))
            .context(Diagnostic::new(ErrorKind::UninstalledDataRemaining))?;
        kept.extend(data.0);
    }
    Ok(kept)
}

#[cfg(test)]
fn uninstall_program(
    paths: &Paths,
    mutex: &str,
    step: &mut dyn FnMut(usize),
) -> Result<Vec<PathBuf>> {
    let _lock = paths.lock()?;
    remove_program(paths, mutex, step)
}

/// Remove only recognized program files and integration. Interrupted removal can be retried.
fn remove_program(paths: &Paths, mutex: &str, step: &mut dyn FnMut(usize)) -> Result<Vec<PathBuf>> {
    step(0);
    legacy::guard_current_mutation(paths)?;
    guard_current_settings(paths)?;
    data::ensure_closed(mutex)?;
    preflight(&paths.root)?;
    step(1);
    let mut kept = vec![];
    for link in [&paths.menu, &paths.startup] {
        if !remove_shortcut(link, &paths.root)? {
            kept.push(link.clone());
        }
    }
    if let Some(receipt) = legacy::current_receipt(paths).ok().flatten() {
        if receipt.migrated_desktop && !remove_shortcut(&paths.legacy.desktop, &paths.root)? {
            kept.push(paths.legacy.desktop.clone());
        }
        if receipt.migrated_run && !legacy::remove_migrated_run(paths)? {
            kept.push(PathBuf::from(format!(
                r"HKCU\{}\Zanryo",
                paths.legacy.run_key
            )));
        }
    } else {
        legacy::report_unclaimed_integration(paths, &mut kept)?;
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
    package::report_staging_dirs(&parent, &mut kept)?;
    Ok(kept)
}

/// Réinitialise Zanryo : efface ses données locales, garde le programme installé.
pub fn reset(paths: &Paths, data: &data::DataPaths, step: &mut dyn FnMut(usize)) -> Result<data::Kept> {
    let _lock = paths.lock()?;
    legacy::guard_current_mutation(paths)?;
    guard_current_settings(paths)?;
    data::remove(data, step)
}

/// Le programme en cours peut-il verrouiller le dossier qu’il veut modifier ?
fn running_from_install(paths: &Paths) -> bool {
    let exe = std::env::current_exe().and_then(fs::canonicalize).ok();
    let root = fs::canonicalize(&paths.root).ok();
    exe.as_deref()
        .and_then(Path::parent)
        .is_some_and(|p| Some(p) == root.as_deref())
}

fn handoff(mode: handoff::Mode, lang: Option<&str>) -> Result<()> {
    let temp = tempfile::Builder::new()
        .prefix(handoff::WORKER_PREFIX)
        .tempdir()?;
    let worker = temp.path().join(handoff::WORKER_EXE);
    fs::copy(std::env::current_exe()?, &worker)?;
    let mut command = Command::new(worker);
    // The Settings launcher may have used the installed directory as its own working directory.
    command
        .current_dir(temp.path())
        .args([mode.worker_flag(), &std::process::id().to_string()]);
    if let Some(lang) = lang {
        command.args(["--lang", lang]);
    }
    command.spawn()?;
    let _ = temp.keep();
    Ok(())
}

pub enum Start {
    Install { kept_legacy_dir: bool },
    Maintenance(Receipt, bool),
    Migration(bool),
    Blocked(UiError),
    Uninstall,
    Exit,
}

pub fn start(args: &[OsString], lang: Option<&str>) -> Start {
    use handoff::Launch;
    let paths = Paths::user().ok();
    let from_install = paths.as_ref().is_some_and(running_from_install);
    let result = match handoff::route(args, from_install) {
        Launch::Handoff(mode) => handoff(mode, lang).map(|()| Start::Exit),
        Launch::Worker(mode, pid) => open_worker(mode, pid, paths.as_ref()),
        Launch::InvalidWorker => Err(anyhow::anyhow!(tr(
            "Lancement de maintenance invalide.",
            "Invalid maintenance launch."
        ))),
        Launch::Open { maintenance } => return open_installer(paths.as_ref(), maintenance),
    };
    match result {
        Ok(start) => start,
        Err(e) => {
            message(diagnostic::ui(&e).message());
            Start::Exit
        }
    }
}

fn open_installer(paths: Option<&Paths>, maintenance: bool) -> Start {
    let detected = paths
        .ok_or_else(|| Diagnostic::new(ErrorKind::UnknownInstallation).into())
        .and_then(detect);
    match detected {
        Ok(Detected::Current(receipt)) => Start::Maintenance(receipt, false),
        Ok(Detected::Coexisting(receipt)) => Start::Maintenance(receipt, true),
        Ok(Detected::Legacy { startup }) if !maintenance => Start::Migration(startup),
        Ok(Detected::Fresh { kept_legacy_dir }) if !maintenance => {
            Start::Install { kept_legacy_dir }
        }
        Ok(_) => Start::Blocked(Diagnostic::new(ErrorKind::UnknownInstallation).ui()),
        Err(e) => Start::Blocked(diagnostic::ui(&e)),
    }
}

fn open_worker(mode: handoff::Mode, pid: NonZeroU32, paths: Option<&Paths>) -> Result<Start> {
    let exe = std::env::current_exe()?;
    let temp = std::env::temp_dir();
    ensure!(
        handoff::is_worker_path(&fs::canonicalize(&exe)?, &fs::canonicalize(&temp)?),
        "{}",
        tr(
            "La maintenance doit s’exécuter depuis une copie temporaire privée.",
            "Maintenance must run from a private temporary copy."
        )
    );
    schedule_self_delete(&exe, &temp);
    wait_for(pid).context(tr(
        "L’ancienne instance de l’installeur n’a pas pu être fermée.",
        "The previous installer instance could not be closed.",
    ))?;
    match mode {
        handoff::Mode::Maintenance => Ok(open_installer(paths, true)),
        handoff::Mode::Uninstall => {
            let paths = paths.context(Diagnostic::new(ErrorKind::UnknownInstallation))?;
            if !matches!(paths.legacy.active(), Ok(false)) {
                return Ok(Start::Blocked(Diagnostic::new(ErrorKind::Conflict).ui()));
            }
            // Settings may retry an interrupted uninstall after app.exe has already gone.
            // Require GPUI's registration rather than interpreting a legacy entry as ours.
            Ok(
                if recognized_settings(paths)? || legacy::current_receipt(paths)?.is_some() {
                    Start::Uninstall
                } else {
                    Start::Blocked(Diagnostic::new(ErrorKind::UnknownInstallation).ui())
                },
            )
        }
    }
}

fn wait_for(pid: NonZeroU32) -> Result<()> {
    use std::io;
    use windows_sys::Win32::{
        Foundation::{CloseHandle, ERROR_INVALID_PARAMETER, WAIT_OBJECT_0, WAIT_TIMEOUT},
        System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
    };
    // SAFETY: opened only for waiting and closed after the wait.
    let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid.get()) };
    if handle.is_null() {
        let error = io::Error::last_os_error();
        // The parent can already have exited before the worker reaches OpenProcess.
        if error.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) {
            return Ok(());
        }
        return Err(error.into());
    }
    let outcome = match unsafe { WaitForSingleObject(handle, 10000) } {
        WAIT_OBJECT_0 => Ok(()),
        WAIT_TIMEOUT => Err(io::Error::from(io::ErrorKind::TimedOut)),
        _ => Err(io::Error::last_os_error()),
    };
    unsafe { CloseHandle(handle) };
    outcome.map_err(Into::into)
}

/// Wait outside the worker directory, then remove its executable and the now-empty directory.
fn schedule_self_delete(exe: &Path, temp: &Path) {
    let _ = Command::new("powershell.exe")
        .creation_flags(NO_WINDOW)
        .current_dir(temp)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            r#"Wait-Process -Id $env:Z_PID -ErrorAction SilentlyContinue; Remove-Item -LiteralPath $env:Z_EXE -ErrorAction SilentlyContinue; try { [IO.Directory]::Delete($env:Z_DIR, $false) } catch {}"#,
        ])
        .env("Z_PID", std::process::id().to_string())
        .env("Z_EXE", exe)
        .env("Z_DIR", exe.parent().expect("validated worker directory"))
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
        let paths = isolated_paths(&d);
        let backup = IntegrationBackup::capture(&paths).unwrap();
        fs::create_dir(&paths.root).unwrap();
        fs::write(paths.root.join("app.exe"), b"fixture").unwrap();
        let mut receipt = Receipt::new("0.1.0-beta.2", 3, false);
        register(&paths, &receipt).unwrap();
        assert!(paths.menu.exists());
        let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(&paths.registry).unwrap();
        assert_eq!(key.get_value::<String, _>("DisplayVersion").unwrap(), "0.1.0-beta.2");
        assert_eq!(key.get_value::<String, _>("Publisher").unwrap(), "kyaemma");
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
    pub(super) fn isolated_paths(d: &tempfile::TempDir) -> Paths {
        let name = d.path().file_name().unwrap().to_string_lossy();
        Paths {
            root: d.path().join("app"),
            menu: d.path().join("menu/Zanryo.lnk"),
            startup: d.path().join("startup/Zanryo.lnk"),
            registry: format!(r"Software\ZanryoInstallerTests\{name}\current"),
            legacy: LegacyPaths {
                root: d.path().join("legacy"),
                registry: format!(r"Software\ZanryoInstallerTests\{name}\legacy"),
                vendor: format!(r"Software\ZanryoInstallerTests\{name}\vendor"),
                run_key: format!(r"Software\ZanryoInstallerTests\{name}\run"),
                desktop: d.path().join("desktop/Zanryo.lnk"),
            },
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
        assert_eq!(kept, [paths.startup.clone(), leftover.clone()]);
        assert!(paths.startup.exists() && !paths.menu.exists());
        assert!(!paths.root.exists());
        assert_eq!(fs::read(leftover.join("payload/app.exe")).unwrap(), b"MZ");
        assert!(RegKey::predef(HKEY_CURRENT_USER).open_subkey(&paths.registry).is_err());
        // Déjà désinstallé : relancer ne fait rien et ne signale pas d’erreur.
        uninstall_program(&paths, NO_APP, &mut |_| ()).unwrap();
        fs::remove_file(&paths.startup).unwrap();
    }
    #[test]
    fn uninstall_keeps_locked_and_read_only_foreign_files() {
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
        let locked = paths.root.join("private.json");
        let read_only = paths.root.join("notes.txt");
        fs::write(&locked, b"locked fixture").unwrap();
        fs::write(&read_only, b"read-only fixture").unwrap();
        let writable = fs::metadata(&read_only).unwrap().permissions();
        let mut permissions = writable.clone();
        permissions.set_readonly(true);
        fs::set_permissions(&read_only, permissions).unwrap();
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&locked)
            .unwrap();

        let result = uninstall_program(&paths, NO_APP, &mut |_| ());
        drop(lock);
        let kept_read_only = fs::metadata(&read_only).unwrap().permissions().readonly();
        fs::set_permissions(&read_only, writable).unwrap();

        let mut kept = result.unwrap();
        kept.sort();
        let mut expected = [read_only.clone(), locked.clone()];
        expected.sort();
        assert_eq!(kept, expected);
        assert!(!paths.root.join("app.exe").exists());
        assert!(!paths.root.join("uninstall.exe").exists());
        assert!(!paths.menu.exists());
        assert!(
            RegKey::predef(HKEY_CURRENT_USER)
                .open_subkey(&paths.registry)
                .is_err()
        );
        assert_eq!(fs::read(locked).unwrap(), b"locked fixture");
        assert_eq!(fs::read(read_only).unwrap(), b"read-only fixture");
        assert!(kept_read_only);
    }

    #[test]
    fn powershell_output_is_utf8_and_errors_are_bounded() {
        let accented = std::ffi::OsStr::new("été déjà");
        let vars = [("Z_TEXT", accented)];
        let output = ps_output("[Console]::Write($env:Z_TEXT); throw $env:Z_TEXT", &vars).unwrap();
        assert_eq!(std::str::from_utf8(&output.stdout).unwrap(), "été déjà");
        let error = ps_code("throw $env:Z_TEXT", &vars).unwrap_err();
        assert_eq!(diagnostic::ui(&error).kind, ErrorKind::Integration);
        assert!(format!("{error:#}").contains("HRESULT Some("));
        assert!(!format!("{error:#}").contains("été déjà"));
    }

    #[test]
    fn uninstall_modes_preserve_or_erase_only_the_expected_files() {
        use std::os::windows::fs::OpenOptionsExt;
        for choice in [UninstallData::Keep, UninstallData::Erase] {
            let d = tempfile::tempdir().unwrap();
            let paths = isolated_paths(&d);
            let data = data::tests::isolated(&d);
            fs::create_dir_all(&data.roaming).unwrap();
            let preferences = data.local.join("EBWebView/Default/Preferences");
            fs::create_dir_all(preferences.parent().unwrap()).unwrap();
            let managed = [
                data.roaming.join("zanryo-v1.json"),
                data.roaming.join("zanryo-v1.json.hub-scope"),
                preferences,
            ];
            for path in &managed {
                fs::write(path, b"synthetic data").unwrap();
            }
            let foreign = data.roaming.join("notes.txt");
            fs::write(&foreign, b"foreign").unwrap();
            install(
                &paths,
                &stage(&d, "stage-choice"),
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
            assert!(uninstall(&paths, &data, choice, &mut |_| ()).is_err());
            drop(lock);
            assert!(recognized_settings(&paths).unwrap());
            assert!(paths.menu.exists());
            for path in &managed {
                assert_eq!(fs::read(path).unwrap(), b"synthetic data");
            }

            let mut steps = Vec::new();
            uninstall(&paths, &data, choice, &mut |step| steps.push(step)).unwrap();
            assert!(!paths.root.exists());
            assert!(!recognized_settings(&paths).unwrap());
            assert_eq!(fs::read(&foreign).unwrap(), b"foreign");
            if choice == UninstallData::Keep {
                assert_eq!(steps, [0, 1, 2, 3]);
                install(
                    &paths,
                    &stage(&d, "stage-after-keep"),
                    d.path(),
                    &Receipt::new("0.1.0-beta.2", 1, false),
                    &AtomicBool::new(false),
                )
                .unwrap();
                assert!(recognized_settings(&paths).unwrap());
                for path in &managed {
                    assert_eq!(fs::read(path).unwrap(), b"synthetic data");
                }
                uninstall(&paths, &data, UninstallData::Keep, &mut |_| ()).unwrap();
            } else {
                assert_eq!(steps, [0, 1, 2, 3, 4, 5, 6]);
                assert!(managed.iter().all(|path| !path.exists()));
            }
        }
    }

    #[test]
    fn corrupt_receipt_does_not_block_known_gpui_uninstall() {
        let d = tempfile::tempdir().unwrap();
        let paths = isolated_paths(&d);
        install(
            &paths,
            &stage(&d, "stage-corrupt"),
            d.path(),
            &Receipt::new("0.1.0-beta.2", 1, false),
            &AtomicBool::new(false),
        )
        .unwrap();
        fs::write(paths.root.join("install.json"), b"corrupt").unwrap();
        assert!(recognized_settings(&paths).unwrap());
        uninstall_program(&paths, NO_APP, &mut |_| ()).unwrap();
        assert!(!paths.menu.exists() && !paths.root.exists());
        assert!(!recognized_settings(&paths).unwrap());
    }

    #[test]
    fn invalid_data_path_refuses_erase_but_allows_keep() {
        let d = tempfile::tempdir().unwrap();
        let paths = isolated_paths(&d);
        let data = data::tests::isolated(&d);
        fs::create_dir_all(data.local.parent().unwrap()).unwrap();
        fs::write(&data.local, b"foreign").unwrap();
        install(
            &paths,
            &stage(&d, "stage-invalid"),
            d.path(),
            &Receipt::new("0.1.0-beta.2", 1, false),
            &AtomicBool::new(false),
        )
        .unwrap();

        assert!(uninstall(&paths, &data, UninstallData::Erase, &mut |_| ()).is_err());
        assert!(paths.root.join("app.exe").exists());
        assert!(recognized_settings(&paths).unwrap());
        uninstall(&paths, &data, UninstallData::Keep, &mut |_| ()).unwrap();
        assert!(!paths.root.exists());
        assert_eq!(fs::read(&data.local).unwrap(), b"foreign");
    }

    #[test]
    fn incomplete_legacy_vendor_record_blocks_erasure_of_shared_data() {
        let d = tempfile::tempdir().unwrap();
        let paths = isolated_paths(&d);
        let data = data::tests::isolated(&d);
        fs::create_dir_all(&data.roaming).unwrap();
        let config = data.roaming.join("zanryo-v1.json");
        fs::write(&config, b"shared").unwrap();
        install(
            &paths,
            &stage(&d, "stage-vendor"),
            d.path(),
            &Receipt::new("0.1.0-beta.2", 1, false),
            &AtomicBool::new(false),
        )
        .unwrap();

        let custom = d.path().join("Custom NSIS");
        fs::create_dir(&custom).unwrap();
        fs::write(custom.join("app.exe"), b"legacy").unwrap();
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (vendor, _) = hkcu.create_subkey(&paths.legacy.vendor).unwrap();
        vendor
            .set_value("", &custom.to_string_lossy().as_ref())
            .unwrap();
        let custom_location = uninstall(&paths, &data, UninstallData::Erase, &mut |_| ());
        vendor.set_value("", &42u32).unwrap();
        let invalid_location = reset(&paths, &data, &mut |_| ());
        drop(vendor);
        hkcu.delete_subkey(&paths.legacy.vendor).unwrap();

        assert!(custom_location.is_err() && invalid_location.is_err());
        assert_eq!(fs::read(&config).unwrap(), b"shared");
        assert_eq!(fs::read(custom.join("app.exe")).unwrap(), b"legacy");
        assert!(recognized_settings(&paths).unwrap());
        uninstall(&paths, &data, UninstallData::Keep, &mut |_| ()).unwrap();
    }

    #[test]
    fn wait_accepts_a_parent_that_has_already_exited() {
        let mut parent = Command::new("cmd.exe")
            .args(["/d", "/c", "exit 0"])
            .spawn()
            .unwrap();
        let pid = NonZeroU32::new(parent.id()).unwrap();
        assert!(parent.wait().unwrap().success());
        drop(parent);
        wait_for(pid).unwrap();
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
