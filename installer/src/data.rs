//! Données locales de Zanryo Desktop effacées par la réinitialisation ou la désinstallation
//! avec effacement confirmé.
//!
//! - `%APPDATA%\fr.kyaemma.zanryo\zanryo-v1.json` : sources, réglages, historique local, file d’envoi
//!   (et les fichiers temporaires identifiés d’une écriture atomique interrompue) ;
//! - `%LOCALAPPDATA%\fr.kyaemma.zanryo\EBWebView` : profil WebView2, qui garde les préférences de
//!   l’interface (langue, jauges, fenêtres masquées…) ;
//! - coffre Windows : les cibles `<32 hex>.fr.kyaemma.zanryo` (clé du Hub, destinations d’alerte).
//!
//! Les sessions des CLI (`~/.codex`, `~/.claude`…) et les données du Hub distant sont hors périmètre.
//! Les entrées inconnues qui côtoient les fichiers de configuration ou le profil WebView2 sont
//! conservées et signalées.
use crate::{
    diagnostic::{self, Diagnostic},
    lang::{ErrorKind, tr},
    package::safe_path,
};
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    path::{Component, Path, PathBuf, Prefix},
    time::Duration,
};

#[cfg(not(feature = "qualification"))]
pub const IDENTIFIER: &str = "fr.kyaemma.zanryo";
/// Build de qualification : identité à part (données, coffre, mutex, inscription Windows), pour
/// essayer le vrai parcours sans toucher à une installation ni aux données de l’utilisateur.
#[cfg(feature = "qualification")]
pub const IDENTIFIER: &str = concat!(
    "fr.kyaemma.zanryo.qualification",
    env!("ZANRYO_QUALIFY_SUFFIX")
);

/// `%LOCALAPPDATA%` et `%APPDATA%`. Une build de qualification les place sous
/// `ZANRYO_QUALIFY_ROOT` (fixé à la compilation) : un profil fictif, jetable.
pub fn profile() -> Result<(PathBuf, PathBuf)> {
    #[cfg(feature = "qualification")]
    let (local, roaming) = {
        let base = profile_root(PathBuf::from(env!("ZANRYO_QUALIFY_ROOT")))?;
        (base.join("Local"), base.join("Roaming"))
    };
    #[cfg(not(feature = "qualification"))]
    let (local, roaming) = (
        known_folder(&windows_sys::Win32::UI::Shell::FOLDERID_LocalAppData)?,
        known_folder(&windows_sys::Win32::UI::Shell::FOLDERID_RoamingAppData)?,
    );
    Ok((profile_root(local)?, profile_root(roaming)?))
}

#[cfg(not(feature = "qualification"))]
pub fn known_folder(id: &windows_sys::core::GUID) -> Result<PathBuf> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, ptr};
    use windows_sys::Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{KF_FLAG_DONT_VERIFY, SHGetKnownFolderPath},
    };
    let mut buffer = ptr::null_mut();
    // SAFETY: the shell allocates a terminated string, freed with CoTaskMemFree.
    let result = unsafe {
        SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY as u32, ptr::null_mut(), &mut buffer)
    };
    ensure!(
        result >= 0 && !buffer.is_null(),
        "Windows known folder HRESULT {result:#x}"
    );
    let path = unsafe {
        let mut len = 0;
        while *buffer.add(len) != 0 {
            len += 1;
        }
        let path = OsString::from_wide(std::slice::from_raw_parts(buffer, len));
        CoTaskMemFree(buffer.cast());
        PathBuf::from(path)
    };
    ensure!(path.is_absolute(), "Windows known folder is not absolute");
    Ok(path)
}

fn profile_root(path: PathBuf) -> Result<PathBuf> {
    let mut components = path.components();
    let filesystem = matches!(
        components.next(),
        Some(Component::Prefix(prefix))
            if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)
                | Prefix::UNC(..) | Prefix::VerbatimUNC(..))
    );
    ensure!(
        filesystem
            && components.next() == Some(Component::RootDir)
            && components.clone().next().is_some()
            && components.all(|component| match component {
                Component::Normal(name) => name.to_str().is_some_and(|name| {
                    !name.ends_with(['.', ' '])
                        && !name.contains([':', '<', '>', '"', '|', '?', '*'])
                        && !name.chars().any(|c| c < ' ')
                }),
                _ => false,
            }),
        "{}",
        tr(
            "Dossier de profil Windows invalide",
            "Invalid Windows profile folder"
        )
    );
    Ok(path)
}

pub struct DataPaths {
    /// `%APPDATA%\<identifiant>`
    pub roaming: PathBuf,
    /// `%LOCALAPPDATA%\<identifiant>`
    pub local: PathBuf,
    /// Service des entrées du coffre (`<emplacement>.<service>`).
    pub service: String,
    /// Mutex d’instance unique créé par Zanryo Desktop tant qu’il tourne.
    pub mutex: String,
}

impl DataPaths {
    pub fn user() -> Result<Self> {
        let (local, roaming) = profile()?;
        Ok(Self {
            roaming: roaming.join(IDENTIFIER),
            local: local.join(IDENTIFIER),
            service: IDENTIFIER.into(),
            // tauri-plugin-single-instance : `{identifiant}-sim`, dans la session de l’utilisateur.
            mutex: format!("{IDENTIFIER}-sim"),
        })
    }

    pub fn check_erase_paths(&self) -> Result<()> {
        let result = (|| {
            for path in [&self.local, &self.roaming] {
                if check_data_directory(path)? {
                    fs::read_dir(path)?;
                }
            }
            Ok(())
        })();
        diagnostic::wrap(result, ErrorKind::UnsafeDataPath)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AppState {
    Closed,
    Open,
    Unknown,
}

impl AppState {
    fn open_error(code: Option<i32>) -> Self {
        match code {
            Some(code) if code == windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND as i32 => {
                Self::Closed
            }
            _ => Self::Unknown,
        }
    }

    pub fn diagnostic(self) -> Option<ErrorKind> {
        match self {
            Self::Closed => None,
            Self::Open => Some(ErrorKind::AppOpen),
            Self::Unknown => Some(ErrorKind::AppStatus),
        }
    }
}

/// Vérifie le mutex Desktop de la session courante. Une erreur de lecture est indéterminée.
pub fn app_state(mutex: &str) -> AppState {
    use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::OpenMutexW};
    const SYNCHRONIZE: u32 = 0x0010_0000;
    let name: Vec<u16> = mutex.encode_utf16().chain(Some(0)).collect();
    // SAFETY: nom terminé par NUL, vivant pendant l’appel ; la poignée est refermée aussitôt.
    unsafe {
        let handle = OpenMutexW(SYNCHRONIZE, 0, name.as_ptr());
        if handle.is_null() {
            return AppState::open_error(std::io::Error::last_os_error().raw_os_error());
        }
        CloseHandle(handle);
        AppState::Open
    }
}

#[cfg(debug_assertions)]
pub fn ensure_closed_message() -> &'static str {
    tr(
        "Zanryo est ouvert. Quittez-le depuis la zone de notification (clic droit sur l'icône, puis « Quitter Zanryo »), puis réessayez.",
        "Zanryo is running. Quit it from the notification area (right-click the icon, then “Quit Zanryo”), then try again.",
    )
}

pub fn ensure_closed(mutex: &str) -> Result<()> {
    if let Some(reason) = app_state(mutex).diagnostic() {
        return Err(Diagnostic::new(reason).into());
    }
    Ok(())
}

/// Ce qu’une suppression a laissé en place, pour le dire à l’utilisateur.
#[derive(Default, Debug)]
pub struct Kept(pub Vec<PathBuf>);

/// Emplacements `<32 hex minuscules>.<service>` du coffre : ceux que Zanryo crée, et eux seuls.
pub fn credentials(service: &str) -> Result<Vec<String>> {
    use windows_sys::Win32::Security::Credentials::{CREDENTIALW, CredEnumerateW, CredFree};
    // CredEnumerateW n’accepte qu’un préfixe suivi de « * » : un filtre « *.service » n’est pas
    // pris en charge et rend des listes incomplètes. On lit tout le coffre de l’utilisateur et on
    // filtre nous-mêmes sur la forme exacte des emplacements de Zanryo.
    let mut count = 0u32;
    let mut list: *mut *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: la liste rendue est libérée par CredFree.
    let ok = unsafe { CredEnumerateW(std::ptr::null(), 0, &mut count, &mut list) };
    if ok == 0 {
        const ERROR_NOT_FOUND: u32 = 1168;
        let error = std::io::Error::last_os_error();
        if error.raw_os_error() == Some(ERROR_NOT_FOUND as i32) {
            return Ok(Vec::new());
        }
        return Err(error).context(tr(
            "Lecture du coffre Windows impossible",
            "Cannot read the Windows credential vault",
        ));
    }
    let mut out = Vec::new();
    for i in 0..count as usize {
        // SAFETY: `count` éléments valides tant que la liste n’est pas libérée.
        let target = unsafe {
            let cred = *list.add(i);
            wide_to_string((*cred).TargetName)
        };
        if owned_target(&target, service) {
            out.push(target);
        }
    }
    unsafe { CredFree(list.cast()) };
    out.sort();
    Ok(out)
}

fn owned_target(target: &str, service: &str) -> bool {
    target
        .strip_suffix(service)
        .and_then(|s| s.strip_suffix('.'))
        .is_some_and(|slot| {
            slot.len() == 32
                && slot
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
}

fn wide_to_string(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    // SAFETY: chaîne terminée par NUL fournie par Windows.
    unsafe {
        let mut len = 0;
        while *ptr.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
    }
}

/// Retire les entrées du coffre propres à Zanryo. Rend le nombre d’entrées supprimées.
pub fn remove_credentials(service: &str) -> Result<usize> {
    use windows_sys::Win32::Security::Credentials::{CRED_TYPE_GENERIC, CredDeleteW};
    // Une énumération du coffre peut revenir incomplète pendant que d’autres programmes y écrivent :
    // on repasse tant qu’elle trouve des emplacements Zanryo, et on ne conclut qu’après une seconde
    // énumération vide.
    let mut removed = 0;
    let mut empty = 0;
    for _ in 0..8 {
        let targets = credentials(service)?;
        if targets.is_empty() {
            empty += 1;
            if empty == 2 {
                return Ok(removed);
            }
            std::thread::sleep(Duration::from_millis(60));
            continue;
        }
        empty = 0;
        for target in &targets {
            let wide: Vec<u16> = target.encode_utf16().chain(Some(0)).collect();
            // SAFETY: cible terminée par NUL, vivante pendant l’appel.
            if unsafe { CredDeleteW(wide.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0 {
                let error = std::io::Error::last_os_error();
                if error.raw_os_error() != Some(1168) {
                    return Err(error).context(tr(
                        "Suppression d'une clé du coffre Windows impossible",
                        "Cannot delete a key from the Windows credential vault",
                    ));
                }
            } else {
                removed += 1;
            }
        }
    }
    anyhow::bail!(
        "{}",
        tr(
            "Des clés Zanryo restent dans le coffre Windows ; réessayez.",
            "Some Zanryo keys remain in the Windows credential vault; try again.",
        )
    )
}

fn check_data_directory(dir: &Path) -> Result<bool> {
    safe_path(dir)?;
    let meta = match fs::symlink_metadata(dir) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.into()),
    };
    ensure!(
        meta.is_dir(),
        "{}",
        trf!(
            "{} n'est pas un dossier",
            "{} is not a folder",
            dir.display()
        )
    );
    Ok(true)
}

fn owned_roaming_file(name: &str) -> bool {
    matches!(name, "zanryo-v1.json" | "zanryo-v1.json.hub-scope")
        // Correspond au préfixe utilisé par storage::atomic_write dans Zanryo Desktop.
        || name.strip_prefix("zanryo-v1.json.tmp-").is_some_and(|suffix| {
            suffix.len() == 6 && suffix.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
}

/// Efface les entrées reconnues dans le dossier, en laissant les points de réanalyse en place.
fn remove_known(
    dir: &Path,
    owns_entry: impl Fn(&str, fs::FileType) -> bool,
    kept: &mut Kept,
) -> Result<()> {
    if !check_data_directory(dir)? {
        return Ok(());
    }
    let already_kept = kept.0.len();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let kind = entry.file_type()?;
        let reparse = {
            use std::os::windows::fs::MetadataExt;
            fs::symlink_metadata(&path)?.file_attributes() & 0x400 != 0
        };
        if reparse || !owns_entry(&name, kind) {
            kept.0.push(path);
        } else if kind.is_file() {
            retry(|| fs::remove_file(&path)).with_context(|| {
                trf!(
                    "Impossible de supprimer {}",
                    "Cannot delete {}",
                    path.display()
                )
            })?;
        } else {
            // `remove_dir_all` ne traverse pas les jonctions : il retire le lien, pas sa cible.
            retry(|| fs::remove_dir_all(&path)).with_context(|| {
                trf!(
                    "Impossible de supprimer {}. Fermez Zanryo et réessayez.",
                    "Cannot delete {}. Close Zanryo and try again.",
                    path.display()
                )
            })?;
        }
    }
    if kept.0.len() == already_kept {
        retry(|| fs::remove_dir(dir)).with_context(|| {
            trf!(
                "Impossible de supprimer {}",
                "Cannot delete {}",
                dir.display()
            )
        })?;
    }
    Ok(())
}

/// Le profil WebView2 se libère un peu après la fermeture de Zanryo : quelques essais espacés.
fn retry(mut op: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
    let mut last = None;
    for delay in [0, 150, 400, 900, 1500] {
        std::thread::sleep(Duration::from_millis(delay));
        match op() {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap())
}

/// Les trois parties des données locales, dans l’ordre où elles sont effacées.
pub fn steps() -> [&'static str; 3] {
    [
        tr(
            "Clés enregistrées dans le coffre Windows",
            "Keys saved in the Windows credential vault",
        ),
        tr("Préférences de l'interface", "Interface preferences"),
        tr(
            "Sources, réglages et historique local",
            "Sources, settings and local history",
        ),
    ]
}

/// Efface les données locales. `step(i)` annonce chaque partie avant de la traiter.
/// Sans effet sur ce qui est inconnu ; rejouable après un échec partiel.
pub fn remove(paths: &DataPaths, step: &mut dyn FnMut(usize)) -> Result<Kept> {
    ensure_closed(&paths.mutex)?;
    paths.check_erase_paths()?;
    let mut kept = Kept::default();
    step(0);
    remove_credentials(&paths.service)?;
    step(1);
    remove_known(
        &paths.local,
        |name, kind| kind.is_dir() && name == "EBWebView",
        &mut kept,
    )?;
    step(2);
    remove_known(
        &paths.roaming,
        |name, kind| kind.is_file() && owned_roaming_file(name),
        &mut kept,
    )?;
    Ok(kept)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use windows_sys::Win32::Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredWriteW,
    };

    // Les cibles sont isolées, mais CredEnumerateW énumère le même coffre pour ces tests.
    static VAULT_FIXTURES: std::sync::Mutex<()> = std::sync::Mutex::new(());

    pub fn isolated(d: &tempfile::TempDir) -> DataPaths {
        let name = d
            .path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .replace(|c: char| !c.is_ascii_alphanumeric(), "");
        DataPaths {
            roaming: d.path().join(r"Roaming\fr.kyaemma.zanryo"),
            local: d.path().join(r"Local\fr.kyaemma.zanryo"),
            service: format!("zanryo-installer-test-{name}"),
            mutex: format!("zanryo-installer-test-{name}-sim"),
        }
    }

    pub fn write_credential(target: &str) {
        let mut target: Vec<u16> = target.encode_utf16().chain(Some(0)).collect();
        let mut user: Vec<u16> = "test".encode_utf16().chain(Some(0)).collect();
        let secret = b"secret";
        let cred = CREDENTIALW {
            Flags: 0,
            Type: CRED_TYPE_GENERIC,
            TargetName: target.as_mut_ptr(),
            Comment: std::ptr::null_mut(),
            LastWritten: unsafe { std::mem::zeroed() },
            CredentialBlobSize: secret.len() as u32,
            CredentialBlob: secret.as_ptr() as *mut u8,
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            AttributeCount: 0,
            Attributes: std::ptr::null_mut(),
            TargetAlias: std::ptr::null_mut(),
            UserName: user.as_mut_ptr(),
        };
        assert_ne!(unsafe { CredWriteW(&cred, 0) }, 0, "CredWriteW");
    }

    pub fn fill(paths: &DataPaths) {
        fs::create_dir_all(&paths.roaming).unwrap();
        fs::write(paths.roaming.join("zanryo-v1.json"), b"{}").unwrap();
        fs::write(paths.roaming.join("zanryo-v1.json.hub-scope"), b"{}").unwrap();
        fs::write(paths.roaming.join("zanryo-v1.json.tmp-A1b2C3"), b"partial").unwrap();
        fs::create_dir_all(paths.local.join(r"EBWebView\Default\Local Storage")).unwrap();
        fs::write(
            paths
                .local
                .join(r"EBWebView\Default\Local Storage\leveldb.log"),
            b"prefs",
        )
        .unwrap();
        write_credential(&format!(
            "0123456789abcdef0123456789abcdef.{}",
            paths.service
        ));
        write_credential(&format!(
            "fedcba9876543210fedcba9876543210.{}",
            paths.service
        ));
    }

    fn make_junction(link: &Path, target: &Path) {
        let output = std::process::Command::new("cmd.exe")
            .args(["/D", "/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "mklink failed for {}",
            link.display()
        );
    }

    /// Lecture seule du vrai coffre : `cargo test -- --ignored real_vault_read_only`.
    #[test]
    #[ignore]
    fn real_vault_read_only() {
        let found = credentials(IDENTIFIER).unwrap();
        eprintln!(
            "{} emplacement(s) Zanryo dans le coffre de cet utilisateur",
            found.len()
        );
    }
    #[test]
    fn denied_mutex_access_does_not_count_as_closed() {
        use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND};
        let denied = AppState::open_error(Some(ERROR_ACCESS_DENIED as i32));
        assert_eq!(denied, AppState::Unknown);
        assert_eq!(denied.diagnostic(), Some(ErrorKind::AppStatus));
        assert_eq!(
            AppState::open_error(Some(ERROR_FILE_NOT_FOUND as i32)),
            AppState::Closed
        );
    }

    #[test]
    fn owned_targets_only() {
        let s = "fr.kyaemma.zanryo";
        assert!(owned_target(
            "0123456789abcdef0123456789abcdef.fr.kyaemma.zanryo",
            s
        ));
        for other in [
            "0123456789ABCDEF0123456789ABCDEF.fr.kyaemma.zanryo",
            "hub.fr.kyaemma.zanryo",
            "0123456789abcdef0123456789abcdef.fr.kyaemma.zanryo.evil",
            "0123456789abcdef0123456789abcdef-fr.kyaemma.zanryo",
            "codex.fr.kyaemma.zanryo",
            "fr.kyaemma.zanryo",
        ] {
            assert!(!owned_target(other, s), "{other}");
        }
    }

    #[test]
    fn profile_roots_must_be_unambiguous_absolute_directories() {
        for path in [
            "",
            r"Roaming",
            r"\Roaming",
            r"C:Roaming",
            r"C:\",
            r"C:\Users\..\Roaming",
            r"C:\Users\Alice.\Roaming",
            r"C:\Users\Alice:config",
            r"C:\Users\*\Roaming",
            r"\\.\C:\Roaming",
            r"\\server\share\",
        ] {
            assert!(profile_root(PathBuf::from(path)).is_err(), "{path:?}");
        }
        for path in [
            r"C:\Users\Profil été\AppData\Roaming",
            r"\\server\share\Alice",
            r"\\?\C:\Users\Alice",
        ] {
            assert!(profile_root(PathBuf::from(path)).is_ok(), "{path:?}");
        }
    }

    #[test]
    fn removes_data_credentials_and_keeps_the_unknown() {
        let _vault = VAULT_FIXTURES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let d = tempfile::Builder::new()
            .prefix("zanryo data é ")
            .tempdir()
            .unwrap();
        let paths = isolated(&d);
        fill(&paths);
        // Inconnus : un fichier, une entrée du coffre qui n’a pas la forme d’un emplacement Zanryo,
        // et un dossier voisin (la session d’une CLI, par exemple).
        fs::write(paths.roaming.join("notes.txt"), b"mine").unwrap();
        let legacy_temp = paths.roaming.join(".tmpA1b2C3");
        fs::write(&legacy_temp, b"unattributed").unwrap();
        let foreign = format!("not-a-slot.{}", paths.service);
        write_credential(&foreign);
        let cli = d.path().join(r"Home\.codex\auth.json");
        fs::create_dir_all(cli.parent().unwrap()).unwrap();
        fs::write(&cli, b"session").unwrap();
        assert_eq!(credentials(&paths.service).unwrap().len(), 2);

        let mut seen = vec![];
        let kept = remove(&paths, &mut |i| seen.push(i)).unwrap();
        assert_eq!(seen, [0, 1, 2]);
        assert!(credentials(&paths.service).unwrap().is_empty());
        assert!(!paths.local.exists());
        assert!(!paths.roaming.join("zanryo-v1.json").exists());
        assert!(!paths.roaming.join("zanryo-v1.json.hub-scope").exists());
        assert!(!paths.roaming.join("zanryo-v1.json.tmp-A1b2C3").exists());
        assert_eq!(kept.0.len(), 2);
        assert!(kept.0.contains(&paths.roaming.join("notes.txt")));
        assert!(kept.0.contains(&legacy_temp));
        assert_eq!(fs::read(&legacy_temp).unwrap(), b"unattributed");
        assert_eq!(fs::read(paths.roaming.join("notes.txt")).unwrap(), b"mine");
        assert_eq!(fs::read(&cli).unwrap(), b"session");

        // Rejouable : plus rien à effacer, aucune erreur ; l’entrée étrangère est toujours là.
        remove(&paths, &mut |_| ()).unwrap();
        let mut target: Vec<u16> = foreign.encode_utf16().chain(Some(0)).collect();
        let ok = unsafe {
            windows_sys::Win32::Security::Credentials::CredDeleteW(
                target.as_mut_ptr(),
                CRED_TYPE_GENERIC,
                0,
            )
        };
        let err = std::io::Error::last_os_error();
        assert_ne!(
            ok, 0,
            "entrée étrangère conservée ? {err:?} cible={foreign}"
        );
    }

    #[test]
    fn refuses_while_zanryo_runs() {
        use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::CreateMutexW};
        let _vault = VAULT_FIXTURES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let d = tempfile::tempdir().unwrap();
        let paths = isolated(&d);
        fill(&paths);
        let name: Vec<u16> = paths.mutex.encode_utf16().chain(Some(0)).collect();
        let mutex = unsafe { CreateMutexW(std::ptr::null(), 1, name.as_ptr()) };
        assert!(!mutex.is_null());
        assert_eq!(app_state(&paths.mutex), AppState::Open);
        assert!(remove(&paths, &mut |_| ()).is_err());
        assert!(paths.roaming.join("zanryo-v1.json").exists());
        assert!(paths.roaming.join("zanryo-v1.json.hub-scope").exists());
        assert_eq!(credentials(&paths.service).unwrap().len(), 2);
        unsafe { CloseHandle(mutex) };
        assert_eq!(app_state(&paths.mutex), AppState::Closed);
        remove(&paths, &mut |_| ()).unwrap();
        assert!(credentials(&paths.service).unwrap().is_empty());
    }

    #[test]
    fn never_follows_a_junction() {
        let _vault = VAULT_FIXTURES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let d = tempfile::tempdir().unwrap();
        let paths = isolated(&d);
        fill(&paths);
        let outside = d.path().join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("precious.txt"), b"keep").unwrap();
        let junction = paths.local.join("EBWebView");
        fs::remove_dir_all(&junction).unwrap();
        make_junction(&junction, &outside);
        let kept = remove(&paths, &mut |_| ()).unwrap();
        assert!(kept.0.contains(&junction));
        assert_eq!(fs::read(outside.join("precious.txt")).unwrap(), b"keep");
        fs::remove_dir(&junction).unwrap();

        fs::create_dir(&junction).unwrap();
        make_junction(&junction.join("Linked"), &outside);
        remove(&paths, &mut |_| ()).unwrap();
        assert!(!paths.local.exists());
        assert_eq!(fs::read(outside.join("precious.txt")).unwrap(), b"keep");
    }

    #[test]
    fn redirected_roaming_root_refuses_erase_before_deleting_anything() {
        let _vault = VAULT_FIXTURES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let d = tempfile::tempdir().unwrap();
        let paths = isolated(&d);
        fill(&paths);
        let outside = d.path().join("outside");
        fs::rename(&paths.roaming, &outside).unwrap();
        make_junction(&paths.roaming, &outside);

        let mut steps = Vec::new();
        let result = remove(&paths, &mut |step| steps.push(step));
        fs::remove_dir(&paths.roaming).unwrap();
        let remaining = remove_credentials(&paths.service).unwrap();

        assert!(result.is_err());
        assert!(steps.is_empty());
        assert_eq!(remaining, 2);
        assert_eq!(fs::read(outside.join("zanryo-v1.json")).unwrap(), b"{}");
        assert_eq!(
            fs::read(outside.join("zanryo-v1.json.hub-scope")).unwrap(),
            b"{}"
        );
        assert_eq!(
            fs::read(
                paths
                    .local
                    .join(r"EBWebView\Default\Local Storage\leveldb.log")
            )
            .unwrap(),
            b"prefs"
        );
    }

    #[test]
    fn file_in_roaming_ancestor_refuses_erase_before_deleting_anything() {
        let _vault = VAULT_FIXTURES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let d = tempfile::tempdir().unwrap();
        let paths = isolated(&d);
        fill(&paths);
        let parent = paths.roaming.parent().unwrap();
        let saved = d.path().join("saved-roaming");
        fs::rename(parent, &saved).unwrap();
        fs::write(parent, b"foreign").unwrap();

        let mut steps = Vec::new();
        let result = remove(&paths, &mut |step| steps.push(step));
        let remaining = remove_credentials(&paths.service).unwrap();

        assert_eq!(remaining, 2, "erase reached the credential vault");
        assert!(result.is_err());
        assert!(steps.is_empty());
        assert_eq!(fs::read(parent).unwrap(), b"foreign");
        assert_eq!(
            fs::read(
                saved
                    .join(paths.roaming.file_name().unwrap())
                    .join("zanryo-v1.json")
            )
            .unwrap(),
            b"{}"
        );
        assert_eq!(
            fs::read(
                paths
                    .local
                    .join(r"EBWebView\Default\Local Storage\leveldb.log")
            )
            .unwrap(),
            b"prefs"
        );
    }
}
