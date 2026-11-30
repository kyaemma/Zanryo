//! A closed, versioned payload. No code from the archive runs before its digest is checked.
use anyhow::{Context, Result, bail, ensure};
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

pub const PAYLOAD: &[&str] = &[
    "app.exe",
    "icon.ico",
    "LICENSE",
    "THIRD_PARTY_NOTICES.md",
    "SOURCE.txt",
    "DEPENDENCY_LICENSES.txt",
];
pub const INSTALLED: &[&str] = &[
    "app.exe",
    "icon.ico",
    "LICENSE",
    "THIRD_PARTY_NOTICES.md",
    "SOURCE.txt",
    "DEPENDENCY_LICENSES.txt",
    "uninstall.exe",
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
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.version == env!("CARGO_PKG_VERSION"),
            "Version du paquet incompatible"
        );
        let url = format!(
            "https://github.com/kyaemma/Zanryo/releases/download/v{0}/Zanryo-{0}-windows-x64.zip",
            self.version
        );
        ensure!(self.url == url, "URL du paquet non officielle");
        ensure!(
            self.sha256.len() == 64 && self.sha256.bytes().all(|b| b.is_ascii_hexdigit()),
            "Empreinte invalide"
        );
        ensure!(
            self.size > 0 && self.size <= MAX_SIZE,
            "Taille du paquet invalide"
        );
        Ok(())
    }
}
pub fn embedded() -> Result<Package> {
    let p: Option<Package> =
        serde_json::from_str(include_str!(concat!(env!("OUT_DIR"), "/package.json")))?;
    let p = p.context("Build de développement : aucun paquet officiel associé. Construire via le script de distribution.")?;
    p.validate()?;
    Ok(p)
}
pub fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    ensure!(
        !cancel.load(Ordering::Relaxed),
        "Installation annulée ; vous pouvez réessayer."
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
    // Cancellation drops the HTTP future even while DNS, headers or a body read stalls.
    tokio::runtime::Builder::new_current_thread().enable_all().build()?.block_on(async {
        let transfer = async {
            let client = reqwest::Client::builder().https_only(true)
                .connect_timeout(Duration::from_secs(15)).timeout(Duration::from_secs(600)).build()?;
            let mut response = client.get(&p.url).send().await?.error_for_status()
                .context("Paquet indisponible : une release en brouillon n'est pas téléchargeable publiquement")?;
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
        ensure!(self.received <= self.size, "Téléchargement trop volumineux");
        self.writer.write_all(chunk)?;
        Ok(())
    }
    fn finish(self) -> Result<()> {
        ensure!(
            self.received == self.size,
            "Téléchargement interrompu ou incomplet"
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
        "Empreinte SHA-256 incorrecte"
    );
    let mut zip = zip::ZipArchive::new(File::open(archive)?)?;
    ensure!(zip.len() == PAYLOAD.len(), "Contenu du paquet inattendu");
    let mut seen = HashSet::new();
    let mut total: u64 = 0;
    for i in 0..zip.len() {
        check_cancel(cancel)?;
        let mut entry = zip.by_index(i)?;
        let name = entry.name().to_owned();
        ensure!(
            PAYLOAD.contains(&name.as_str()) && seen.insert(name.clone()),
            "Fichier inattendu ou chemin dangereux : {name}"
        );
        ensure!(
            !entry.is_dir() && !entry.is_symlink(),
            "Type de fichier interdit"
        );
        total = total.checked_add(entry.size()).context("Taille invalide")?;
        ensure!(total <= MAX_SIZE, "Archive trop volumineuse");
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
            ensure!(written <= expected, "Taille extraite incohérente");
            output.write_all(&buffer[..n])?;
        }
        ensure!(written == expected, "Fichier extrait incomplet");
        output.sync_all()?;
    }
    let mut mz = [0; 2];
    File::open(dest.join("app.exe"))?.read_exact(&mut mz)?;
    ensure!(mz == *b"MZ", "Exécutable Desktop invalide");
    Ok(())
}
/// Refuse junctions/symlinks in every existing ancestor, including the install root.
pub fn safe_path(path: &Path) -> Result<()> {
    for ancestor in path.ancestors() {
        if let Ok(meta) = fs::symlink_metadata(ancestor) {
            use std::os::windows::fs::MetadataExt;
            ensure!(
                meta.file_attributes() & 0x400 == 0,
                "Lien ou jonction interdit : {}",
                ancestor.display()
            );
        }
    }
    Ok(())
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Receipt {
    pub version: String,
    pub startup: bool,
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
            "Le dossier contient des fichiers non gérés ; aucune suppression effectuée"
        );
        safe_path(&entry.path())?;
        ensure!(entry.file_type()?.is_file(), "Dossier inattendu");
    }
    Ok(Some(
        serde_json::from_slice(&fs::read(root.join("install.json"))?)
            .context("Installation non reconnue ; dossier conservé")?,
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
        fs::rename(root, backup).context("Fermez Zanryo depuis le tray avant de réessayer")?;
    }
    if let Err(e) = fs::rename(stage, root) {
        if existed {
            fs::rename(backup, root).context("Restauration du dossier précédent impossible")?;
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
            fs::rename(backup, root).context("Restauration du dossier précédent impossible")?;
        }
        return Err(e);
    }
    Ok(())
}
pub fn remove_owned_files(root: &Path) -> Result<()> {
    owned_root(root)?.context("Installation absente")?;
    // Delete the receipt last, retaining a recognisable installation on partial failure.
    for name in INSTALLED {
        let path = root.join(name);
        match fs::remove_file(&path) {
            Ok(()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => bail!(
                "Impossible de supprimer {} : {e}. Fermez Zanryo et réessayez.",
                path.display()
            ),
        }
    }
    fs::remove_dir(root)?;
    Ok(())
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
            zip.write_all(b"MZfixture").unwrap();
        }
        zip.finish().unwrap();
        let bytes = fs::read(&path).unwrap();
        let p = Package {
            version: env!("CARGO_PKG_VERSION").into(),
            url: format!(
                "https://github.com/kyaemma/Zanryo/releases/download/v{0}/Zanryo-{0}-windows-x64.zip",
                env!("CARGO_PKG_VERSION")
            ),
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
        p.sha256 = "0".repeat(64);
        assert!(verify_extract(&p, &path, &out, &AtomicBool::new(false)).is_err());
        fs::write(&path, b"corrupt").unwrap();
        p.sha256 = format!("{:x}", Sha256::digest(b"corrupt"));
        assert!(verify_extract(&p, &path, &out, &AtomicBool::new(false)).is_err());
    }
    #[test]
    fn rejects_paths_and_unexpected_files() {
        for bad in [
            "../app.exe",
            "C:/app.exe",
            "nested/app.exe",
            "APP.exe",
            "surprise.dll",
        ] {
            let (d, path, p) = fixture(&[
                bad,
                "icon.ico",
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
        fs::write(path.join("app.exe"), data).unwrap();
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
        assert_eq!(fs::read(root.join("app.exe")).unwrap(), b"old");
        tree(&stage, b"new");
        let cancel = AtomicBool::new(false);
        assert!(
            replace(&root, &stage, &backup, &cancel, || {
                cancel.store(true, Ordering::Relaxed);
                Ok(())
            })
            .is_err()
        );
        assert_eq!(fs::read(root.join("app.exe")).unwrap(), b"old");
        tree(&stage, b"new");
        replace(&root, &stage, &backup, &AtomicBool::new(false), || Ok(())).unwrap();
        assert_eq!(fs::read(root.join("app.exe")).unwrap(), b"new");
        remove_owned_files(&root).unwrap();
        assert_eq!(fs::read(personal).unwrap(), b"personal");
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
