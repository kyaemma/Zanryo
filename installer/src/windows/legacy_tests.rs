use super::{legacy::migrate_with, *};
use crate::{
    diagnostic::Diagnostic,
    lang::{ErrorKind, Recovery},
    release,
};
use sha2::{Digest, Sha256};
use std::os::windows::fs::OpenOptionsExt;
use windows_sys::Win32::{
    Foundation::CloseHandle,
    Security::Credentials::{CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW},
    System::Threading::CreateMutexW,
};

const EXTERNAL_NSIS_FIXTURE: &str = "ZANRYO_NSIS_TEST_BINARIES";

struct Fixture {
    dir: tempfile::TempDir,
    paths: Paths,
    registry: String,
    mutex: String,
}

impl Fixture {
    fn new() -> Self {
        let binaries = PathBuf::from(std::env::var_os(EXTERNAL_NSIS_FIXTURE).expect(
            "point ZANRYO_NSIS_TEST_BINARIES to the synthetic historical app.exe and NSIS uninstaller",
        ));
        let dir = tempfile::Builder::new()
            .prefix("zanryo migration été-")
            .tempdir_in(binaries.parent().unwrap())
            .unwrap();
        let short_id = dir.path().file_name().unwrap().to_string_lossy();
        let registry = format!(r"Software\ZanryoInstallerTests\{short_id}");
        let mutex = format!("zanryo-installer-{short_id}-sim");
        let paths = Paths {
            root: dir.path().join(r"Local\Programs\Zanryo"),
            menu: dir.path().join("Roaming/Start Menu/Programs/Zanryo.lnk"),
            startup: dir
                .path()
                .join("Roaming/Start Menu/Programs/Startup/Zanryo.lnk"),
            registry: format!(r"{registry}\current"),
            legacy: LegacyPaths {
                root: dir.path().join(r"Local\Zanryo"),
                registry: format!(r"{registry}\nsis"),
                vendor: format!(r"{registry}\vendor"),
                desktop: dir.path().join("Roaming/Desktop/Zanryo.lnk"),
                run_key: format!(r"{registry}\Run"),
            },
        };
        let fixture = Self {
            dir,
            paths,
            registry,
            mutex,
        };
        let old = &fixture.paths.legacy;
        fs::create_dir_all(&old.root).unwrap();
        for name in ["app.exe", "uninstall.exe"] {
            fs::copy(binaries.join(name), old.root.join(name)).unwrap();
        }
        let (key, _) = hkcu().create_subkey(&old.registry).unwrap();
        for (name, value) in [
            ("DisplayName", "Zanryo".into()),
            ("Publisher", "kyaemma".into()),
            ("DisplayVersion", "0.1.0".into()),
            ("MainBinaryName", "app.exe".into()),
            ("DisplayIcon", quoted(&old.root.join("app.exe"))),
            ("InstallLocation", quoted(&old.root)),
            ("UninstallString", quoted(&old.root.join("uninstall.exe"))),
        ] {
            key.set_value(name, &value).unwrap();
        }
        for (name, value) in [
            ("NoModify", 1u32),
            ("NoRepair", 1u32),
            ("EstimatedSize", 232u32),
        ] {
            key.set_value(name, &value).unwrap();
        }
        hkcu()
            .create_subkey(&old.vendor)
            .unwrap()
            .0
            .set_value("", &old.root.display().to_string())
            .unwrap();
        make_link(&fixture.paths.menu, &old.root);
        make_link(&old.desktop, &old.root);
        fixture
    }

    fn set_run(&self) {
        hkcu()
            .create_subkey(&self.paths.legacy.run_key)
            .unwrap()
            .0
            .set_value("Zanryo", &quoted(&self.paths.legacy.root.join("app.exe")))
            .unwrap();
    }

    fn payload(&self) -> (tempfile::TempDir, PathBuf, Receipt) {
        let release = release::fetch(None).unwrap();
        assert_eq!(release.desktop.version, "0.1.0-beta.2");
        let workspace = tempfile::tempdir_in(self.dir.path()).unwrap();
        let archive = workspace.path().join("package.zip");
        let payload = workspace.path().join("payload");
        fs::create_dir(&payload).unwrap();
        let cancel = AtomicBool::new(false);
        package::download(&release.desktop, &archive, &cancel, &mut |_, _| {}).unwrap();
        package::verify_extract(&release.desktop, &archive, &payload, &cancel).unwrap();
        let receipt = Receipt::new(&release.desktop.version, release.serial, false);
        (workspace, payload, receipt)
    }

    fn assert_legacy_intact(&self) {
        let old = &self.paths.legacy;
        assert!(old.root.join("app.exe").is_file());
        assert!(old.root.join("uninstall.exe").is_file());
        assert_eq!(link_target(&self.paths.menu), old.root.join("app.exe"));
        assert_eq!(link_target(&old.desktop), old.root.join("app.exe"));
        assert_eq!(
            hkcu()
                .open_subkey(&old.registry)
                .unwrap()
                .get_value::<String, _>("DisplayVersion")
                .unwrap(),
            "0.1.0"
        );
        assert!(hkcu().open_subkey(&old.vendor).is_ok());
        assert!(hkcu().open_subkey(&self.paths.registry).is_err());
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = hkcu().delete_subkey_all(&self.registry);
    }
}

fn hkcu() -> RegKey {
    RegKey::predef(HKEY_CURRENT_USER)
}

fn quoted(path: &Path) -> String {
    format!("\"{}\"", path.display())
}

fn link_command(script: &str, path: &Path, target: &Path) -> std::process::Output {
    Command::new("powershell.exe")
        .creation_flags(NO_WINDOW)
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("ZANRYO_TEST_LNK", path)
        .env("ZANRYO_TEST_TARGET", target)
        .output()
        .unwrap()
}

fn make_link(path: &Path, root: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let output = link_command(
        r#"$ErrorActionPreference='Stop'; $s=New-Object -ComObject WScript.Shell; $l=$s.CreateShortcut($env:ZANRYO_TEST_LNK); $l.TargetPath=$env:ZANRYO_TEST_TARGET; $l.WorkingDirectory=[IO.Path]::GetDirectoryName($env:ZANRYO_TEST_TARGET); $l.Save()"#,
        path,
        &root.join("app.exe"),
    );
    assert!(output.status.success());
}

fn link_target(path: &Path) -> PathBuf {
    let output = link_command(
        r#"$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); $s=New-Object -ComObject WScript.Shell; $s.CreateShortcut($env:ZANRYO_TEST_LNK).TargetPath"#,
        path,
        Path::new(""),
    );
    assert!(output.status.success());
    PathBuf::from(String::from_utf8(output.stdout).unwrap().trim())
}

struct Credential(Vec<u16>);

impl Credential {
    fn new(slot: &str) -> Self {
        let target = format!("{slot}.{}", data::IDENTIFIER);
        data::tests::write_credential(&target);
        Self(target.encode_utf16().chain(Some(0)).collect())
    }

    fn assert_unchanged(&self) {
        let mut credential: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: this reads the one synthetic target created by this fixture.
        unsafe {
            assert_ne!(
                CredReadW(self.0.as_ptr(), CRED_TYPE_GENERIC, 0, &mut credential),
                0
            );
            let unchanged = std::slice::from_raw_parts(
                (*credential).CredentialBlob,
                (*credential).CredentialBlobSize as usize,
            ) == b"secret";
            CredFree(credential.cast());
            assert!(unchanged, "synthetic credential changed");
        }
    }
}

impl Drop for Credential {
    fn drop(&mut self) {
        // SAFETY: this deletes only the unique synthetic target owned by this test.
        unsafe { CredDeleteW(self.0.as_ptr(), CRED_TYPE_GENERIC, 0) };
    }
}

fn digest(path: &Path) -> String {
    format!("{:x}", Sha256::digest(fs::read(path).unwrap()))
}

fn user_data(fixture: &Fixture) -> (Credential, Vec<(PathBuf, String)>) {
    let root = fixture.dir.path();
    let slot = format!("{:x}", Sha256::digest(root.to_string_lossy().as_bytes()))[..32].to_owned();
    let credential = Credential::new(&slot);
    let json = root
        .join("Roaming")
        .join(data::IDENTIFIER)
        .join("zanryo-v1.json");
    let prefs = root
        .join("Local")
        .join(data::IDENTIFIER)
        .join("EBWebView/Default/Preferences");
    let session = root.join("SimulatedUser/.codex/auth.json");
    let sidecar = json.with_file_name("zanryo-v1.json.hub-scope");
    let foreign = fixture.paths.legacy.root.join("notes-étrangères.txt");
    for path in [&json, &prefs, &session] {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
    }
    fs::write(&json, serde_json::to_vec(&serde_json::json!({
        "version": 1,
        "identity_salt": "0123456789abcdef0123456789abcdef",
        "credential_ref": slot,
        "config": {
            "version": 1, "interval_minutes": 15, "timeout_seconds": 20, "sources": [],
            "hub": {"url": "https://hub.invalid", "enabled": false, "sync_enabled": false, "allow_insecure_local": false}
        },
        "records": [], "pending": [],
        "history": [{
            "id": "observation-fixture", "source_id": "source-fixture", "label": "Synthetic",
            "provider": "codex", "observed_at": "2026-12-08T10:00:00Z",
            "windows": [{"bucket":"bucket","window":"window","kind":"subscription","used_percent":10.0}]
        }],
        "ui": {"close_to_tray": true, "close_notice_seen": true}
    })).unwrap()).unwrap();
    fs::write(&prefs, br#"{"profile":{"name":"Fixture"}}"#).unwrap();
    fs::write(&session, br#"{"fixture":true}"#).unwrap();
    fs::write(
        &sidecar,
        serde_json::to_vec(&serde_json::json!({
            "next": {"data_digest": digest(&json), "hub_scope": "7".repeat(64)}, "previous": null
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(&foreign, b"foreign fixture").unwrap();
    let checks = [json, sidecar, prefs, session, foreign]
        .into_iter()
        .map(|path| {
            let hash = digest(&path);
            (path, hash)
        })
        .collect();
    (credential, checks)
}

fn check_data(credential: &Credential, files: &[(PathBuf, String)]) {
    credential.assert_unchanged();
    for (path, hash) in files {
        assert_eq!(&digest(path), hash, "changed {}", path.display());
    }
}

#[test]
#[ignore = "uses a synthetic Tauri NSIS fixture and a locally signed qualification channel"]
fn migrates_signed_beta_with_data_and_keeps_maintenance() {
    let fixture = Fixture::new();
    let paths = &fixture.paths;
    fixture.set_run();
    let (credential, files) = user_data(&fixture);
    assert!(matches!(
        detect(paths).unwrap(),
        Detected::Legacy { startup: true }
    ));
    let (workspace, stage, receipt) = fixture.payload();
    let cancel = AtomicBool::new(false);
    let kept = migrate(
        paths,
        &stage,
        workspace.path(),
        &receipt,
        &cancel,
        &fixture.mutex,
    )
    .unwrap();
    let app = paths.root.join("app.exe");
    assert!(kept.contains(&paths.legacy.root));
    assert!(!paths.legacy.root.join("app.exe").exists());
    assert!(!paths.legacy.root.join("uninstall.exe").exists());
    assert!(hkcu().open_subkey(&paths.legacy.registry).is_err());
    assert_eq!(link_target(&paths.menu), app);
    assert_eq!(link_target(&paths.legacy.desktop), app);
    assert!(!paths.startup.exists());
    let run_value = || {
        hkcu()
            .open_subkey(&paths.legacy.run_key)
            .and_then(|key| key.get_value::<String, _>("Zanryo"))
    };
    assert_eq!(run_value().unwrap(), quoted(&app));
    let windows = hkcu().open_subkey(&paths.registry).unwrap();
    assert_eq!(
        windows.get_value::<String, _>("DisplayVersion").unwrap(),
        "0.1.0-beta.2"
    );
    assert!(
        windows
            .get_value::<String, _>("ModifyPath")
            .unwrap()
            .ends_with("--maintenance")
    );
    assert!(
        windows
            .get_value::<String, _>("UninstallString")
            .unwrap()
            .ends_with("--uninstall")
    );
    assert!(matches!(detect(paths).unwrap(), Detected::Current(_)));
    check_data(&credential, &files);

    let (workspace, stage, _) = fixture.payload();
    let installed = package::owned_root(&paths.root).unwrap().unwrap();
    assert!(!installed.startup);
    install(paths, &stage, workspace.path(), &installed, &cancel).unwrap();
    assert_eq!(run_value().unwrap(), quoted(&app));
    uninstall_program(paths, &fixture.mutex, &mut |_| {}).unwrap();
    assert!(!app.exists());
    assert!(!paths.menu.exists());
    assert!(!paths.startup.exists());
    assert!(!paths.legacy.desktop.exists());
    assert!(run_value().is_err());
    assert!(hkcu().open_subkey(&paths.registry).is_err());
    assert!(matches!(
        detect(paths).unwrap(),
        Detected::Fresh {
            kept_legacy_dir: true
        }
    ));
    check_data(&credential, &files);
}

#[test]
#[ignore = "uses a synthetic Tauri NSIS fixture and a locally signed qualification channel"]
fn interrupted_migration_restores_links_program_registry_and_data() {
    for cancel_after_integration in [true, false] {
        let fixture = Fixture::new();
        let paths = &fixture.paths;
        fixture.set_run();
        let (credential, files) = user_data(&fixture);
        let (workspace, stage, receipt) = fixture.payload();
        let menu = fs::read(&paths.menu).unwrap();
        let desktop = fs::read(&paths.legacy.desktop).unwrap();
        let cancel = AtomicBool::new(false);
        let error = migrate_with(
            paths,
            &stage,
            workspace.path(),
            &receipt,
            &cancel,
            &fixture.mutex,
            || {
                assert!(paths.root.join("app.exe").exists());
                assert_eq!(link_target(&paths.menu), paths.root.join("app.exe"));
                if cancel_after_integration {
                    cancel.store(true, std::sync::atomic::Ordering::SeqCst);
                    Ok(())
                } else {
                    anyhow::bail!("synthetic failure after Windows integration")
                }
            },
        )
        .unwrap_err();
        assert_eq!(
            error.downcast_ref::<Diagnostic>().unwrap().recovery,
            Some(Recovery::Restored)
        );
        fixture.assert_legacy_intact();
        assert_eq!(fs::read(&paths.menu).unwrap(), menu);
        assert_eq!(fs::read(&paths.legacy.desktop).unwrap(), desktop);
        assert!(!paths.startup.exists());
        assert!(!paths.root.exists());
        assert_eq!(
            hkcu()
                .open_subkey(&paths.legacy.run_key)
                .unwrap()
                .get_value::<String, _>("Zanryo")
                .unwrap(),
            quoted(&paths.legacy.root.join("app.exe"))
        );
        check_data(&credential, &files);
    }
}

#[test]
#[ignore = "uses a synthetic Tauri NSIS fixture and a locally signed qualification channel"]
fn refuses_foreign_shortcut_open_app_locked_file_and_reparse_point() {
    let fixture = Fixture::new();
    let paths = &fixture.paths;
    let (workspace, stage, receipt) = fixture.payload();
    let cancel = AtomicBool::new(false);
    let run = || {
        migrate(
            paths,
            &stage,
            workspace.path(),
            &receipt,
            &cancel,
            &fixture.mutex,
        )
    };
    let other = fixture.dir.path().join("Other");
    fs::create_dir(&other).unwrap();
    fs::write(other.join("app.exe"), b"foreign").unwrap();
    make_link(&paths.menu, &other);
    assert!(detect(paths).is_err());
    assert!(run().is_err());
    assert_eq!(link_target(&paths.menu), other.join("app.exe"));
    make_link(&paths.menu, &paths.legacy.root);

    let wide: Vec<u16> = fixture.mutex.encode_utf16().chain(Some(0)).collect();
    // SAFETY: the name is NUL-terminated and is unique to this fixture.
    let mutex = unsafe { CreateMutexW(std::ptr::null(), 1, wide.as_ptr()) };
    assert!(!mutex.is_null());
    let result = run();
    // SAFETY: closes the handle just created by this test.
    unsafe { CloseHandle(mutex) };
    assert!(result.is_err());
    fixture.assert_legacy_intact();

    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(paths.legacy.root.join("app.exe"))
        .unwrap();
    assert!(run().is_err());
    drop(lock);
    fixture.assert_legacy_intact();

    let relocated = fixture.dir.path().join("renamed legacy");
    fs::rename(&paths.legacy.root, &relocated).unwrap();
    let junction = Command::new("cmd.exe")
        .creation_flags(NO_WINDOW)
        .args(["/d", "/c", "mklink", "/J"])
        .arg(&paths.legacy.root)
        .arg(&relocated)
        .output()
        .unwrap();
    assert!(junction.status.success());
    let detection = detect(paths);
    let migration = run();
    fs::remove_dir(&paths.legacy.root).unwrap();
    fs::rename(&relocated, &paths.legacy.root).unwrap();
    assert!(detection.is_err());
    assert!(migration.is_err());
    fixture.assert_legacy_intact();
    assert!(!paths.root.exists());
}

#[test]
#[ignore = "uses a synthetic Tauri NSIS fixture and a locally signed qualification channel"]
fn incomplete_rollback_is_reported_as_incomplete() {
    let fixture = Fixture::new();
    let paths = &fixture.paths;
    let (credential, files) = user_data(&fixture);
    let (workspace, stage, receipt) = fixture.payload();
    let mut lock = None;
    let error = migrate_with(
        paths,
        &stage,
        workspace.path(),
        &receipt,
        &AtomicBool::new(false),
        &fixture.mutex,
        || {
            lock = Some(
                fs::OpenOptions::new()
                    .read(true)
                    .share_mode(0)
                    .open(paths.root.join("app.exe"))
                    .unwrap(),
            );
            anyhow::bail!("synthetic integration failure with a blocking file handle")
        },
    )
    .unwrap_err();
    drop(lock);
    assert_eq!(
        error.downcast_ref::<Diagnostic>().unwrap().recovery,
        Some(Recovery::Incomplete)
    );
    fixture.assert_legacy_intact();
    check_data(&credential, &files);
}

#[test]
#[ignore = "uses a synthetic Tauri NSIS fixture and a locally signed qualification channel"]
fn unknown_and_coexisting_installations_are_not_replaced() {
    let fixture = Fixture::new();
    let paths = &fixture.paths;
    let old = &paths.legacy;
    let hkcu = hkcu();
    let key = hkcu
        .open_subkey_with_flags(&old.registry, KEY_SET_VALUE)
        .unwrap();
    key.set_value("UninstallString", &"\"C:\\other\\uninstall.exe\"")
        .unwrap();
    assert!(detect(paths).is_err());
    let (workspace, stage, receipt) = fixture.payload();
    let cancel = AtomicBool::new(false);
    assert!(
        migrate(
            paths,
            &stage,
            workspace.path(),
            &receipt,
            &cancel,
            &fixture.mutex
        )
        .is_err()
    );
    fixture.assert_legacy_intact();
    key.set_value("UninstallString", &quoted(&old.root.join("uninstall.exe")))
        .unwrap();

    fs::create_dir_all(&paths.root).unwrap();
    fs::copy(stage.join("app.exe"), paths.root.join("app.exe")).unwrap();
    fs::write(
        paths.root.join("install.json"),
        serde_json::to_vec(&receipt).unwrap(),
    )
    .unwrap();
    assert!(matches!(detect(paths).unwrap(), Detected::Coexisting(_)));
    assert!(
        migrate(
            paths,
            &stage,
            workspace.path(),
            &receipt,
            &cancel,
            &fixture.mutex
        )
        .is_err()
    );
    assert!(install(paths, &stage, workspace.path(), &receipt, &cancel).is_err());
    assert!(uninstall_program(paths, &fixture.mutex, &mut |_| {}).is_err());
    assert!(paths.root.join("app.exe").exists());
    fixture.assert_legacy_intact();
}

#[test]
#[ignore = "uses a synthetic Tauri NSIS fixture and a locally signed qualification channel"]
fn rollback_keeps_concurrent_foreign_replacements() {
    let fixture = Fixture::new();
    let paths = &fixture.paths;
    fixture.set_run();
    let (workspace, stage, receipt) = fixture.payload();
    let other = fixture.dir.path().join("foreign");
    fs::create_dir(&other).unwrap();
    fs::write(other.join("app.exe"), b"foreign").unwrap();
    let original_old = fs::read(paths.legacy.root.join("uninstall.exe")).unwrap();

    let error = migrate_with(
        paths,
        &stage,
        workspace.path(),
        &receipt,
        &AtomicBool::new(false),
        &fixture.mutex,
        || {
            make_link(&paths.legacy.desktop, &other);
            hkcu()
                .open_subkey_with_flags(&paths.legacy.run_key, KEY_SET_VALUE)?
                .set_value("Zanryo", &quoted(&other.join("app.exe")))?;
            fs::write(
                paths.legacy.root.join("uninstall.exe"),
                b"foreign replacement",
            )?;
            Ok(())
        },
    )
    .unwrap_err();
    assert_eq!(
        error.downcast_ref::<Diagnostic>().unwrap().recovery,
        Some(Recovery::Incomplete)
    );
    assert_eq!(
        fs::read(paths.legacy.root.join("uninstall.exe")).unwrap(),
        b"foreign replacement"
    );
    assert_eq!(link_target(&paths.legacy.desktop), other.join("app.exe"));
    assert_eq!(link_target(&paths.menu), paths.legacy.root.join("app.exe"));
    assert_eq!(
        hkcu()
            .open_subkey(&paths.legacy.run_key)
            .unwrap()
            .get_value::<String, _>("Zanryo")
            .unwrap(),
        quoted(&other.join("app.exe"))
    );
    assert!(!paths.root.exists());
    fs::write(paths.legacy.root.join("uninstall.exe"), original_old).unwrap();
}

#[test]
#[ignore = "uses a synthetic Tauri NSIS fixture"]
fn rejects_an_nsis_uninstaller_with_foreign_product_metadata() {
    let fixture = Fixture::new();
    let uninstall = fixture.paths.legacy.root.join("uninstall.exe");
    let mut bytes = fs::read(&uninstall).unwrap();
    let utf16_bytes = |value: &str| {
        value
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>()
    };
    let original = utf16_bytes("Zanryo");
    let foreign = utf16_bytes("OtherX");
    let mut replacements = 0;
    for offset in 0..=bytes.len() - original.len() {
        if bytes[offset..].starts_with(&original) {
            bytes[offset..offset + foreign.len()].copy_from_slice(&foreign);
            replacements += 1;
        }
    }
    assert!(replacements > 0);
    fs::write(uninstall, &bytes).unwrap();
    let error = detect(&fixture.paths).unwrap_err();
    assert_eq!(
        error.downcast_ref::<Diagnostic>().unwrap().kind,
        ErrorKind::UnknownInstallation
    );
}

#[test]
#[ignore = "uses a synthetic Tauri NSIS fixture and a locally signed qualification channel"]
fn missing_new_program_cannot_commit_the_migration() {
    let fixture = Fixture::new();
    let paths = &fixture.paths;
    let (workspace, stage, receipt) = fixture.payload();
    let error = migrate_with(
        paths,
        &stage,
        workspace.path(),
        &receipt,
        &AtomicBool::new(false),
        &fixture.mutex,
        || {
            fs::remove_file(paths.root.join("app.exe"))?;
            Ok(())
        },
    )
    .unwrap_err();
    assert_eq!(
        error.downcast_ref::<Diagnostic>().unwrap().recovery,
        Some(Recovery::Incomplete)
    );
    fixture.assert_legacy_intact();
}

#[test]
#[ignore = "uses a synthetic Tauri NSIS fixture and a locally signed qualification channel"]
fn replaced_legacy_program_is_kept_and_not_reported_as_restored() {
    let fixture = Fixture::new();
    let paths = &fixture.paths;
    let (workspace, stage, receipt) = fixture.payload();
    let original = fs::read(paths.legacy.root.join("app.exe")).unwrap();
    let replaced = paths.legacy.root.join("uninstall.exe");
    let error = migrate_with(
        paths,
        &stage,
        workspace.path(),
        &receipt,
        &AtomicBool::new(false),
        &fixture.mutex,
        || {
            fs::write(&replaced, b"foreign replacement")?;
            Ok(())
        },
    )
    .unwrap_err();
    assert_eq!(
        error.downcast_ref::<Diagnostic>().unwrap().recovery,
        Some(Recovery::Incomplete)
    );
    assert_eq!(
        fs::read(paths.legacy.root.join("app.exe")).unwrap(),
        original
    );
    assert_eq!(fs::read(replaced).unwrap(), b"foreign replacement");
    assert_eq!(link_target(&paths.menu), paths.legacy.root.join("app.exe"));
    assert!(!paths.root.exists());
}
