use crate::model::Result;
use dbus_secret_service::{EncryptionType, Item, SecretService};
use std::{collections::HashMap, os::unix::fs::FileTypeExt, path::PathBuf, time::Duration};
use zeroize::Zeroizing;

const SERVICE: &str = "fr.kyaemma.zanryo";
const READ_ERROR: &str =
    "Coffre système inaccessible ; saisissez une clé temporaire ou réessayez le coffre.";
const WRITE_ERROR: &str =
    "Écriture/suppression de la clé dans le coffre impossible. Aucun repli en clair.";

fn attributes(slot: &str) -> HashMap<&str, &str> {
    HashMap::from([("service", SERVICE), ("zanryo-slot", slot)])
}

fn session_bus_available() -> bool {
    if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some_and(|address| !address.is_empty()) {
        return true;
    }
    std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|directory| !directory.is_empty())
        .and_then(|directory| std::fs::symlink_metadata(PathBuf::from(directory).join("bus")).ok())
        .is_some_and(|metadata| metadata.file_type().is_socket())
}

fn connect_without_prompt() -> Result<SecretService> {
    if !session_bus_available() {
        return Err(WRITE_ERROR.into());
    }
    // Cancel explicit mutations that would open a password prompt.
    SecretService::connect_with_max_prompt_timeout(EncryptionType::Dh, 0)
        .map_err(|_| WRITE_ERROR.into())
}

fn find<'a>(vault: &'a SecretService, slot: &str) -> Result<Option<Item<'a>>> {
    let found = vault
        .search_items(attributes(slot))
        .map_err(|_| READ_ERROR)?;
    if !found.locked.is_empty() || found.unlocked.len() > 1 {
        return Err(READ_ERROR.into());
    }
    Ok(found.unlocked.into_iter().next())
}

fn read_durable(slot: &str) -> Result<Option<Zeroizing<String>>> {
    if !session_bus_available() {
        return Err(READ_ERROR.into());
    }
    // Read operations never request an unlock. Bound authentication and Hello
    // because this path also runs during Desktop startup.
    let vault =
        SecretService::connect_with_connection_timeout(EncryptionType::Dh, Duration::from_secs(2))
            .map_err(|_| READ_ERROR)?;
    let Some(item) = find(&vault, slot)? else {
        return Ok(None);
    };
    let bytes = Zeroizing::new(item.get_secret().map_err(|_| READ_ERROR)?);
    let value = std::str::from_utf8(&bytes).map_err(|_| READ_ERROR)?;
    Ok(Some(Zeroizing::new(value.into())))
}

fn legacy(slot: &str) -> keyring::Result<keyring::Entry> {
    // Linux builds before Secret Service stored these references in keyutils only.
    keyring::Entry::new(SERVICE, slot)
}

pub(super) fn read(slot: &str) -> Result<Option<Zeroizing<String>>> {
    match read_durable(slot) {
        Ok(Some(key)) => Ok(Some(key)),
        durable => match legacy(slot).and_then(|entry| entry.get_password()) {
            Ok(key) => Ok(Some(Zeroizing::new(key))),
            Err(_) => durable,
        },
    }
}

fn save_durable(slot: &str, key: &str) -> Result<()> {
    let vault = connect_without_prompt()?;
    let collection = vault.get_default_collection().map_err(|_| WRITE_ERROR)?;
    let transient = match vault.get_collection_by_alias("session") {
        Ok(session) => session.path == collection.path,
        Err(dbus_secret_service::Error::NoResult) => false,
        Err(_) => return Err(WRITE_ERROR.into()),
    };
    if transient || collection.is_locked().map_err(|_| WRITE_ERROR)? {
        return Err(WRITE_ERROR.into());
    }
    collection
        .create_item(
            "Zanryo",
            attributes(slot),
            key.as_bytes(),
            true,
            "text/plain",
        )
        .map_err(|_| WRITE_ERROR)?;
    Ok(())
}

fn delete_durable(slot: &str) -> Result<bool> {
    let vault = connect_without_prompt()?;
    if let Some(item) = find(&vault, slot).map_err(|_| WRITE_ERROR)? {
        item.delete().map_err(|_| WRITE_ERROR)?;
        return Ok(true);
    }
    Ok(false)
}

pub(super) fn write(slot: &str, key: Option<&str>) -> Result<()> {
    if let Some(key) = key {
        return save_durable(slot, key);
    }

    // A reference uses either the durable store or the legacy store. New writes
    // use a fresh slot, and reading a legacy reference never copies it.
    let durable = delete_durable(slot);
    if matches!(durable, Ok(true)) {
        return Ok(());
    }
    let legacy = legacy(slot).and_then(|entry| entry.delete_credential());
    match (durable, legacy) {
        (_, Ok(())) | (Ok(false), Err(keyring::Error::NoEntry)) => Ok(()),
        _ => Err(WRITE_ERROR.into()),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "Explicit opt-in on a disposable Secret Service session"]
    fn linux_vault_smoke() {
        use super::*;
        let slot = std::env::var("ZANRYO_LINUX_VAULT_TEST_SLOT").unwrap();
        assert_eq!(slot.len(), 32);
        assert!(slot.bytes().all(|byte| byte.is_ascii_hexdigit()));
        let action = std::env::var("ZANRYO_LINUX_VAULT_TEST_ACTION").unwrap();
        let value = "synthetic-vault-value";
        match action.as_str() {
            "write" => {
                assert!(read(&slot).unwrap().is_none());
                write(&slot, Some(value)).unwrap();
                assert_eq!(
                    read(&slot).unwrap().as_deref().map(String::as_str),
                    Some(value)
                );
            }
            "read" => {
                assert_eq!(
                    read(&slot).unwrap().as_deref().map(String::as_str),
                    Some(value)
                );
            }
            "locked" => {
                assert_eq!(read(&slot).unwrap_err(), READ_ERROR);
                assert_eq!(write(&slot, Some(value)).unwrap_err(), WRITE_ERROR);
                assert_eq!(write(&slot, None).unwrap_err(), WRITE_ERROR);
            }
            "delete" => {
                write(&slot, None).unwrap();
                assert!(read(&slot).unwrap().is_none());
            }
            "read-unavailable" => assert_eq!(read(&slot).unwrap_err(), READ_ERROR),
            "unavailable" => {
                assert!(read(&slot).is_err());
                assert!(write(&slot, Some(value)).is_err());
            }
            _ => panic!("Unknown test action"),
        }
    }
}
