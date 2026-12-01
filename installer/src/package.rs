//! A closed, versioned payload. No code from the archive runs before its digest is checked.
//! Which payload to install comes from the signed release manifest (`release.rs`).
//! Linux has no release yet: download is unused there, the payload is a local build (`local.rs`).
#![cfg_attr(target_os = "linux", allow(dead_code))]
use crate::lang::tr;
use anyhow::{Context, Result, bail, ensure};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{Read, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

/// Exécutable de Zanryo Desktop, son icône, et la copie de l’installeur posée à côté.
#[cfg(windows)]
mod names {
    pub const APP: &str = "app.exe";
    pub const ICON: &str = "icon.ico";
    pub const UNINSTALLER: &str = "uninstall.exe";
    /// Suffixe du paquet publié : `Zanryo-<version>-<suffixe>.zip`.
    pub const TARGET: &str = "windows-x64";
    /// Début de tout exécutable valide (PE).
    pub const MAGIC: &[u8] = b"MZ";
}
#[cfg(not(windows))]
mod names {
    pub const APP: &str = "app";
    pub const ICON: &str = "icon.png";
    pub const UNINSTALLER: &str = "uninstall";
    pub const TARGET: &str = "linux-x64";
    /// Début de tout exécutable valide (ELF).
    pub const MAGIC: &[u8] = b"\x7fELF";
}
pub use names::*;

pub const PAYLOAD: &[&str] = &[
    APP,
    ICON,
    "LICENSE",
    "THIRD_PARTY_NOTICES.md",
    "SOURCE.txt",
    "DEPENDENCY_LICENSES.txt",
];
pub const INSTALLED: &[&str] = &[
    APP,
    ICON,
    "LICENSE",
    "THIRD_PARTY_NOTICES.md",
    "SOURCE.txt",
    "DEPENDENCY_LICENSES.txt",
    UNINSTALLER,
    "install.json",
];
const MAX_SIZE: u64 = 512 * 1024 * 1024;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Package {
    pub version: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
}
impl Package {
    /// Contrôle le paquet annoncé : version semver stricte, adresse officielle déduite de la
    /// version, empreinte et taille plausibles. Rend la version.
    pub fn validate(&self) -> Result<Version> {
        let version = Version::parse(&self.version)
            .ok()
            .filter(|v| v.build.is_empty() && v.to_string() == self.version)
            .context(tr("Version Desktop invalide", "Invalid Desktop version"))?;
        let url = format!(
            "https://github.com/kyaemma/Zanryo/releases/download/v{0}/Zanryo-{0}-{TARGET}.zip",
            self.version
        );
        ensure!(self.url == url, "{}", tr("URL du paquet non officielle", "Unofficial package URL"));
        ensure!(
            self.sha256.len() == 64 && self.sha256.bytes().all(|b| b.is_ascii_hexdigit()),
            "{}",
            tr("Empreinte invalide", "Invalid checksum")
        );
        ensure!(
            self.size > 0 && self.size <= MAX_SIZE,
            "{}",
            tr("Taille du paquet invalide", "Invalid package size")
        );
        Ok(version)
    }
    /// Nom du fichier publié, dernier segment de l'adresse.
    pub fn file_name(&self) -> &str {
        self.url.rsplit('/').next().unwrap_or_default()
    }
}
pub fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    ensure!(
        !cancel.load(Ordering::Relaxed),
        "{}",
        tr("Installation annulée ; vous pouvez réessayer.", "Installation cancelled; you can try again.")
    );
    Ok(())
}
pub fn download(
    p: &Package,
    target: &Path,
    cancel: &AtomicBool,
    progress: &mut impl FnMut(u64, u64),
) -> Result<()> {
    p.validate()?;
    // Build de qualification : le paquet vient du dossier local du manifeste, toujours vérifié
    // ensuite contre l’empreinte signée. Jamais compilé dans une distribution.
    #[cfg(feature = "qualification")]
    {
        let bytes = fs::read(Path::new(env!("ZANRYO_QUALIFY_DIR")).join(p.file_name()))?;
        ensure!(bytes.len() as u64 == p.size, "{}", tr("Taille du paquet invalide", "Invalid package size"));
        for (i, chunk) in bytes.chunks(256 * 1024).enumerate() {
            check_cancel(cancel)?;
            std::thread::sleep(Duration::from_millis(40));
            progress(((i * 256 * 1024 + chunk.len()) as u64).min(p.size), p.size);
        }
        fs::write(target, &bytes)?;
        return Ok(());
    }
    #[allow(unreachable_code)]
    // Cancellation drops the HTTP future even while DNS, headers or a body read stalls.
    tokio::runtime::Builder::new_current_thread().enable_all().build()?.block_on(async {
        let transfer = async {
            let client = reqwest::Client::builder().https_only(true)
                .connect_timeout(Duration::from_secs(15)).timeout(Duration::from_secs(600)).build()?;
            let mut response = client.get(&p.url).send().await?.error_for_status()
                .context(tr("Paquet indisponible : une release en brouillon n'est pas téléchargeable publiquement", "Package unavailable: a draft release cannot be downloaded publicly"))?;
            let mut file = File::create(target)?;
            let mut sink = DownloadSink { writer: &mut file, received: 0, size: p.size };
            while let Some(chunk) = response.chunk().await? {
                sink.push(&chunk)?;
                progress(sink.received, p.size);
            }
            sink.finish()?;
            file.sync_all()?;
            Ok(())
        };
        wait_transfer(transfer, cancel).await
    })
}
async fn wait_transfer(
    transfer: impl std::future::Future<Output = Result<()>>,
    cancel: &AtomicBool,
) -> Result<()> {
    check_cancel(cancel)?;
    tokio::pin!(transfer);
    loop {
        tokio::select! {
            result = &mut transfer => return result,
            _ = tokio::time::sleep(Duration::from_millis(100)) => check_cancel(cancel)?,
        }
    }
}
struct DownloadSink<W> {
    writer: W,
    received: u64,
    size: u64,
}
impl<W: Write> DownloadSink<W> {
    fn push(&mut self, chunk: &[u8]) -> Result<()> {
        self.received += chunk.len() as u64;
        ensure!(self.received <= self.size, "{}", tr("Téléchargement trop volumineux", "Download too large"));
        self.writer.write_all(chunk)?;
        Ok(())
    }
    fn finish(self) -> Result<()> {
        ensure!(
            self.received == self.size,
            "{}",
            tr("Téléchargement interrompu ou incomplet", "Download interrupted or incomplete")
        );
        Ok(())
    }
}

pub fn verify_extract(p: &Package, archive: &Path, dest: &Path, cancel: &AtomicBool) -> Result<()> {
    let mut file = File::open(archive)?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 65536];
    loop {
        check_cancel(cancel)?;
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    ensure!(
        format!("{:x}", hash.finalize()).eq_ignore_ascii_case(&p.sha256),
        "{}",
        tr("Empreinte SHA-256 incorrecte", "SHA-256 checksum mismatch")
    );
    let mut zip = zip::ZipArchive::new(File::open(archive)?)?;
    ensure!(zip.len() == PAYLOAD.len(), "{}", tr("Contenu du paquet inattendu", "Unexpected package contents"));
    let mut seen = HashSet::new();
    let mut total: u64 = 0;
    for i in 0..zip.len() {
        check_cancel(cancel)?;
        let mut entry = zip.by_index(i)?;
        let name = entry.name().to_owned();
        ensure!(
            PAYLOAD.contains(&name.as_str()) && seen.insert(name.clone()),
            "{}",
            trf!("Fichier inattendu ou chemin dangereux : {}", "Unexpected file or unsafe path: {}", name)
        );
        ensure!(
            !entry.is_dir() && !entry.is_symlink(),
            "{}",
            tr("Type de fichier interdit", "Forbidden file type")
        );
        total = total.checked_add(entry.size()).context(tr("Taille invalide", "Invalid size"))?;
        ensure!(total <= MAX_SIZE, "{}", tr("Archive trop volumineuse", "Archive too large"));
        let mut output = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dest.join(&name))?;
        let expected = entry.size();
        let mut written = 0u64;
        let mut buffer = [0u8; 65536];
        loop {
            check_cancel(cancel)?;
            let n = entry.read(&mut buffer)?; // also checks ZIP CRC at EOF
            if n == 0 {
                break;
            }
            written += n as u64;
            ensure!(written <= expected, "{}", tr("Taille extraite incohérente", "Inconsistent extracted size"));
            output.write_all(&buffer[..n])?;
        }
        ensure!(written == expected, "{}", tr("Fichier extrait incomplet", "Incomplete extracted file"));
        output.sync_all()?;
    }
    let mut magic = vec![0; MAGIC.len()];
    File::open(dest.join(APP))?.read_exact(&mut magic)?;
    ensure!(magic == MAGIC, "{}", tr("Exécutable Desktop invalide", "Invalid Desktop executable"));
    // Une archive ZIP ne garde pas le bit d’exécution : il est posé ici, sur l’exécutable seul.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for name in PAYLOAD {
            let mode = if *name == APP { 0o755 } else { 0o644 };
            fs::set_permissions(dest.join(name), fs::Permissions::from_mode(mode))?;
        }
    }
    Ok(())
}
/// Lien symbolique, ou, sous Windows, tout point de réanalyse (jonction comprise).
pub fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}
/// Refuse junctions/symlinks in every existing ancestor, including the install root.
pub fn safe_path(path: &Path) -> Result<()> {
    for ancestor in path.ancestors() {
        if let Ok(meta) = fs::symlink_metadata(ancestor) {
            ensure!(
                !is_link(&meta),
                "{}",
                trf!("Lien ou jonction interdit : {}", "Links and junctions are not allowed: {}", ancestor.display())
            );
        }
    }
    Ok(())
}
/// `install.json`, dans le dossier du programme.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Receipt {
    /// Version de Zanryo Desktop installée (`version` dans les reçus d’avant le manifeste signé).
    #[serde(rename = "desktop_version", alias = "version")]
    pub desktop: String,
    /// Version de l’installeur qui l’a posée, copié à côté en `uninstall.exe` (`uninstall` sous Linux).
    #[serde(rename = "installer_version", default)]
    pub installer: String,
    /// Rang du manifeste signé utilisé : un manifeste plus ancien est ensuite refusé.
    #[serde(default)]
    pub serial: u64,
    pub startup: bool,
}
impl Receipt {
    pub fn new(desktop: &str, serial: u64, startup: bool) -> Self {
        Self { desktop: desktop.into(), installer: env!("CARGO_PKG_VERSION").into(), serial, startup }
    }
}
pub fn owned_root(root: &Path) -> Result<Option<Receipt>> {
    safe_path(root)?;
    if !root.exists() {
        return Ok(None);
    }
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        ensure!(
            INSTALLED.iter().any(|n| entry.file_name() == *n),
            "{}",
            tr("Le dossier contient des fichiers non gérés ; aucune suppression effectuée", "The folder contains files Zanryo does not manage; nothing was deleted")
        );
        safe_path(&entry.path())?;
        ensure!(entry.file_type()?.is_file(), "{}", tr("Dossier inattendu", "Unexpected folder"));
    }
    Ok(Some(
        serde_json::from_slice(&fs::read(root.join("install.json"))?)
            .context(tr("Installation non reconnue ; dossier conservé", "Unrecognised installation; folder kept"))?,
    ))
}
/// Filesystem transaction, kept separate from user data and Windows integration.
/// On failure, restore the previous tree. The caller restores shortcuts/registration too.
pub fn replace(
    root: &Path,
    stage: &Path,
    backup: &Path,
    cancel: &AtomicBool,
    integrate: impl FnOnce() -> Result<()>,
) -> Result<()> {
    check_cancel(cancel)?;
    let existed = owned_root(root)?.is_some();
    if existed {
        fs::rename(root, backup).context(tr("Fermez Zanryo depuis la zone de notification avant de réessayer", "Quit Zanryo from the notification area before trying again"))?;
    }
    if let Err(e) = fs::rename(stage, root) {
        if existed {
            fs::rename(backup, root).context(tr("Restauration du dossier précédent impossible", "Cannot restore the previous folder"))?;
        }
        return Err(e.into());
    }
    let result = check_cancel(cancel)
        .and_then(|_| integrate())
        .and_then(|_| check_cancel(cancel));
    if let Err(e) = result {
        // Only our newly staged, validated files can be here. Never delete an arbitrary tree.
        remove_owned_files(root)?;
        if existed {
            fs::rename(backup, root).context(tr("Restauration du dossier précédent impossible", "Cannot restore the previous folder"))?;
        }
        return Err(e);
    }
    Ok(())
}
pub fn remove_owned_files(root: &Path) -> Result<()> {
    owned_root(root)?.context(tr("Installation absente", "Not installed"))?;
    // Delete the receipt last, retaining a recognisable installation on partial failure.
    for name in INSTALLED {
        let path = root.join(name);
        match fs::remove_file(&path) {
            Ok(()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => bail!(
                "{}",
                trf!("Impossible de supprimer {} : {}. Fermez Zanryo et réessayez.", "Cannot delete {}: {}. Close Zanryo and try again.", path.display(), e)
            ),
        }
    }
    fs::remove_dir(root)?;
    Ok(())
}

/// Désinstallation tolérante : retire les fichiers du programme que l’installeur pose, en laissant
/// `uninstall.exe` et `install.json` pour la fin (l’entrée des Paramètres Windows, ou l’action
/// « Gérer Zanryo » du menu sous Linux, reste utilisable tant qu’ils sont là). Un reçu absent ou un fichier inconnu ne bloque plus la désinstallation :
/// les noms connus partent, le reste est gardé et rendu à l’appelant.
pub fn remove_program_files(root: &Path, kept: &mut Vec<std::path::PathBuf>) -> Result<()> {
    safe_path(root)?;
    if !root.exists() {
        return Ok(());
    }
    ensure!(fs::symlink_metadata(root)?.is_dir(), "{}", tr("Dossier d'installation invalide", "Invalid installation folder"));
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();
        let known = INSTALLED.iter().any(|n| entry.file_name() == *n);
        if !known || !plain_file(&path)? {
            kept.push(path);
            continue;
        }
        if entry.file_name() == UNINSTALLER || entry.file_name() == "install.json" {
            continue;
        }
        fs::remove_file(&path).with_context(|| {
            trf!("Impossible de supprimer {}. Fermez Zanryo et réessayez.", "Cannot delete {}. Close Zanryo and try again.", path.display())
        })?;
    }
    Ok(())
}
/// Dernière étape : le programme de désinstallation et le reçu, puis le dossier s’il est vide.
pub fn finish_program_removal(root: &Path) -> Result<()> {
    if !root.exists() {
        return Ok(());
    }
    for name in [UNINSTALLER, "install.json"] {
        let path = root.join(name);
        if path.exists() && plain_file(&path)? {
            fs::remove_file(&path).with_context(|| trf!("Impossible de supprimer {}", "Cannot delete {}", path.display()))?;
        }
    }
    // Un élément inconnu, déjà signalé, garde le dossier ; sinon il part.
    if fs::read_dir(root)?.next().is_none() {
        fs::remove_dir(root).with_context(|| trf!("Impossible de supprimer {}", "Cannot delete {}", root.display()))?;
    }
    Ok(())
}
fn plain_file(path: &Path) -> Result<bool> {
    let meta = fs::symlink_metadata(path)?;
    Ok(meta.is_file() && !is_link(&meta))
}
/// Restes d’une installation interrompue (`.zanryo-stage-*` à côté du dossier du programme) :
/// effacés seulement s’ils ont exactement la forme que l’installeur leur donne.
pub fn remove_stage_leftovers(parent: &Path, kept: &mut Vec<std::path::PathBuf>) -> Result<()> {
    safe_path(parent)?;
    let Ok(entries) = fs::read_dir(parent) else {
        return Ok(());
    };
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with(".zanryo-stage-") {
            continue;
        }
        let path = entry.path();
        if stage_shaped(&path)? {
            fs::remove_dir_all(&path).with_context(|| trf!("Impossible de supprimer {}", "Cannot delete {}", path.display()))?;
        } else {
            kept.push(path);
        }
    }
    Ok(())
}
fn stage_shaped(path: &Path) -> Result<bool> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_dir() || is_link(&meta) {
        return Ok(false);
    }
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let name = entry.file_name();
        let ok = if name == "package.zip" {
            plain_file(&entry.path())?
        } else if name == "payload" || name == "previous" {
            let inner = entry.path();
            let m = fs::symlink_metadata(&inner)?;
            m.is_dir()
                && !is_link(&m)
                && fs::read_dir(&inner)?.all(|e| {
                    e.is_ok_and(|e| {
                        INSTALLED.iter().any(|n| e.file_name() == *n) && plain_file(&e.path()).unwrap_or(false)
                    })
                })
        } else {
            false
        };
        if !ok {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    fn fixture(names: &[&str]) -> (tempfile::TempDir, PathBuf, Package) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.zip");
        let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
        for name in names {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(MAGIC).unwrap();
            zip.write_all(b"fixture").unwrap();
        }
        zip.finish().unwrap();
        let bytes = fs::read(&path).unwrap();
        let p = Package {
            version: "0.1.0-beta.2".into(),
            url: format!("https://github.com/kyaemma/Zanryo/releases/download/v0.1.0-beta.2/Zanryo-0.1.0-beta.2-{TARGET}.zip"),
            sha256: format!("{:x}", Sha256::digest(&bytes)),
            size: bytes.len() as u64,
        };
        (dir, path, p)
    }
    #[test]
    fn archive_and_digest() {
        let (d, path, mut p) = fixture(PAYLOAD);
        let out = d.path().join("out");
        fs::create_dir(&out).unwrap();
        verify_extract(&p, &path, &out, &AtomicBool::new(false)).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(out.join(APP)).unwrap().permissions().mode() & 0o777, 0o755);
            assert_eq!(fs::metadata(out.join("LICENSE")).unwrap().permissions().mode() & 0o777, 0o644);
        }
        p.sha256 = "0".repeat(64);
        assert!(verify_extract(&p, &path, &out, &AtomicBool::new(false)).is_err());
        fs::write(&path, b"corrupt").unwrap();
        p.sha256 = format!("{:x}", Sha256::digest(b"corrupt"));
        assert!(verify_extract(&p, &path, &out, &AtomicBool::new(false)).is_err());
    }
    #[test]
    fn rejects_paths_and_unexpected_files() {
        for bad in [
            format!("../{APP}"),
            format!("C:/{APP}"),
            format!("/{APP}"),
            format!("nested/{APP}"),
            APP.to_uppercase(),
            "surprise.dll".into(),
        ] {
            let (d, path, p) = fixture(&[
                bad.as_str(),
                ICON,
                "LICENSE",
                "THIRD_PARTY_NOTICES.md",
                "SOURCE.txt",
                "DEPENDENCY_LICENSES.txt",
            ]);
            let out = d.path().join("out");
            fs::create_dir(&out).unwrap();
            assert!(verify_extract(&p, &path, &out, &AtomicBool::new(false)).is_err());
        }
    }
    #[test]
    fn interrupted_oversized_and_cancelled_download() {
        let mut partial = DownloadSink {
            writer: Vec::new(),
            received: 0,
            size: 4,
        };
        partial.push(b"abc").unwrap();
        assert!(partial.finish().is_err());
        let mut excess = DownloadSink {
            writer: Vec::new(),
            received: 0,
            size: 2,
        };
        assert!(excess.push(b"abc").is_err());
        let mut valid = DownloadSink {
            writer: Vec::new(),
            received: 0,
            size: 3,
        };
        valid.push(b"abc").unwrap();
        valid.finish().unwrap();
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let c = cancel.clone();
        let thread = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            c.store(true, Ordering::Relaxed);
        });
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        assert!(
            rt.block_on(wait_transfer(std::future::pending(), &cancel))
                .is_err()
        );
        thread.join().unwrap();
        let mut failed = DownloadSink {
            writer: std::io::Cursor::new(&mut [0u8; 0][..]),
            received: 0,
            size: 3,
        };
        assert!(failed.push(b"abc").is_err());
    }

    fn tree(path: &Path, data: &[u8]) {
        fs::create_dir(path).unwrap();
        fs::write(path.join(APP), data).unwrap();
        fs::write(
            path.join("install.json"),
            br#"{"version":"test","startup":false}"#,
        )
        .unwrap();
    }
    #[test]
    fn reinstall_rollback_cancel_and_data_preservation() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("app");
        let stage = d.path().join("stage");
        let backup = d.path().join("backup");
        let personal = d.path().join("user-data.json");
        fs::write(&personal, b"personal").unwrap();
        tree(&root, b"old");
        tree(&stage, b"new");
        assert!(
            replace(&root, &stage, &backup, &AtomicBool::new(false), || bail!(
                "integration failed"
            ))
            .is_err()
        );
        assert_eq!(fs::read(root.join(APP)).unwrap(), b"old");
        tree(&stage, b"new");
        let cancel = AtomicBool::new(false);
        assert!(
            replace(&root, &stage, &backup, &cancel, || {
                cancel.store(true, Ordering::Relaxed);
                Ok(())
            })
            .is_err()
        );
        assert_eq!(fs::read(root.join(APP)).unwrap(), b"old");
        tree(&stage, b"new");
        replace(&root, &stage, &backup, &AtomicBool::new(false), || Ok(())).unwrap();
        assert_eq!(fs::read(root.join(APP)).unwrap(), b"new");
        remove_owned_files(&root).unwrap();
        assert_eq!(fs::read(personal).unwrap(), b"personal");
    }
    #[test]
    fn tolerant_removal_keeps_unknown_files_and_resumes() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("app");
        tree(&root, b"old");
        fs::write(root.join(UNINSTALLER), MAGIC).unwrap();
        fs::write(root.join("private.json"), b"keep").unwrap();
        let mut kept = vec![];
        remove_program_files(&root, &mut kept).unwrap();
        assert!(!root.join(APP).exists());
        // Gardés pour la fin : la désinstallation reste relançable depuis le système.
        assert!(root.join(UNINSTALLER).exists() && root.join("install.json").exists());
        finish_program_removal(&root).unwrap();
        assert_eq!(kept, [root.join("private.json")]);
        assert_eq!(fs::read(root.join("private.json")).unwrap(), b"keep");
        assert!(!root.join(UNINSTALLER).exists());
        // Reçu absent, reste partiel : on reprend sans erreur, puis le dossier vide part.
        fs::remove_file(root.join("private.json")).unwrap();
        fs::write(root.join(ICON), b"ico").unwrap();
        let mut kept = vec![];
        remove_program_files(&root, &mut kept).unwrap();
        finish_program_removal(&root).unwrap();
        assert!(!root.exists());
        // Déjà désinstallé : rien à faire, aucune erreur.
        remove_program_files(&root, &mut kept).unwrap();
        finish_program_removal(&root).unwrap();
    }
    #[test]
    fn stage_leftovers_only_when_recognised() {
        let d = tempfile::tempdir().unwrap();
        let ours = d.path().join(".zanryo-stage-abc");
        fs::create_dir_all(ours.join("payload")).unwrap();
        fs::create_dir_all(ours.join("previous")).unwrap();
        fs::write(ours.join("package.zip"), b"zip").unwrap();
        fs::write(ours.join("payload").join(APP), MAGIC).unwrap();
        fs::write(ours.join("previous/install.json"), b"{}").unwrap();
        let odd = d.path().join(".zanryo-stage-odd");
        fs::create_dir_all(odd.join("payload")).unwrap();
        fs::write(odd.join("payload/notes.txt"), b"mine").unwrap();
        let other = d.path().join("SomeApp");
        fs::create_dir(&other).unwrap();
        let mut kept = vec![];
        remove_stage_leftovers(d.path(), &mut kept).unwrap();
        assert!(!ours.exists());
        assert_eq!(kept, [odd.clone()]);
        assert!(odd.join("payload/notes.txt").exists() && other.exists());
    }
    #[test]
    fn receipts_from_before_the_signed_manifest_still_read() {
        let old: Receipt = serde_json::from_str(r#"{"version":"0.1.0-beta.1","startup":true}"#).unwrap();
        assert_eq!((old.desktop.as_str(), old.installer.as_str(), old.serial, old.startup), ("0.1.0-beta.1", "", 0, true));
        let new = serde_json::to_value(Receipt::new("0.1.0-beta.2", 7, false)).unwrap();
        assert_eq!(new["desktop_version"], "0.1.0-beta.2");
        assert_eq!(new["installer_version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(new["serial"], 7);
    }
    #[test]
    fn unknown_installation_is_never_deleted() {
        let d = tempfile::tempdir().unwrap();
        tree(&d.path().join("app"), b"old");
        fs::write(d.path().join("app/private.json"), b"keep").unwrap();
        assert!(remove_owned_files(&d.path().join("app")).is_err());
        assert!(d.path().join("app/private.json").exists());
    }
}
