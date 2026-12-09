use crate::model::{Data, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

const MAX_DATA_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Deserialize, Serialize)]
struct ScopeStamp {
    data_digest: String,
    hub_scope: String,
}

#[derive(Deserialize, Serialize)]
struct ScopeFile {
    next: ScopeStamp,
    previous: Option<ScopeStamp>,
}

impl ScopeFile {
    fn for_data(self, digest: &str) -> Option<ScopeStamp> {
        [Some(self.next), self.previous]
            .into_iter()
            .flatten()
            .find(|stamp| {
                stamp.data_digest == digest
                    && stamp.hub_scope.len() == 64
                    && stamp.hub_scope.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
    }
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn open_regular(path: &Path) -> Option<fs::File> {
    if !fs::symlink_metadata(path).ok()?.is_file() {
        return None;
    }
    let file = fs::File::open(path).ok()?;
    file.metadata().ok()?.is_file().then_some(file)
}

pub struct Storage {
    pub path: PathBuf,
}
impl Storage {
    pub fn load(&self) -> Result<Data> {
        match fs::metadata(&self.path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Data::default()),
            Ok(m) if m.len() <= MAX_DATA_BYTES => (),
            _ => {
                return Err(
                    "Données inaccessibles ou trop volumineuses ; fichier conservé.".into(),
                );
            }
        }
        let bytes = fs::read(&self.path)
            .map_err(|_| "Lecture des données impossible ; fichier conservé.")?;
        let mut data: Data = serde_json::from_slice(&bytes).map_err(|_| "JSON corrompu ; fichier conservé. Sauvegardez et réparez zanryo-v1.json avant de relancer.")?;
        data.validate()?;
        if data.hub_scope.is_none() {
            data.hub_scope = self
                .scope_file()
                .and_then(|scope| scope.for_data(&digest(&bytes)))
                .map(|stamp| stamp.hub_scope);
        }
        Ok(data)
    }

    fn scope_path(&self) -> PathBuf {
        let mut path = self.path.clone().into_os_string();
        path.push(".hub-scope");
        path.into()
    }

    fn scope_file(&self) -> Option<ScopeFile> {
        let mut bytes = Vec::new();
        open_regular(&self.scope_path())?
            .take(1025)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() > 1024 {
            return None;
        }
        serde_json::from_slice(&bytes).ok()
    }

    pub fn save(&self, data: &Data) -> Result<()> {
        let mut bytes =
            serde_json::to_vec_pretty(data).map_err(|_| "Sérialisation des données impossible.")?;
        bytes.push(b'\n');
        if let Some(hub_scope) = &data.hub_scope {
            let previous = self.scope_file().and_then(|scope_file| {
                let mut previous_bytes = Vec::new();
                open_regular(&self.path)?
                    .take(MAX_DATA_BYTES + 1)
                    .read_to_end(&mut previous_bytes)
                    .ok()?;
                if previous_bytes.len() as u64 > MAX_DATA_BYTES {
                    return None;
                }
                scope_file.for_data(&digest(&previous_bytes))
            });
            let scope_file = ScopeFile {
                next: ScopeStamp {
                    data_digest: digest(&bytes),
                    hub_scope: hub_scope.clone(),
                },
                previous,
            };
            let scope = serde_json::to_vec(&scope_file)
                .map_err(|_| "Sérialisation des données impossible.")?;
            // Stage the new proof first, retaining the proof for the current JSON if replacement fails.
            // A downgrade can rewrite the primary file; unmatched proofs can never claim that queue.
            atomic_write(&self.scope_path(), &scope)?;
        }
        atomic_write(&self.path, &bytes)?;
        if data.hub_scope.is_none() {
            // The primary write has committed. An old sidecar no longer matches its payload.
            let _ = fs::remove_file(self.scope_path());
        }
        Ok(())
    }
}
fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().ok_or("Répertoire de données absent.")?;
    fs::create_dir_all(parent).map_err(|_| "Création du répertoire de données impossible.")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(parent, fs::Permissions::from_mode(0o700))
            .map_err(|_| "Protection du répertoire impossible.")?;
    }
    // The Windows installer can identify our interrupted writes by this name.
    let mut file = tempfile::Builder::new()
        .prefix("zanryo-v1.json.tmp-")
        .rand_bytes(6)
        .tempfile_in(parent)
        .map_err(|_| "Création du fichier temporaire impossible.")?;
    file.write_all(bytes)
        .and_then(|_| file.as_file().sync_all())
        .map_err(|_| "Écriture des données impossible.")?;
    file.persist(path)
        .map_err(|_| "Remplacement atomique impossible ; données précédentes conservées.")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn v1_data_reads_legacy_and_writes_rollback_safe_json() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage {
            path: dir.path().join("zanryo-v1.json"),
        };
        let scope = "a".repeat(64);
        let mut original = serde_json::to_value(Data::default()).unwrap();
        original["hub_scope"] = Value::String(scope.clone());
        fs::write(&storage.path, serde_json::to_vec(&original).unwrap()).unwrap();
        let data = storage.load().unwrap();
        assert_eq!(data.hub_scope.as_deref(), Some(scope.as_str()));
        storage.save(&data).unwrap();

        // Strict v1 readers reject unknown keys, including the inline key above.
        let mut expected = original;
        expected.as_object_mut().unwrap().remove("hub_scope");
        let primary: Value = serde_json::from_slice(&fs::read(&storage.path).unwrap()).unwrap();
        assert_eq!(primary, expected);
        assert_eq!(storage.load().unwrap().hub_scope, Some(scope));

        // An older Desktop may rewrite the primary file without touching the sidecar.
        expected["config"]["interval_minutes"] = Value::from(30);
        fs::write(&storage.path, serde_json::to_vec_pretty(&expected).unwrap()).unwrap();
        let rewritten = storage.load().unwrap();
        assert_eq!(rewritten.config.interval_minutes, 30);
        assert!(rewritten.hub_scope.is_none());
    }

    #[test]
    fn an_interrupted_replacement_retains_the_current_ownership_proof() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage {
            path: dir.path().join("zanryo-v1.json"),
        };
        let original_scope = "a".repeat(64);
        let new_scope = "b".repeat(64);
        let mut data = Data {
            hub_scope: Some(original_scope.clone()),
            ..Default::default()
        };
        storage.save(&data).unwrap();
        let previous_bytes = fs::read(&storage.path).unwrap();
        let previous = storage
            .scope_file()
            .unwrap()
            .for_data(&digest(&previous_bytes));
        data.config.interval_minutes = 30;
        let mut next_bytes = serde_json::to_vec_pretty(&data).unwrap();
        next_bytes.push(b'\n');
        let staged = ScopeFile {
            next: ScopeStamp {
                data_digest: digest(&next_bytes),
                hub_scope: new_scope.clone(),
            },
            previous,
        };
        fs::write(storage.scope_path(), serde_json::to_vec(&staged).unwrap()).unwrap();

        assert_eq!(storage.load().unwrap().hub_scope, Some(original_scope));
        fs::write(&storage.path, next_bytes).unwrap();
        assert_eq!(storage.load().unwrap().hub_scope, Some(new_scope));
    }
}
