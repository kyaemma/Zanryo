//! Migration of the per-user Tauri/NSIS Windows build that preceded the GPUI channel.
use super::*;
use crate::lang::Recovery;
use sha2::{Digest, Sha256};
use std::io::{self, Read};

const LEGACY_VERSION: &str = "0.1.0";
const MINIMUM_MIGRATION: &str = "0.1.0-beta.2";
const PROGRAM: [&str; 2] = ["app.exe", "uninstall.exe"];
const RUN_VALUE: &str = "Zanryo";

pub(super) struct LegacyPaths {
    pub root: PathBuf,
    pub registry: String,
    pub vendor: String,
    pub desktop: PathBuf,
    pub run_key: String,
}
impl LegacyPaths {
    pub(super) fn user(local: &Path, roaming: &Path) -> Result<Self> {
        #[cfg(not(feature = "qualification"))]
        let (product, desktop, run_key) = (
            "Zanryo",
            desktop_folder()?,
            r"Software\Microsoft\Windows\CurrentVersion\Run",
        );
        #[cfg(feature = "qualification")]
        let (product, desktop, run_key) = (
            concat!("Zanryo.qualification", env!("ZANRYO_QUALIFY_SUFFIX")),
            roaming.join("Desktop"),
            concat!(
                r"Software\ZanryoQualification",
                env!("ZANRYO_QUALIFY_SUFFIX"),
                r"\Run"
            ),
        );
        #[cfg(not(feature = "qualification"))]
        let _ = roaming;
        Ok(Self {
            root: local.join("Zanryo"),
            registry: format!(r"{UNINSTALL_PARENT}\{product}"),
            vendor: format!(r"Software\kyaemma\{product}"),
            desktop: desktop.join("Zanryo.lnk"),
            run_key: run_key.into(),
        })
    }

    pub(super) fn active(&self) -> Result<bool> {
        if open_registry(&self.registry)?.is_some() {
            return Ok(true);
        }
        // A junction is itself an unknown installation marker. Never inspect its contents.
        package::safe_path(&self.root)?;
        for name in PROGRAM {
            if path_exists(&self.root.join(name))? {
                return Ok(true);
            }
        }
        let vendor_location =
            open_registry(&self.vendor)?.and_then(|key| key.get_value::<String, _>("").ok());
        Ok(vendor_location
            .is_some_and(|value| same_path_value(&value, &self.root.to_string_lossy()))
            || read_run(self)?.is_some_and(|value| run_points_to(&value, &self.root)))
    }
}

#[cfg(not(feature = "qualification"))]
fn desktop_folder() -> Result<PathBuf> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, ptr};
    use windows_sys::Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{FOLDERID_Desktop, KF_FLAG_DONT_VERIFY, SHGetKnownFolderPath},
    };
    let mut buffer = ptr::null_mut();
    // SAFETY: the shell allocates a terminated string, freed with CoTaskMemFree.
    let result = unsafe {
        SHGetKnownFolderPath(
            &FOLDERID_Desktop,
            KF_FLAG_DONT_VERIFY as u32,
            ptr::null_mut(),
            &mut buffer,
        )
    };
    ensure!(
        result >= 0 && !buffer.is_null(),
        "Desktop folder HRESULT {result:#x}"
    );
    let desktop = unsafe {
        let mut len = 0;
        while *buffer.add(len) != 0 {
            len += 1;
        }
        let path = OsString::from_wide(std::slice::from_raw_parts(buffer, len));
        CoTaskMemFree(buffer.cast());
        PathBuf::from(path)
    };
    ensure!(desktop.is_absolute(), "Desktop folder is not absolute");
    Ok(desktop)
}

#[derive(Debug)]
pub enum Detected {
    Fresh { kept_legacy_dir: bool },
    Current(Receipt),
    Coexisting(Receipt),
    Legacy { startup: bool },
}

pub fn detect(paths: &Paths) -> Result<Detected> {
    diagnostic::wrap(detect_inner(paths), ErrorKind::UnknownInstallation)
}

fn detect_inner(paths: &Paths) -> Result<Detected> {
    let legacy_active = paths.legacy.active();
    if let Some(receipt) = current_receipt(paths)? {
        return Ok(if legacy_active.unwrap_or(true) {
            Detected::Coexisting(receipt)
        } else {
            Detected::Current(receipt)
        });
    }
    ensure!(open_registry(&paths.registry)?.is_none() && !path_exists(&paths.root)?);
    if legacy_active? {
        let old = inspect(paths)?;
        return Ok(Detected::Legacy {
            startup: old.startup || old.run.is_some(),
        });
    }
    for link in [&paths.menu, &paths.startup] {
        ensure!(
            !shortcut_exists(link)?,
            Diagnostic::new(ErrorKind::ForeignShortcut)
        );
    }
    // Data and arbitrary files left after a previous migration do not constitute an installation.
    Ok(Detected::Fresh {
        kept_legacy_dir: path_exists(&paths.legacy.root)?,
    })
}

// Recognise the GPUI installation even with foreign files beside its receipt. Replacement
// still uses the stricter owned_root check. Uninstall can preserve those files as before.
pub(super) fn current_receipt(paths: &Paths) -> Result<Option<Receipt>> {
    package::safe_path(&paths.root)?;
    let receipt_path = paths.root.join("install.json");
    if !path_exists(&receipt_path)? {
        return Ok(None);
    }
    let app = paths.root.join("app.exe");
    if !path_exists(&app)? {
        return Ok(None);
    }
    ensure!(package::plain_file(&receipt_path)? && package::plain_file(&app)?);
    let receipt: Receipt = serde_json::from_slice(&fs::read(receipt_path)?)?;
    Ok(Some(receipt))
}

pub fn ensure_migration_version(version: &semver::Version) -> Result<()> {
    // The unsuffixed 0.1.0 was the development NSIS build, before beta packaging.
    // The normal GPUI receipt and anti-downgrade path are never used as an exception.
    ensure!(
        *version >= semver::Version::parse(MINIMUM_MIGRATION).expect("fixed version"),
        Diagnostic::new(ErrorKind::Release)
    );
    Ok(())
}

pub(super) fn guard_current_mutation(paths: &Paths) -> Result<()> {
    ensure!(
        matches!(paths.legacy.active(), Ok(false)),
        Diagnostic::new(ErrorKind::Conflict)
    );
    Ok(())
}

struct Legacy {
    startup: bool,
    desktop: bool,
    foreign_desktop: bool,
    run: Option<RegValue>,
    registry: Vec<(String, RegValue)>,
    vendor_location: RegValue,
    program_hashes: Vec<sha2::digest::Output<Sha256>>,
}

fn read_run(paths: &LegacyPaths) -> io::Result<Option<RegValue>> {
    let Some(key) = open_registry(&paths.run_key)? else {
        return Ok(None);
    };
    match key.get_raw_value(RUN_VALUE) {
        Ok(value) => Ok(Some(value)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn quoted(path: &Path) -> String {
    format!("\"{}\"", path.display())
}

fn same_path_value(value: &str, path: &str) -> bool {
    value.eq_ignore_ascii_case(path)
}

fn run_points_to(value: &RegValue, root: &Path) -> bool {
    use winreg::types::FromRegValue;
    let app = root.join("app.exe");
    value.vtype == REG_SZ
        && String::from_reg_value(value).is_ok_and(|value| {
            same_path_value(&value, &quoted(&app))
                || (!app.to_string_lossy().contains(' ')
                    && same_path_value(&value, &app.to_string_lossy()))
        })
}

pub(super) fn remove_migrated_run(paths: &Paths) -> Result<bool> {
    let Some(run) = read_run(&paths.legacy)? else {
        return Ok(true);
    };
    if !run_points_to(&run, &paths.root) {
        return Ok(false);
    }
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(&paths.legacy.run_key, KEY_SET_VALUE)?
        .delete_value(RUN_VALUE)?;
    Ok(true)
}

fn inspect(paths: &Paths) -> Result<Legacy> {
    let old = &paths.legacy;
    package::safe_path(&old.root)?;
    let key = open_registry(&old.registry)?.context("Missing NSIS uninstall key")?;
    for (name, expected) in [
        ("DisplayName", "Zanryo"),
        ("Publisher", "kyaemma"),
        ("DisplayVersion", LEGACY_VERSION),
        ("MainBinaryName", "app.exe"),
    ] {
        ensure!(
            key.get_raw_value(name)?.vtype == REG_SZ
                && key.get_value::<String, _>(name)? == expected
        );
    }
    for (name, expected) in [
        ("InstallLocation", quoted(&old.root)),
        ("UninstallString", quoted(&old.root.join("uninstall.exe"))),
        ("DisplayIcon", quoted(&old.root.join("app.exe"))),
    ] {
        ensure!(
            key.get_raw_value(name)?.vtype == REG_SZ
                && same_path_value(&key.get_value::<String, _>(name)?, &expected)
        );
    }
    ensure!(key.get_value::<u32, _>("NoModify")? == 1 && key.get_value::<u32, _>("NoRepair")? == 1);
    let registry = key.enum_values().collect::<io::Result<Vec<_>>>()?;
    let standard = [
        "DisplayName",
        "DisplayVersion",
        "Publisher",
        "MainBinaryName",
        "InstallLocation",
        "UninstallString",
        "DisplayIcon",
        "NoModify",
        "NoRepair",
        "EstimatedSize",
        "URLInfoAbout",
        "URLUpdateInfo",
        "HelpLink",
    ];
    ensure!(
        key.enum_keys().next().is_none()
            && registry.iter().all(|(name, _)| {
                standard
                    .iter()
                    .any(|known| name.eq_ignore_ascii_case(known))
            }),
        "Unexpected data in NSIS uninstall key"
    );
    let vendor_key = open_registry(&old.vendor)?.context("Missing NSIS vendor key")?;
    ensure!(
        vendor_key.get_raw_value("")?.vtype == REG_SZ
            && same_path_value(
                &vendor_key.get_value::<String, _>("")?,
                &old.root.to_string_lossy()
            ),
        "Invalid NSIS vendor location"
    );
    let vendor_location = vendor_key.get_raw_value("")?;
    use std::os::windows::fs::OpenOptionsExt;
    let app = old.root.join("app.exe");
    let uninstall = old.root.join("uninstall.exe");
    let mut program = Vec::new();
    for path in [&app, &uninstall] {
        ensure!(package::plain_file(path)?, "Invalid NSIS program file");
        // Deny writes/deletes while verifying the installed image and hashing the same file.
        program.push(fs::OpenOptions::new().read(true).share_mode(1).open(path)?);
    }
    let code = ps_code(
        r#"$app=[Diagnostics.FileVersionInfo]::GetVersionInfo($env:Z_EXE);
        $uninstall=[Diagnostics.FileVersionInfo]::GetVersionInfo($env:Z_UNINSTALL);
        foreach ($v in @($app, $uninstall)) {
            if ($v.ProductName -cne 'Zanryo' -or $v.FileDescription -cne 'Zanryo' -or
                $v.ProductVersion -cne '0.1.0' -or $v.FileVersion -cne '0.1.0') { exit 3 }
        };
        if ($app.CompanyName -cne 'kyaemma') { exit 3 }"#,
        &[
            ("Z_EXE", app.as_os_str()),
            ("Z_UNINSTALL", uninstall.as_os_str()),
        ],
    )?;
    ensure!(
        code == 0 && nsis_uninstaller(&uninstall)?,
        "Invalid legacy executable metadata"
    );
    ensure!(
        shortcut_exists(&paths.menu)?,
        "Missing NSIS Start menu shortcut"
    );
    ensure!(
        shortcut_points_to(&paths.menu, &old.root)?,
        Diagnostic::new(ErrorKind::ForeignShortcut)
    );
    let startup = shortcut_exists(&paths.startup)?;
    ensure!(
        !startup || shortcut_points_to(&paths.startup, &old.root)?,
        Diagnostic::new(ErrorKind::ForeignShortcut)
    );
    let desktop_exists = shortcut_exists(&old.desktop)?;
    let desktop = desktop_exists && shortcut_points_to(&old.desktop, &old.root)?;
    let run = read_run(old)?;
    ensure!(
        run.as_ref()
            .is_none_or(|value| run_points_to(value, &old.root)),
        "Unrecognised Zanryo Startup command"
    );
    let program_hashes = program.iter_mut().map(hash_file).collect::<Result<_>>()?;
    Ok(Legacy {
        startup,
        desktop,
        foreign_desktop: desktop_exists && !desktop,
        run,
        registry,
        vendor_location,
        program_hashes,
    })
}

fn nsis_uninstaller(path: &Path) -> Result<bool> {
    // NSIS exehead searches 512-byte blocks for firstheader. Bound the probe; the
    // historical installer uses the standard small stub and its embedded icon.
    let mut file = File::open(path)?;
    let len = file.metadata()?.len();
    let mut block = [0; 512];
    for offset in (0..len.min(2 * 1024 * 1024)).step_by(512) {
        block.fill(0);
        let size = (len - offset).min(512) as usize;
        file.read_exact(&mut block[..size])?;
        if offset == 0 && &block[..2] != b"MZ" {
            return Ok(false);
        }
        let flags = u32::from_le_bytes(block[..4].try_into()?);
        if &block[4..20] == b"\xef\xbe\xad\xdeNullsoftInst" && flags & 1 == 1 && flags & !15 == 0 {
            let data_len = u32::from_le_bytes(block[24..28].try_into()?) as u64;
            return Ok(data_len >= 28 && data_len <= len - offset);
        }
    }
    Ok(false)
}

fn file_hash(path: &Path) -> Result<sha2::digest::Output<Sha256>> {
    package::safe_path(path)?;
    ensure!(package::plain_file(path)?);
    hash_file(&mut File::open(path)?)
}

fn hash_file(file: &mut File) -> Result<sha2::digest::Output<Sha256>> {
    let mut sha = Sha256::new();
    io::copy(file, &mut sha)?;
    Ok(sha.finalize())
}

fn verify_program(
    root: &Path,
    names: &[&str],
    hashes: &[sha2::digest::Output<Sha256>],
) -> Result<()> {
    for (name, hash) in names.iter().zip(hashes) {
        ensure!(
            file_hash(&root.join(name))? == *hash,
            "Program changed during migration"
        );
    }
    Ok(())
}

pub(super) fn report_unclaimed_integration(paths: &Paths, kept: &mut Vec<PathBuf>) -> Result<()> {
    if shortcut_points_to(&paths.legacy.desktop, &paths.root).unwrap_or(false) {
        kept.push(paths.legacy.desktop.clone());
    }
    if read_run(&paths.legacy)?.is_some_and(|value| run_points_to(&value, &paths.root)) {
        kept.push(PathBuf::from(format!(
            r"HKCU\{}\Zanryo",
            paths.legacy.run_key
        )));
    }
    Ok(())
}

struct LinkChange<'a> {
    path: &'a Path,
    before: Option<Vec<u8>>,
    written: Option<Vec<u8>>,
}

impl<'a> LinkChange<'a> {
    fn capture(path: &'a Path) -> Result<Self> {
        let before = Self::read(path)?;
        Ok(Self {
            path,
            before,
            written: None,
        })
    }

    fn read(path: &Path) -> Result<Option<Vec<u8>>> {
        Ok(shortcut_exists(path)?.then(|| fs::read(path)).transpose()?)
    }

    fn apply(&mut self, root: &Path, previous: &Path) -> Result<()> {
        let parent = self.path.parent().context("Shortcut parent")?;
        fs::create_dir_all(parent)?;
        let temp = tempfile::Builder::new()
            .prefix(".zanryo-link-")
            .tempdir_in(parent)?;
        let staged = temp.path().join("Zanryo.lnk");
        if let Some(bytes) = &self.before {
            fs::write(&staged, bytes)?;
        }
        write_shortcut(&staged, root, previous, true)?;
        ensure!(
            shortcut_points_to(&staged, root)?,
            "Shortcut readback failed"
        );
        let written = fs::read(&staged)?;
        ensure!(
            Self::read(self.path)? == self.before,
            Diagnostic::new(ErrorKind::ForeignShortcut)
        );
        // Replace the directory entry atomically, including if the old file had another hard link.
        fs::rename(staged, self.path)?;
        self.written = Some(written);
        Ok(())
    }

    fn restore(self) -> Result<()> {
        let current = Self::read(self.path)?;
        if current == self.before {
            return Ok(());
        }
        let written = self
            .written
            .context("Shortcut changed before migration could update it")?;
        ensure!(
            current.as_ref() == Some(&written),
            "Shortcut changed during rollback"
        );
        if let Some(bytes) = self.before {
            let parent = self.path.parent().context("Shortcut parent")?;
            let mut temp = tempfile::NamedTempFile::new_in(parent)?;
            use std::io::Write;
            temp.write_all(&bytes)?;
            temp.persist(self.path).map_err(|error| error.error)?;
        } else {
            fs::remove_file(self.path)?;
        }
        Ok(())
    }
}

fn legacy_registry_matches(path: &str, expected: &[(String, RegValue)]) -> Result<bool> {
    let Some(key) = open_registry(path)? else {
        return Ok(false);
    };
    let values = key.enum_values().collect::<io::Result<Vec<_>>>()?;
    Ok(key.enum_keys().next().is_none()
        && values.len() == expected.len()
        && values.iter().all(|value| expected.contains(value)))
}

fn restore_removed_legacy_key(path: &str, values: &[(String, RegValue)]) -> Result<()> {
    let (key, disposition) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(path)?;
    ensure!(
        disposition == REG_CREATED_NEW_KEY,
        "Legacy registry key reappeared during rollback"
    );
    for (name, value) in values {
        key.set_raw_value(name, value)?;
    }
    Ok(())
}

fn read_raw(key: &RegKey, name: &str) -> io::Result<Option<RegValue>> {
    match key.get_raw_value(name) {
        Ok(value) => Ok(Some(value)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn restore_value(
    key: &RegKey,
    name: &str,
    written: Option<&RegValue>,
    before: &RegValue,
) -> Result<()> {
    let current = read_raw(key, name)?;
    if current.as_ref() == Some(before) {
        return Ok(());
    }
    ensure!(
        current.as_ref() == written,
        "Registry value changed during rollback"
    );
    key.set_raw_value(name, before)?;
    Ok(())
}

fn rollback_settings(paths: &Paths, written: &[(&str, RegValue)]) -> Result<()> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Some(key) = open_registry(&paths.registry)? else {
        return Ok(());
    };
    let current = key.enum_values().collect::<io::Result<Vec<_>>>()?;
    ensure!(
        key.enum_keys().next().is_none()
            && current.iter().all(|(name, value)| {
                written
                    .iter()
                    .any(|(own_name, own_value)| name == own_name && value == own_value)
            }),
        "Windows Settings registration changed during rollback"
    );
    drop(key);
    hkcu.delete_subkey(&paths.registry)?;
    Ok(())
}

fn preflight_program(root: &Path) -> Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    for name in PROGRAM {
        let path = root.join(name);
        package::safe_path(&path)?;
        ensure!(package::plain_file(&path)?);
        // Share mode zero checks for open handles and a loaded executable without terminating it.
        fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(path)?;
    }
    Ok(())
}

pub fn migrate(
    paths: &Paths,
    stage: &Path,
    workspace: &Path,
    incoming: &Receipt,
    cancel: &AtomicBool,
    mutex: &str,
) -> Result<Vec<PathBuf>> {
    migrate_with(paths, stage, workspace, incoming, cancel, mutex, || Ok(()))
}

pub(super) fn migrate_with(
    paths: &Paths,
    stage: &Path,
    workspace: &Path,
    incoming: &Receipt,
    cancel: &AtomicBool,
    mutex: &str,
    after_integration: impl FnOnce() -> Result<()>,
) -> Result<Vec<PathBuf>> {
    let prepared = (|| {
        let lock = paths.lock()?;
        package::check_cancel(cancel)?;
        ensure_migration_version(&semver::Version::parse(&incoming.desktop)?)?;
        data::ensure_closed(mutex)?;
        package::safe_path(&paths.root)?;
        ensure!(
            !path_exists(&paths.root)? && open_registry(&paths.registry)?.is_none(),
            Diagnostic::new(ErrorKind::Conflict)
        );
        let legacy = diagnostic::wrap(inspect(paths), ErrorKind::UnknownInstallation)?;
        preflight_program(&paths.legacy.root)?;
        let mut receipt = incoming.clone();
        receipt.startup = legacy.startup;
        receipt.migrated_desktop = legacy.desktop;
        receipt.migrated_run = legacy.run.is_some();
        let mut links = vec![LinkChange::capture(&paths.menu)?];
        if legacy.startup {
            links.push(LinkChange::capture(&paths.startup)?);
        }
        if legacy.desktop {
            links.push(LinkChange::capture(&paths.legacy.desktop)?);
        }
        prepare_stage(stage, &receipt)?;
        let staged_hashes = package::INSTALLED
            .iter()
            .map(|name| file_hash(&stage.join(name)))
            .collect::<Result<Vec<_>>>()?;
        let backup = workspace.join("legacy-previous");
        fs::create_dir(&backup)?;
        package::check_cancel(cancel)?;
        fs::rename(stage, &paths.root)?;
        Ok((lock, legacy, receipt, links, backup, staged_hashes))
    })();
    let (_lock, legacy, receipt, mut links, backup, staged_hashes) = prepared
        .map_err(|e| diagnostic::recovery(e, ErrorKind::Integration, Recovery::Unchanged))?;
    let mut moved = Vec::new();
    let mut old_registry_changed = false;
    let mut vendor_changed = false;
    let mut run_written = None;
    let mut settings_created = false;
    let mut settings_written = Vec::new();
    let result = (|| {
        package::check_cancel(cancel)?;
        for link in &mut links {
            link.apply(&paths.root, &paths.legacy.root)?;
        }
        if legacy.run.is_some() {
            let key = RegKey::predef(HKEY_CURRENT_USER)
                .open_subkey_with_flags(&paths.legacy.run_key, KEY_QUERY_VALUE | KEY_SET_VALUE)?;
            ensure!(
                Some(key.get_raw_value(RUN_VALUE)?) == legacy.run,
                "Startup changed during migration"
            );
            let value = quoted(&paths.root.join("app.exe")).to_reg_value();
            key.set_raw_value(RUN_VALUE, &value)?;
            run_written = Some(value);
            ensure!(read_raw(&key, RUN_VALUE)? == run_written);
        }
        let (key, disposition) =
            RegKey::predef(HKEY_CURRENT_USER).create_subkey(&paths.registry)?;
        ensure!(
            disposition == REG_CREATED_NEW_KEY,
            Diagnostic::new(ErrorKind::Conflict)
        );
        settings_created = true;
        for (name, value) in settings_values(paths, &receipt) {
            key.set_raw_value(name, &value)?;
            settings_written.push((name, value));
        }
        ensure!(
            settings_written
                .iter()
                .all(|(name, value)| key.get_raw_value(name).is_ok_and(|raw| raw == *value)),
            "Windows Settings registration readback failed"
        );
        for link in &links {
            ensure!(
                shortcut_points_to(link.path, &paths.root)?,
                "Shortcut readback failed"
            );
        }
        after_integration()?;
        package::check_cancel(cancel)?;
        data::ensure_closed(mutex)?;
        preflight_program(&paths.legacy.root)?;
        verify_program(&paths.root, package::INSTALLED, &staged_hashes)?;

        // The new package and its Windows integration are now verified. Move only the two
        // proven program files into our workspace, where ordinary failures can restore them.
        for (name, hash) in PROGRAM.into_iter().zip(&legacy.program_hashes) {
            package::check_cancel(cancel)?;
            let previous = paths.legacy.root.join(name);
            ensure!(
                file_hash(&previous)? == *hash,
                "Legacy program changed during migration"
            );
            fs::rename(previous, backup.join(name))?;
            moved.push(name);
        }
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        ensure!(
            legacy_registry_matches(&paths.legacy.registry, &legacy.registry)?,
            "NSIS registration changed"
        );
        hkcu.delete_subkey(&paths.legacy.registry)?;
        old_registry_changed = true;

        let vendor = hkcu.open_subkey_with_flags(&paths.legacy.vendor, KEY_READ | KEY_SET_VALUE)?;
        ensure!(
            vendor.get_raw_value("")? == legacy.vendor_location,
            "NSIS vendor location changed"
        );
        vendor.delete_value("")?;
        vendor_changed = true;
        let has_extra =
            vendor.enum_values().next().is_some() || vendor.enum_keys().next().is_some();
        drop(vendor);
        if !has_extra {
            hkcu.delete_subkey(&paths.legacy.vendor)?;
        }
        package::check_cancel(cancel)?;
        Ok(has_extra)
    })();
    let vendor_kept = match result {
        Ok(kept) => kept,
        Err(error) => {
            let mut restored = true;
            for name in moved.into_iter().rev() {
                let target = paths.legacy.root.join(name);
                restored &= (|| -> Result<()> {
                    package::safe_path(&target)?;
                    ensure!(!path_exists(&target)?);
                    fs::rename(backup.join(name), target)?;
                    Ok(())
                })()
                .is_ok();
            }
            if old_registry_changed {
                restored &=
                    restore_removed_legacy_key(&paths.legacy.registry, &legacy.registry).is_ok();
            }
            if vendor_changed {
                restored &= (|| -> Result<()> {
                    let (key, _) =
                        RegKey::predef(HKEY_CURRENT_USER).create_subkey(&paths.legacy.vendor)?;
                    restore_value(&key, "", None, &legacy.vendor_location)
                })()
                .is_ok();
            }
            if let (Some(written), Some(before)) = (run_written.as_ref(), legacy.run.as_ref()) {
                restored &= (|| -> Result<()> {
                    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(
                        &paths.legacy.run_key,
                        KEY_QUERY_VALUE | KEY_SET_VALUE,
                    )?;
                    restore_value(&key, RUN_VALUE, Some(written), before)
                })()
                .is_ok();
            }
            if settings_created {
                restored &= rollback_settings(paths, &settings_written).is_ok();
            }
            for link in links {
                restored &= link.restore().is_ok();
            }
            restored &= (|| -> Result<()> {
                verify_program(&paths.root, package::INSTALLED, &staged_hashes)?;
                package::remove_owned_files(&paths.root)
            })()
            .is_ok();
            restored &=
                verify_program(&paths.legacy.root, &PROGRAM, &legacy.program_hashes).is_ok();
            restored &=
                legacy_registry_matches(&paths.legacy.registry, &legacy.registry).unwrap_or(false);
            restored &= open_registry(&paths.legacy.vendor).is_ok_and(|key| {
                key.is_some_and(|key| {
                    key.get_raw_value("")
                        .is_ok_and(|value| value == legacy.vendor_location)
                })
            });
            restored &= read_run(&paths.legacy).is_ok_and(|run| run == legacy.run);
            restored &= open_registry(&paths.registry).is_ok_and(|key| key.is_none());
            if restored {
                let _ = fs::remove_dir(&backup);
            }
            let recovery = if restored {
                Recovery::Restored
            } else {
                Recovery::Incomplete
            };
            return Err(diagnostic::recovery(
                error,
                ErrorKind::Integration,
                recovery,
            ));
        }
    };

    let mut kept = Vec::new();
    // Non-empty legacy directories and foreign files are never removed recursively.
    if package::safe_path(&paths.legacy.root).is_err()
        || fs::remove_dir(&paths.legacy.root).is_err()
    {
        kept.push(paths.legacy.root.clone());
    }
    if vendor_kept {
        kept.push(PathBuf::from(format!(r"HKCU\{}", paths.legacy.vendor)));
    }
    if legacy.foreign_desktop {
        kept.push(paths.legacy.desktop.clone());
    }
    for (name, hash) in PROGRAM.into_iter().zip(&legacy.program_hashes) {
        let path = backup.join(name);
        if !file_hash(&path).is_ok_and(|actual| actual == *hash) || fs::remove_file(&path).is_err()
        {
            kept.push(path);
        }
    }
    let _ = fs::remove_dir(backup);
    Ok(kept)
}
