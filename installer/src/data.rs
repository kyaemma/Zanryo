//! Données locales de Zanryo Desktop : ce que la réinitialisation et la désinstallation avec
//! « Supprimer également mes données locales » effacent, et rien d’autre.
//!
//! Windows :
//! - `%APPDATA%\fr.kyaemma.zanryo\zanryo-v1.json` : sources, réglages, historique local, file d’envoi
//!   (et les fichiers temporaires `.tmp*` d’une écriture atomique interrompue) ;
//! - `%LOCALAPPDATA%\fr.kyaemma.zanryo\EBWebView` : profil WebView2, qui garde les préférences de
//!   l’interface (langue, jauges, fenêtres masquées…) ;
//! - coffre Windows : les cibles `<32 hex>.fr.kyaemma.zanryo` (clé du Hub, destinations d’alerte).
//!
//! Linux (un seul dossier, `$XDG_DATA_HOME/fr.kyaemma.zanryo`, par défaut `~/.local/share/…`) :
//! - `zanryo-v1.json` et ses `.tmp*`, comme sous Windows ;
//! - les dossiers et bases de WebKitGTK (`localstorage`, `WebKitCache`, `cookies`…), qui gardent
//!   les préférences de l’interface ;
//! - trousseau du noyau (keyutils) : les clés `keyring-rs:<32 hex>@fr.kyaemma.zanryo`.
//!
//! Jamais touchés : les sessions des CLI des fournisseurs (`~/.codex`, `~/.claude`…), les données du
//! Hub distant, et tout fichier ou dossier inconnu, laissé en place et signalé.
use crate::{
    lang::tr,
    package::{is_link, safe_path},
};
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

#[cfg(not(feature = "qualification"))]
pub const IDENTIFIER: &str = "fr.kyaemma.zanryo";
/// Build de qualification : identité à part (données, coffre, mutex, inscription système), pour
/// essayer le vrai parcours sans toucher à une installation ni aux données de l’utilisateur.
#[cfg(feature = "qualification")]
pub const IDENTIFIER: &str = "fr.kyaemma.zanryo.qualification";

/// Dossiers de base de l’utilisateur : `(%LOCALAPPDATA%, %APPDATA%)` sous Windows,
/// `(XDG_DATA_HOME, XDG_CONFIG_HOME)` sous Linux. Une build de qualification les place sous
/// `ZANRYO_QUALIFY_ROOT` (fixé à la compilation) : un profil fictif, jetable.
#[cfg(windows)]
pub fn profile() -> Result<(PathBuf, PathBuf)> {
    #[cfg(feature = "qualification")]
    {
        let base = PathBuf::from(env!("ZANRYO_QUALIFY_ROOT"));
        return Ok((base.join("Local"), base.join("Roaming")));
    }
    #[cfg(not(feature = "qualification"))]
    {
        let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").context("LOCALAPPDATA absent")?);
        let roaming = PathBuf::from(std::env::var_os("APPDATA").context("APPDATA absent")?);
        Ok((local, roaming))
    }
}
/// Sous Linux, les deux dossiers sont créés au besoin puis résolus : un `/home` lien symbolique
/// (Fedora Silverblue, par exemple) ne doit pas passer pour un lien posé dans le dossier d’installation.
#[cfg(not(windows))]
pub fn profile() -> Result<(PathBuf, PathBuf)> {
    let settle = |path: PathBuf| -> Result<PathBuf> {
        fs::create_dir_all(&path).with_context(|| path.display().to_string())?;
        Ok(fs::canonicalize(&path)?)
    };
    #[cfg(feature = "qualification")]
    {
        let base = PathBuf::from(env!("ZANRYO_QUALIFY_ROOT"));
        return Ok((settle(base.join("data"))?, settle(base.join("config"))?));
    }
    #[cfg(not(feature = "qualification"))]
    {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .context("HOME absent")?;
        // Spécification XDG : une valeur relative est ignorée.
        let xdg = |name: &str, default: &str| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .unwrap_or_else(|| home.join(default))
        };
        Ok((settle(xdg("XDG_DATA_HOME", ".local/share"))?, settle(xdg("XDG_CONFIG_HOME", ".config"))?))
    }
}

pub struct DataPaths {
    /// `%APPDATA%\<identifiant>` ; sous Linux, `$XDG_DATA_HOME/<identifiant>`.
    pub roaming: PathBuf,
    /// `%LOCALAPPDATA%\<identifiant>` ; sous Linux, le même dossier que `roaming`.
    pub local: PathBuf,
    /// Service des entrées du coffre (`<emplacement>.<service>`, ou `keyring-rs:<emplacement>@<service>`).
    pub service: String,
    /// Mutex d’instance unique créé par Zanryo Desktop tant qu’il tourne ; sous Linux, le nom
    /// D-Bus qu’il possède sur le bus de session.
    pub mutex: String,
}

impl DataPaths {
    pub fn user() -> Result<Self> {
        #[cfg(windows)]
        let (local, roaming) = profile()?;
        #[cfg(not(windows))]
        let (local, roaming) = {
            let (data, _) = profile()?;
            (data.clone(), data)
        };
        Ok(Self {
            roaming: roaming.join(IDENTIFIER),
            local: local.join(IDENTIFIER),
            service: IDENTIFIER.into(),
            // tauri-plugin-single-instance : `{identifiant}-sim` (mutex Windows) ou
            // `{identifiant}.SingleInstance` (nom D-Bus), dans la session de l’utilisateur.
            #[cfg(windows)]
            mutex: format!("{IDENTIFIER}-sim"),
            #[cfg(not(windows))]
            mutex: format!("{IDENTIFIER}.SingleInstance"),
        })
    }
}

/// Zanryo Desktop tourne-t-il (n’importe quelle installation, pour cet utilisateur) ?
#[cfg(windows)]
pub fn app_running(mutex: &str) -> bool {
    use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::OpenMutexW};
    const SYNCHRONIZE: u32 = 0x0010_0000;
    let name: Vec<u16> = mutex.encode_utf16().chain(Some(0)).collect();
    // SAFETY: nom terminé par NUL, vivant pendant l’appel ; la poignée est refermée aussitôt.
    unsafe {
        let handle = OpenMutexW(SYNCHRONIZE, 0, name.as_ptr());
        if handle.is_null() {
            return false;
        }
        CloseHandle(handle);
        true
    }
}
/// Sous Linux, le nom D-Bus de l’instance unique a-t-il un propriétaire ? Sans bus de session,
/// Zanryo lui-même démarre sans ce nom : l’installation vérifie aussi les processus (`linux.rs`).
#[cfg(not(windows))]
pub fn app_running(name: &str) -> bool {
    use zbus::{blocking::{Connection, fdo::DBusProxy}, names::BusName};
    let Ok(name) = BusName::try_from(name) else {
        return false;
    };
    let Ok(bus) = Connection::session() else {
        return false;
    };
    let Ok(proxy) = DBusProxy::new(&bus) else {
        return false;
    };
    proxy.name_has_owner(name).unwrap_or(false)
}

#[cfg(debug_assertions)]
pub fn ensure_closed_message() -> &'static str {
    tr(
        "Zanryo est ouvert. Quittez-le depuis la zone de notification (clic droit sur l'icône, puis « Quitter Zanryo »), puis réessayez.",
        "Zanryo is running. Quit it from the notification area (right-click the icon, then “Quit Zanryo”), then try again.",
    )
}

pub fn ensure_closed(mutex: &str) -> Result<()> {
    ensure!(
        !app_running(mutex),
        "{}",
        tr(
            "Zanryo est ouvert. Quittez-le depuis la zone de notification (clic droit sur l'icône, puis « Quitter Zanryo »), puis réessayez.",
            "Zanryo is running. Quit it from the notification area (right-click the icon, then “Quit Zanryo”), then try again."
        )
    );
    Ok(())
}

/// Ce qu’une suppression a laissé en place, pour le dire à l’utilisateur.
#[derive(Default, Debug)]
pub struct Kept(pub Vec<PathBuf>);

/// `<32 hex minuscules>` : la forme des emplacements que Zanryo crée, et eux seuls.
fn owned_slot(slot: &str) -> bool {
    slot.len() == 32 && slot.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Coffre Windows : `<emplacement>.<service>`.
#[cfg(windows)]
fn owned_target(target: &str, service: &str) -> bool {
    target
        .strip_suffix(service)
        .and_then(|s| s.strip_suffix('.'))
        .is_some_and(owned_slot)
}
/// Trousseau Linux (crate keyring, keyutils) : `keyring-rs:<emplacement>@<service>`.
#[cfg(not(windows))]
fn owned_target(description: &str, service: &str) -> bool {
    description
        .strip_prefix("keyring-rs:")
        .and_then(|s| s.strip_suffix(service))
        .and_then(|s| s.strip_suffix('@'))
        .is_some_and(owned_slot)
}

/// Emplacements `<32 hex minuscules>.<service>` du coffre : ceux que Zanryo crée, et eux seuls.
#[cfg(windows)]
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

#[cfg(windows)]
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
#[cfg(windows)]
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

/// Trousseaux où le crate keyring range ses clés : celui de la session, et le trousseau persistant
/// de l’utilisateur auquel il les lie aussi. Un trousseau inaccessible est simplement ignoré.
#[cfg(not(windows))]
fn keyrings() -> Vec<linux_keyutils::KeyRing> {
    use linux_keyutils::{KeyRing, KeyRingIdentifier};
    let mut rings = vec![];
    for ring in [
        KeyRing::from_special_id(KeyRingIdentifier::Session, false),
        KeyRing::get_persistent(KeyRingIdentifier::Session),
        KeyRing::from_special_id(KeyRingIdentifier::User, false),
    ]
    .into_iter()
    .flatten()
    {
        if !rings.contains(&ring) {
            rings.push(ring);
        }
    }
    rings
}

/// Clés du trousseau propres à Zanryo, avec leur description.
#[cfg(not(windows))]
fn owned_keys(service: &str) -> Vec<(linux_keyutils::Key, String)> {
    let mut out: Vec<(linux_keyutils::Key, String)> = vec![];
    for ring in keyrings() {
        let Ok(links) = ring.get_links(4096) else {
            continue;
        };
        for key in links.iter().filter_map(|node| node.as_key()) {
            let Ok(meta) = key.metadata() else {
                continue;
            };
            let description = meta.get_description().to_owned();
            if owned_target(&description, service) && !out.iter().any(|(k, _)| *k == key) {
                out.push((key, description));
            }
        }
    }
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}

/// Descriptions des clés Zanryo du trousseau.
#[cfg(not(windows))]
#[allow(dead_code)]
pub fn credentials(service: &str) -> Result<Vec<String>> {
    Ok(owned_keys(service).into_iter().map(|(_, d)| d).collect())
}

/// Retire les clés du trousseau propres à Zanryo. Une clé invalidée quitte tous les trousseaux
/// d’un coup (session et persistant). Rend le nombre de clés supprimées.
#[cfg(not(windows))]
pub fn remove_credentials(service: &str) -> Result<usize> {
    use linux_keyutils::KeyError;
    let mut removed = 0;
    for _ in 0..4 {
        let keys = owned_keys(service);
        if keys.is_empty() {
            return Ok(removed);
        }
        for (key, description) in keys {
            match key.invalidate() {
                Ok(()) => removed += 1,
                Err(KeyError::KeyDoesNotExist | KeyError::KeyRevoked | KeyError::KeyExpired) => (),
                Err(e) => anyhow::bail!(
                    "{}",
                    trf!(
                        "Suppression d'une clé du trousseau Linux impossible ({}) : {:?}",
                        "Cannot delete a key from the Linux keyring ({}): {:?}",
                        description,
                        e
                    )
                ),
            }
        }
        std::thread::sleep(Duration::from_millis(60));
    }
    anyhow::bail!(
        "{}",
        tr(
            "Des clés Zanryo restent dans le trousseau Linux ; réessayez.",
            "Some Zanryo keys remain in the Linux keyring; try again.",
        )
    )
}

/// Efface, dans `dir`, les fichiers et dossiers que Zanryo y crée. Rend les entrées inconnues,
/// laissées en place. `files` : noms exacts ; `prefixes` : fichiers temporaires ou bases annexes ;
/// `dirs` : dossiers entiers à Zanryo.
fn remove_entries(dir: &Path, files: &[&str], prefixes: &[&str], dirs: &[&str]) -> Result<Vec<PathBuf>> {
    safe_path(dir)?;
    let meta = match fs::symlink_metadata(dir) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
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
    let mut unknown = vec![];
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let kind = entry.file_type()?;
        if is_link(&fs::symlink_metadata(&path)?) {
            // Un lien ne vient pas de Zanryo : on ne le suit pas, on ne l’efface pas.
            unknown.push(path);
        } else if kind.is_file()
            && (files.contains(&name.as_str()) || prefixes.iter().any(|p| name.starts_with(p)))
        {
            retry(|| fs::remove_file(&path)).with_context(|| {
                trf!(
                    "Impossible de supprimer {}",
                    "Cannot delete {}",
                    path.display()
                )
            })?;
        } else if kind.is_dir() && dirs.contains(&name.as_str()) {
            // `remove_dir_all` ne suit ni les jonctions ni les liens : il retire le lien, pas sa cible.
            retry(|| fs::remove_dir_all(&path)).with_context(|| {
                trf!(
                    "Impossible de supprimer {}. Fermez Zanryo et réessayez.",
                    "Cannot delete {}. Close Zanryo and try again.",
                    path.display()
                )
            })?;
        } else {
            unknown.push(path);
        }
    }
    Ok(unknown)
}

/// Comme [`remove_entries`], puis le dossier lui-même s’il ne reste rien d’inconnu.
fn remove_known(
    dir: &Path,
    files: &[&str],
    prefixes: &[&str],
    dirs: &[&str],
    kept: &mut Kept,
) -> Result<()> {
    kept.0.extend(remove_entries(dir, files, prefixes, dirs)?);
    match fs::remove_dir(dir) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        // Non vide : il reste des éléments inconnus, déjà listés.
        Err(_) if !kept.0.is_empty() => Ok(()),
        Err(e) => Err(e).with_context(|| {
            trf!(
                "Impossible de supprimer {}",
                "Cannot delete {}",
                dir.display()
            )
        }),
    }
}

/// Le profil du moteur web se libère un peu après la fermeture de Zanryo : quelques essais espacés.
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

/// Ce que WebKitGTK range dans le dossier de données de Zanryo (Tauri y fixe ses dossiers de
/// données et de cache). Tout autre nom reste en place et est signalé.
#[cfg(not(windows))]
const WEBKIT_DIRS: &[&str] = &[
    "CacheStorage",
    "WebKitCache",
    "databases",
    "deviceidhashsalts",
    "indexeddb",
    "itp",
    "localstorage",
    "mediakeys",
    "offlinestorage",
    "serviceworkers",
    "storage",
];
/// Bases SQLite de WebKitGTK et de wry, avec leurs journaux (`-journal`, `-wal`, `-shm`).
#[cfg(not(windows))]
const WEBKIT_FILES: &[&str] = &["cookies", "hsts-storage.sqlite"];

/// Les trois parties des données locales, dans l’ordre où elles sont effacées.
pub fn steps() -> [&'static str; 3] {
    #[cfg(windows)]
    let vault = tr(
        "Clés enregistrées dans le coffre Windows",
        "Keys saved in the Windows credential vault",
    );
    #[cfg(not(windows))]
    let vault = tr(
        "Clés enregistrées dans le trousseau Linux",
        "Keys saved in the Linux keyring",
    );
    [
        vault,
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
    let mut kept = Kept::default();
    step(0);
    remove_credentials(&paths.service)?;
    step(1);
    #[cfg(windows)]
    remove_known(&paths.local, &[], &[], &["EBWebView"], &mut kept)?;
    // Même dossier que les données : ce qui reste est trié à l’étape suivante.
    #[cfg(not(windows))]
    remove_entries(&paths.local, &[], WEBKIT_FILES, WEBKIT_DIRS)?;
    step(2);
    remove_known(
        &paths.roaming,
        &["zanryo-v1.json"],
        &[".tmp"],
        &[],
        &mut kept,
    )?;
    Ok(kept)
}

#[cfg(all(test, windows))]
pub mod tests {
    use super::*;
    use windows_sys::Win32::Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredWriteW,
    };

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
        fs::write(paths.roaming.join(".tmpA1b2C3"), b"partial").unwrap();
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
    fn removes_data_credentials_and_keeps_the_unknown() {
        let d = tempfile::Builder::new()
            .prefix("zanryo data é ")
            .tempdir()
            .unwrap();
        let paths = isolated(&d);
        fill(&paths);
        // Inconnus : un fichier, une entrée du coffre qui n’a pas la forme d’un emplacement Zanryo,
        // et un dossier voisin (la session d’une CLI, par exemple).
        fs::write(paths.roaming.join("notes.txt"), b"mine").unwrap();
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
        assert!(!paths.roaming.join(".tmpA1b2C3").exists());
        assert_eq!(kept.0, [paths.roaming.join("notes.txt")]);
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
        let d = tempfile::tempdir().unwrap();
        let paths = isolated(&d);
        fill(&paths);
        let name: Vec<u16> = paths.mutex.encode_utf16().chain(Some(0)).collect();
        let mutex = unsafe { CreateMutexW(std::ptr::null(), 1, name.as_ptr()) };
        assert!(!mutex.is_null());
        assert!(app_running(&paths.mutex));
        assert!(remove(&paths, &mut |_| ()).is_err());
        assert!(paths.roaming.join("zanryo-v1.json").exists());
        assert_eq!(credentials(&paths.service).unwrap().len(), 2);
        unsafe { CloseHandle(mutex) };
        assert!(!app_running(&paths.mutex));
        remove(&paths, &mut |_| ()).unwrap();
        assert!(credentials(&paths.service).unwrap().is_empty());
    }

    #[test]
    fn never_follows_a_junction() {
        let d = tempfile::tempdir().unwrap();
        let paths = isolated(&d);
        fill(&paths);
        let outside = d.path().join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("precious.txt"), b"keep").unwrap();
        // Jonction au nom d’un dossier que Zanryo efface : elle est laissée telle quelle.
        let junction = paths.local.join("Linked");
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&junction)
            .arg(&outside)
            .output()
            .unwrap();
        assert!(status.status.success());
        let kept = remove(&paths, &mut |_| ()).unwrap();
        assert!(kept.0.contains(&junction));
        assert_eq!(fs::read(outside.join("precious.txt")).unwrap(), b"keep");
        fs::remove_dir(&junction).unwrap();
    }
}

/// Tests Linux : trousseau de la session (service de test unique) et bus D-Bus de session.
/// En CI, ils tournent sous `dbus-run-session`.
#[cfg(all(test, not(windows)))]
pub mod tests {
    use super::*;

    pub fn isolated(d: &tempfile::TempDir) -> DataPaths {
        let name = d
            .path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .replace(|c: char| !c.is_ascii_alphanumeric(), "");
        let dir = d.path().join("data/fr.kyaemma.zanryo");
        DataPaths {
            roaming: dir.clone(),
            local: dir,
            service: format!("zanryo-installer-test-{name}"),
            mutex: format!("zanryo-installer-test-{name}.SingleInstance"),
        }
    }

    /// Comme le crate keyring : clé dans le trousseau de session.
    pub fn write_credential(description: &str) {
        use linux_keyutils::{KeyRing, KeyRingIdentifier};
        KeyRing::from_special_id(KeyRingIdentifier::Session, false)
            .unwrap()
            .add_key(description, b"secret")
            .unwrap();
    }

    pub fn fill(paths: &DataPaths) {
        fs::create_dir_all(paths.local.join("localstorage")).unwrap();
        fs::write(paths.local.join("localstorage/zanryo.localstorage"), b"prefs").unwrap();
        fs::create_dir_all(paths.local.join("WebKitCache/Version 16")).unwrap();
        fs::write(paths.local.join("hsts-storage.sqlite"), b"db").unwrap();
        fs::write(paths.local.join("hsts-storage.sqlite-journal"), b"db").unwrap();
        fs::write(paths.local.join("cookies"), b"db").unwrap();
        fs::write(paths.roaming.join("zanryo-v1.json"), b"{}").unwrap();
        fs::write(paths.roaming.join(".tmpA1b2C3"), b"partial").unwrap();
        write_credential(&format!(
            "keyring-rs:0123456789abcdef0123456789abcdef@{}",
            paths.service
        ));
        write_credential(&format!(
            "keyring-rs:fedcba9876543210fedcba9876543210@{}",
            paths.service
        ));
    }

    /// Lecture seule du vrai trousseau : `cargo test -- --ignored real_vault_read_only`.
    #[test]
    #[ignore]
    fn real_vault_read_only() {
        let found = credentials(IDENTIFIER).unwrap();
        eprintln!("{} clé(s) Zanryo dans le trousseau de cet utilisateur", found.len());
    }

    #[test]
    fn owned_targets_only() {
        let s = "fr.kyaemma.zanryo";
        assert!(owned_target("keyring-rs:0123456789abcdef0123456789abcdef@fr.kyaemma.zanryo", s));
        for other in [
            "keyring-rs:0123456789ABCDEF0123456789ABCDEF@fr.kyaemma.zanryo",
            "keyring-rs:hub@fr.kyaemma.zanryo",
            "keyring-rs:0123456789abcdef0123456789abcdef@fr.kyaemma.zanryo.evil",
            "keyring-rs:0123456789abcdef0123456789abcdef.fr.kyaemma.zanryo",
            "0123456789abcdef0123456789abcdef@fr.kyaemma.zanryo",
            "keyring-rs:codex@fr.kyaemma.zanryo",
            "fr.kyaemma.zanryo",
        ] {
            assert!(!owned_target(other, s), "{other}");
        }
    }

    #[test]
    fn removes_data_credentials_and_keeps_the_unknown() {
        let d = tempfile::Builder::new().prefix("zanryo data é ").tempdir().unwrap();
        let paths = isolated(&d);
        fill(&paths);
        fs::write(paths.roaming.join("notes.txt"), b"mine").unwrap();
        let foreign = format!("keyring-rs:not-a-slot@{}", paths.service);
        write_credential(&foreign);
        let cli = d.path().join("home/.codex/auth.json");
        fs::create_dir_all(cli.parent().unwrap()).unwrap();
        fs::write(&cli, b"session").unwrap();
        assert_eq!(credentials(&paths.service).unwrap().len(), 2);

        let mut seen = vec![];
        let kept = remove(&paths, &mut |i| seen.push(i)).unwrap();
        assert_eq!(seen, [0, 1, 2]);
        assert!(credentials(&paths.service).unwrap().is_empty());
        for gone in ["localstorage", "WebKitCache", "hsts-storage.sqlite", "hsts-storage.sqlite-journal", "cookies", "zanryo-v1.json", ".tmpA1b2C3"] {
            assert!(!paths.local.join(gone).exists(), "{gone}");
        }
        assert_eq!(kept.0, [paths.roaming.join("notes.txt")]);
        assert_eq!(fs::read(paths.roaming.join("notes.txt")).unwrap(), b"mine");
        assert_eq!(fs::read(&cli).unwrap(), b"session");

        // Rejouable ; la clé étrangère est toujours là.
        remove(&paths, &mut |_| ()).unwrap();
        use linux_keyutils::{KeyRing, KeyRingIdentifier};
        let session = KeyRing::from_special_id(KeyRingIdentifier::Session, false).unwrap();
        let key = session.search(&foreign).expect("clé étrangère conservée");
        key.invalidate().unwrap();
    }

    #[test]
    fn refuses_while_zanryo_runs() {
        let d = tempfile::tempdir().unwrap();
        let paths = isolated(&d);
        fs::create_dir_all(&paths.local).unwrap();
        fill(&paths);
        let bus = zbus::blocking::Connection::session().expect("bus D-Bus de session (dbus-run-session en CI)");
        bus.request_name(paths.mutex.as_str()).unwrap();
        assert!(app_running(&paths.mutex));
        assert!(remove(&paths, &mut |_| ()).is_err());
        assert!(paths.roaming.join("zanryo-v1.json").exists());
        assert_eq!(credentials(&paths.service).unwrap().len(), 2);
        bus.release_name(paths.mutex.as_str()).unwrap();
        assert!(!app_running(&paths.mutex));
        remove(&paths, &mut |_| ()).unwrap();
        assert!(credentials(&paths.service).unwrap().is_empty());
    }

    #[test]
    fn never_follows_a_link() {
        let d = tempfile::tempdir().unwrap();
        let paths = isolated(&d);
        fs::create_dir_all(&paths.local).unwrap();
        fill(&paths);
        let outside = d.path().join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("precious.txt"), b"keep").unwrap();
        // Liens au nom d’un dossier et d’un fichier que Zanryo efface : laissés tels quels.
        let dir_link = paths.local.join("localstorage");
        fs::remove_dir_all(&dir_link).unwrap();
        std::os::unix::fs::symlink(&outside, &dir_link).unwrap();
        let file_link = paths.local.join("cookies");
        fs::remove_file(&file_link).unwrap();
        std::os::unix::fs::symlink(outside.join("precious.txt"), &file_link).unwrap();
        let kept = remove(&paths, &mut |_| ()).unwrap();
        assert!(kept.0.contains(&dir_link) && kept.0.contains(&file_link));
        assert_eq!(fs::read(outside.join("precious.txt")).unwrap(), b"keep");
    }
}
