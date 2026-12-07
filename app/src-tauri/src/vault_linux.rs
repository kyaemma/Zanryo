use crate::model::Result;
use dbus_secret_service::{EncryptionType, Item, SecretService};
use std::{
    collections::HashMap,
    ffi::OsStr,
    io::{Read, Write},
    os::{fd::AsRawFd, unix::fs::FileTypeExt},
    path::PathBuf,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};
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

fn read_slot(slot: &str) -> Result<Option<Zeroizing<String>>> {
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

fn write_slot(slot: &str, key: Option<&str>) -> Result<()> {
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

const WORKER: &str = "--zanryo-vault-worker";
const DEADLINE: Duration = Duration::from_secs(3);
// Request and response each fit in one Linux pipe buffer (including the header).
const MAX_SECRET: usize = 3072;

fn valid_slot(slot: &str) -> bool {
    slot.len() == 32 && slot.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub(crate) fn run_worker() -> Option<bool> {
    (std::env::args_os().nth(1).as_deref() == Some(OsStr::new(WORKER)))
        .then(|| worker_request().is_ok())
}

fn worker_request() -> Result<()> {
    let mut request = Zeroizing::new(Vec::with_capacity(33 + MAX_SECRET + 2));
    std::io::stdin()
        .take((1 + 32 + MAX_SECRET + 1) as u64)
        .read_to_end(&mut request)
        .map_err(|_| WRITE_ERROR)?;
    if !(33..=33 + MAX_SECRET).contains(&request.len()) {
        return Err(WRITE_ERROR.into());
    }
    let slot = std::str::from_utf8(&request[1..33]).map_err(|_| WRITE_ERROR)?;
    if !valid_slot(slot) {
        return Err(WRITE_ERROR.into());
    }
    let response = match request[0] {
        b'r' if request.len() == 33 => read_slot(slot)?,
        b'w' if request.len() > 33 => {
            write_slot(
                slot,
                Some(std::str::from_utf8(&request[33..]).map_err(|_| WRITE_ERROR)?),
            )?;
            None
        }
        b'd' if request.len() == 33 => {
            write_slot(slot, None)?;
            None
        }
        _ => return Err(WRITE_ERROR.into()),
    };
    let mut output = std::io::stdout().lock();
    output.write_all(b"+").map_err(|_| WRITE_ERROR)?;
    if let Some(response) = response {
        if response.len() > MAX_SECRET {
            return Err(READ_ERROR.into());
        }
        output
            .write_all(response.as_bytes())
            .map_err(|_| READ_ERROR)?;
    }
    output.flush().map_err(|_| WRITE_ERROR)?;
    Ok(())
}

fn stop(mut child: Child) {
    let _ = child.kill();
    // A kernel-blocked worker must not extend the caller's deadline while it is reaped.
    let _ = thread::Builder::new().spawn(move || {
        let _ = child.wait();
    });
}

fn request(
    command: &mut Command,
    operation: u8,
    slot: &str,
    secret: Option<&str>,
) -> Result<Option<Zeroizing<String>>> {
    let error = if operation == b'r' {
        READ_ERROR
    } else {
        WRITE_ERROR
    };
    if !valid_slot(slot) || secret.is_some_and(|s| s.is_empty() || s.len() > MAX_SECRET) {
        return Err(error.into());
    }
    let deadline = Instant::now() + DEADLINE;
    let mut child = command
        .arg(WORKER)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| error)?;
    let mut request = Zeroizing::new(Vec::with_capacity(33 + secret.map_or(0, str::len)));
    request.push(operation);
    request.extend_from_slice(slot.as_bytes());
    if let Some(secret) = secret {
        request.extend_from_slice(secret.as_bytes());
    }
    // A single, bounded frame fits in the pipe even if the worker has not read it yet.
    let sent = child
        .stdin
        .take()
        .is_some_and(|mut input| input.write_all(&request).is_ok());
    drop(request);
    if !sent {
        stop(child);
        return Err(error.into());
    }
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return Err(error.into()),
            Ok(None) if Instant::now() < deadline => {
                thread::sleep(
                    Duration::from_millis(10)
                        .min(deadline.saturating_duration_since(Instant::now())),
                );
            }
            _ => {
                stop(child);
                return Err(error.into());
            }
        }
    }

    let output = child.stdout.take().ok_or(error)?;
    let fd = output.as_raw_fd();
    // The worker has exited. Do not wait for EOF if an external helper inherited the descriptor.
    // SAFETY: fd belongs to the live pipe handle, and F_SETFL takes an integer of flags.
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 {
        return Err(error.into());
    }
    let mut bytes = Zeroizing::new(Vec::with_capacity(MAX_SECRET + 3));
    output
        .take((MAX_SECRET + 2) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| error)?;
    let Some((b'+', value)) = bytes.split_first() else {
        return Err(error.into());
    };
    if value.len() > MAX_SECRET || (operation != b'r' && !value.is_empty()) {
        return Err(error.into());
    }
    if value.is_empty() {
        Ok(None)
    } else {
        let value = std::str::from_utf8(value).map_err(|_| error)?;
        Ok(Some(Zeroizing::new(value.into())))
    }
}

// Re-execute the running image, including while an upgrade has replaced its original path.
fn worker_command() -> Command {
    Command::new("/proc/self/exe")
}

pub(super) fn read(slot: &str) -> Result<Option<Zeroizing<String>>> {
    request(&mut worker_command(), b'r', slot, None)
}

pub(super) fn write(slot: &str, secret: Option<&str>) -> Result<()> {
    let operation = if secret.is_some() { b'w' } else { b'd' };
    request(&mut worker_command(), operation, slot, secret).map(|_| ())
}

#[cfg(test)]
mod tests {
    #[test]
    fn successful_exit_without_worker_acknowledgement_is_an_error() {
        use super::*;
        let mut unrelated_program = Command::new("/bin/sh");
        unrelated_program.args(["-c", "/bin/cat >/dev/null"]);
        let slot = "a".repeat(32);
        assert!(request(&mut unrelated_program, b'w', &slot, Some("synthetic-value")).is_err());
    }

    #[test]
    #[ignore = "Explicit opt-in on a disposable Secret Service session"]
    fn linux_vault_smoke() {
        use super::*;
        let slot = std::env::var("ZANRYO_LINUX_VAULT_TEST_SLOT").unwrap();
        assert_eq!(slot.len(), 32);
        assert!(slot.bytes().all(|byte| byte.is_ascii_hexdigit()));
        let action = std::env::var("ZANRYO_LINUX_VAULT_TEST_ACTION").unwrap();
        let exe = std::env::var_os("ZANRYO_LINUX_VAULT_TEST_EXE").unwrap();
        let read = |slot: &str| request(&mut Command::new(&exe), b'r', slot, None);
        let write = |slot: &str, secret: Option<&str>| {
            let op = if secret.is_some() { b'w' } else { b'd' };
            request(&mut Command::new(&exe), op, slot, secret).map(|_| ())
        };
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
            "write-unavailable" => assert_eq!(write(&slot, Some(value)).unwrap_err(), WRITE_ERROR),
            "delete-unavailable" => assert_eq!(write(&slot, None).unwrap_err(), WRITE_ERROR),
            "unavailable" => {
                assert!(read(&slot).is_err());
                assert!(write(&slot, Some(value)).is_err());
                assert!(write(&slot, None).is_err());
            }
            _ => panic!("Unknown test action"),
        }
    }
}
