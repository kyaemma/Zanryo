//! Linux, en attendant une release Linux : l’installeur pose un Zanryo Desktop déjà compilé
//! localement, sans GitHub ni manifeste signé. Le parcours signé (`release.rs`) reste en place
//! pour le jour où une release Linux existera, mais n’est pas appelé sous Linux.
//!
//! Le binaire vient de `--app <chemin>`, sinon du dépôt où l’installeur a été compilé
//! (`app/src-tauri/target/release/app`). L’icône, la licence et les notices sont embarquées à la
//! compilation depuis ce même dépôt.
use crate::{
    lang::tr,
    package::{self, APP, ICON, MAGIC},
};
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

const ICON_PNG: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../app/src-tauri/icons/128x128@2x.png"));
const LICENSE: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../LICENSE"));
const NOTICES: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../THIRD_PARTY_NOTICES.md"));
const TAURI_CONF: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../app/src-tauri/tauri.conf.json"));
/// Emplacements par défaut du binaire, dans le dépôt de l’installeur.
const CANDIDATES: &[&str] = &[
    concat!(env!("CARGO_MANIFEST_DIR"), "/../app/src-tauri/target/release/app"),
    concat!(env!("CARGO_MANIFEST_DIR"), "/../app/src-tauri/target/x86_64-unknown-linux-gnu/release/app"),
];

/// Un Zanryo Desktop compilé localement, prêt à installer.
#[derive(Clone, Debug)]
pub struct Build {
    pub version: String,
    pub app: PathBuf,
    pub size: u64,
}

/// Version de Zanryo Desktop déclarée par le dépôt (`tauri.conf.json`).
fn version() -> Result<String> {
    let conf: serde_json::Value = serde_json::from_str(TAURI_CONF)?;
    let version = conf["version"].as_str().context("tauri.conf.json: version")?;
    semver::Version::parse(version)?;
    Ok(version.to_owned())
}

/// `--app <chemin>` s’il est donné, sinon le premier emplacement par défaut qui existe.
fn requested() -> Option<PathBuf> {
    let args: Vec<_> = std::env::args_os().collect();
    args.iter()
        .position(|a| a == "--app")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from)
}

/// Le binaire à installer : un fichier ordinaire (pas un lien), exécutable ELF.
pub fn find() -> Result<Build> {
    let app = match requested() {
        Some(path) => path,
        None => CANDIDATES
            .iter()
            .map(PathBuf::from)
            .find(|p| p.exists())
            .with_context(|| {
                trf!(
                    "Zanryo Desktop n'est pas compilé. Lancez « bun run tauri build --no-bundle » dans app/, ou indiquez le binaire avec --app <chemin>. Cherché : {}",
                    "Zanryo Desktop is not built. Run “bun run tauri build --no-bundle” in app/, or pass the binary with --app <path>. Looked in: {}",
                    CANDIDATES[0]
                )
            })?,
    };
    check(&app)?;
    Ok(Build { version: version()?, size: fs::metadata(&app)?.len(), app })
}

fn check(app: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(app).with_context(|| trf!("Binaire introuvable : {}", "Binary not found: {}", app.display()))?;
    ensure!(
        meta.is_file() && !package::is_link(&meta),
        "{}",
        trf!("Pas un fichier ordinaire : {}", "Not a regular file: {}", app.display())
    );
    let mut magic = vec![0; MAGIC.len()];
    fs::File::open(app)?.read_exact(&mut magic)?;
    ensure!(magic == MAGIC, "{}", trf!("Pas un exécutable Linux : {}", "Not a Linux executable: {}", app.display()));
    Ok(())
}

/// Prépare dans `dest` (vide) les fichiers du programme : le binaire, l’icône, la licence, les
/// notices et `SOURCE.txt`. Mêmes noms que le paquet publié ; `DEPENDENCY_LICENSES.txt` n’existe
/// que dans une distribution.
pub fn stage(build: &Build, dest: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    // Le binaire peut avoir été recompilé depuis `find` : on revérifie ce qu’on copie.
    check(&build.app)?;
    fs::copy(&build.app, dest.join(APP)).context(tr("Copie du binaire impossible", "Cannot copy the binary"))?;
    fs::write(dest.join(ICON), ICON_PNG)?;
    fs::write(dest.join("LICENSE"), LICENSE)?;
    fs::write(dest.join("THIRD_PARTY_NOTICES.md"), NOTICES)?;
    fs::write(
        dest.join("SOURCE.txt"),
        format!(
            "Corresponding source (AGPL-3.0-only): https://github.com/kyaemma/Zanryo\nBuild: {} linux-x64, local build from {}\n",
            build.version,
            build.app.display()
        ),
    )?;
    for name in [APP, ICON, "LICENSE", "THIRD_PARTY_NOTICES.md", "SOURCE.txt"] {
        let mode = if name == APP { 0o755 } else { 0o644 };
        fs::set_permissions(dest.join(name), fs::Permissions::from_mode(mode))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_version_is_semver() {
        version().unwrap();
    }

    #[test]
    fn stages_an_executable_and_refuses_anything_else() {
        let d = tempfile::tempdir().unwrap();
        let app = d.path().join("app");
        fs::write(&app, [MAGIC, b"fixture".as_slice()].concat()).unwrap();
        let build = Build { version: "0.1.0-beta.1".into(), app: app.clone(), size: 11 };
        let dest = d.path().join("payload");
        fs::create_dir(&dest).unwrap();
        stage(&build, &dest).unwrap();
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(dest.join(APP)).unwrap().permissions().mode() & 0o777, 0o755);
        for name in fs::read_dir(&dest).unwrap() {
            let name = name.unwrap().file_name();
            assert!(package::INSTALLED.iter().any(|n| name == *n), "{name:?}");
        }
        // Script, lien : refusés.
        let script = d.path().join("script");
        fs::write(&script, b"#!/bin/sh\n").unwrap();
        assert!(check(&script).is_err());
        let link = d.path().join("link");
        std::os::unix::fs::symlink(&app, &link).unwrap();
        assert!(check(&link).is_err());
    }
}
