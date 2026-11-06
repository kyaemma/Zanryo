//! Explicit provider dispatch. The native scheduler owns every collection.
use crate::model::{QuotaWindow, Result, Source};
use serde::Serialize;
use std::path::PathBuf;
use tokio_util::sync::CancellationToken;

pub async fn collect(
    source: &Source,
    salt: &str,
    timeout: u32,
    cancel: &CancellationToken,
) -> Result<(String, Vec<QuotaWindow>)> {
    match source.provider.as_str() {
        "codex" => crate::codex::collect(source, salt, timeout, cancel).await,
        "claude" => crate::claude::collect(source, salt, timeout, cancel).await,
        "antigravity" => crate::antigravity::collect(source, salt, timeout, cancel).await,
        "grok" => crate::grok::collect(source, salt, timeout, cancel).await,
        _ => Err("Fournisseur non pris en charge.".into()),
    }
}

#[derive(Serialize)]
pub struct Availability {
    pub available: bool,
    pub message: String,
}

/// Discovery only: never start a process or read authentication material.
pub fn availability(source: &Source) -> Availability {
    let path = if source.provider == "codex" {
        crate::codex::binary(source)
    } else {
        discover_binary(&source.provider, &source.binary)
    };
    match path {
        Ok(path) if path.is_file() => Availability { available: true, message: "CLI trouvée. La connexion et les quotas seront vérifiés lors de la lecture.".into() },
        _ => Availability { available: false, message: "CLI native absente. Installez le fournisseur puis indiquez son exécutable dans les options avancées.".into() },
    }
}

pub fn discover_binary(provider: &str, configured: &str) -> Result<PathBuf> {
    if !crate::model::supported_provider(provider) {
        return Err("Fournisseur inconnu.".into());
    }
    if !configured.is_empty() {
        let path = PathBuf::from(configured);
        if path.extension().is_some_and(|e| {
            ["cmd", "bat", "ps1"]
                .iter()
                .any(|v| e.eq_ignore_ascii_case(v))
        }) {
            return Err("Choisissez l’exécutable natif, pas un script shell.".into());
        }
        return Ok(path);
    }
    let name = match provider {
        "antigravity" => "agy",
        other => other,
    };
    let filename = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.into()
    };
    let mut folders: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    if let Some(home) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) {
        let home = PathBuf::from(home);
        folders.push(home.join(".local/bin"));
        if provider == "grok" {
            folders.push(home.join(".grok/bin"));
        }
    }
    if provider == "antigravity" {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            folders.push(PathBuf::from(local).join("agy/bin"));
        }
    }
    folders
        .into_iter()
        .map(|p| p.join(&filename))
        .find(|p| p.is_file())
        .ok_or_else(|| "CLI native absente : installez-la et connectez-la vous-même.".into())
}
