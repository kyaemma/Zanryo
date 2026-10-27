use crate::model::{Data, Result};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub struct Storage {
    pub path: PathBuf,
}
impl Storage {
    pub fn load(&self) -> Result<Data> {
        match fs::metadata(&self.path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Data::default()),
            Ok(m) if m.len() <= 32 * 1024 * 1024 => (),
            _ => {
                return Err(
                    "Données inaccessibles ou trop volumineuses ; fichier conservé.".into(),
                );
            }
        }
        let bytes = fs::read(&self.path)
            .map_err(|_| "Lecture des données impossible ; fichier conservé.")?;
        let data: Data = serde_json::from_slice(&bytes).map_err(|_| "JSON corrompu ; fichier conservé. Sauvegardez et réparez zanryo-v1.json avant de relancer.")?;
        data.validate()?;
        Ok(data)
    }
    pub fn save(&self, data: &Data) -> Result<()> {
        atomic_json(&self.path, data)
    }
}
fn atomic_json(path: &Path, data: &impl serde::Serialize) -> Result<()> {
    let parent = path.parent().ok_or("Répertoire de données absent.")?;
    fs::create_dir_all(parent).map_err(|_| "Création du répertoire de données impossible.")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(parent, fs::Permissions::from_mode(0o700))
            .map_err(|_| "Protection du répertoire impossible.")?;
    }
    let mut file = tempfile::NamedTempFile::new_in(parent)
        .map_err(|_| "Création du fichier temporaire impossible.")?;
    serde_json::to_writer_pretty(&mut file, data)
        .map_err(|_| "Sérialisation des données impossible.")?;
    file.write_all(b"\n")
        .and_then(|_| file.as_file().sync_all())
        .map_err(|_| "Écriture des données impossible.")?;
    file.persist(path)
        .map_err(|_| "Remplacement atomique impossible ; données précédentes conservées.")?;
    Ok(())
}
