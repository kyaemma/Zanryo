//! Claude Code subscription quotas via the CLI's experimental stdio control protocol.
use crate::model::{QuotaWindow, Result, Source};
use chrono::{DateTime, Utc};
use hmac::{Hmac, Mac};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::{Child, Command},
    time::Instant,
};
use tokio_util::sync::CancellationToken;

const USAGE_REQUEST: &[u8] = br#"{"type":"control_request","request_id":"quota","request":{"subtype":"get_usage","skip_behaviors":true}}
"#;
const USAGE_ARGS: &[&str] = &[
    "--print",
    "--input-format",
    "stream-json",
    "--output-format",
    "stream-json",
    "--verbose",
    "--safe-mode",
    "--strict-mcp-config",
    "--mcp-config",
    r#"{"mcpServers":{}}"#,
    "--no-session-persistence",
    "--no-chrome",
    "--model",
    "haiku",
];
const USAGE_LIMIT: u64 = 1 << 20;

struct ClaudeCli<'a> {
    binary: PathBuf,
    work: tempfile::TempDir,
    profile: Option<&'a str>,
}

pub async fn collect(
    source: &Source,
    salt: &str,
    timeout: u32,
    cancel: &CancellationToken,
) -> Result<(String, Vec<QuotaWindow>)> {
    let deadline = Instant::now() + Duration::from_secs(timeout.into());
    let path = crate::collectors::discover_binary("claude", &source.binary)?;
    let binary = path
        .canonicalize()
        .map_err(|_| "CLI Claude Code absente.")?;
    #[cfg(windows)]
    if !binary
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
    {
        return Err("Sélectionnez l’exécutable natif claude.exe.".into());
    }
    let work = tempfile::Builder::new()
        .prefix("zanryo-claude-")
        .tempdir()
        .map_err(|_| "Répertoire de travail Claude Code indisponible.")?;
    let profile = source.profile_dir.as_deref();
    if profile.is_some_and(|path| !Path::new(path).is_absolute()) {
        return Err("Le profil Claude Code doit utiliser un chemin absolu.".into());
    }
    let cli = ClaudeCli {
        binary,
        work,
        profile,
    };
    let auth = ["--safe-mode", "auth", "status", "--json"];
    let (exited, data) = cli.run(&auth, None, 16_384, deadline, cancel).await?;
    let before = identity(&data, exited, salt)?;
    let (exited, data) = cli
        .run(
            USAGE_ARGS,
            Some(USAGE_REQUEST),
            USAGE_LIMIT,
            deadline,
            cancel,
        )
        .await?;
    if !exited {
        return Err(
            "Méthode de lecture Claude Code indisponible. Vérifiez la version de la CLI.".into(),
        );
    }
    let quotas = parse_usage_stream(&data, Utc::now())?;
    let (exited, data) = cli.run(&auth, None, 16_384, deadline, cancel).await?;
    if identity(&data, exited, salt)? != before {
        return Err("Le compte Claude Code a changé pendant la collecte.".into());
    }
    Ok((before, quotas))
}

impl ClaudeCli<'_> {
    async fn run(
        &self,
        args: &[&str],
        input: Option<&[u8]>,
        limit: u64,
        deadline: Instant,
        cancel: &CancellationToken,
    ) -> Result<(bool, Vec<u8>)> {
        if cancel.is_cancelled() || Instant::now() >= deadline {
            return Err("Collecte Claude Code interrompue ou expirée.".into());
        }
        let mut command = Command::new(&self.binary);
        command
            .args(args)
            .env_clear()
            // Targeted opt-outs only: CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC also blocks
            // the usage fetch, so get_usage returns `rate_limits: null`.
            .env("DISABLE_TELEMETRY", "1")
            .env("DISABLE_ERROR_REPORTING", "1")
            .env("DISABLE_AUTOUPDATER", "1")
            .current_dir(self.work.path())
            .stdin(if input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        // Preserve only OS paths and locale; auth mode, proxy and key overrides
        // must not come from the launcher environment.
        for key in [
            "PATH",
            "HOME",
            "LANG",
            "SYSTEMROOT",
            "WINDIR",
            "SYSTEMDRIVE",
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
            "TEMP",
            "TMP",
            "TMPDIR",
        ] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        if let Some(profile) = self.profile {
            command.env("CLAUDE_CONFIG_DIR", profile);
        }
        #[cfg(windows)]
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
        #[cfg(target_os = "linux")]
        command.process_group(0);
        let mut child = command
            .spawn()
            .map_err(|_| "Impossible de démarrer la CLI Claude Code.")?;
        let group = match ProcessGroup::new(&child) {
            Ok(group) => group,
            Err(err) => {
                let _ = child.kill().await;
                return Err(err);
            }
        };
        let work = async {
            if let Some(input) = input {
                let mut stdin = child
                    .stdin
                    .take()
                    .ok_or("Canal Claude Code indisponible.")?;
                stdin
                    .write_all(input)
                    .await
                    .map_err(|_| "Écriture vers Claude Code impossible.")?;
            }
            let mut output = child
                .stdout
                .take()
                .ok_or("Sortie Claude Code indisponible.")?
                .take(limit + 1);
            let mut bytes = Vec::new();
            output
                .read_to_end(&mut bytes)
                .await
                .map_err(|_| "Lecture Claude Code impossible.")?;
            if bytes.len() as u64 > limit {
                return Err("Réponse Claude Code trop volumineuse.".into());
            }
            let status = child
                .wait()
                .await
                .map_err(|_| "Fin du processus Claude Code indéterminée.")?;
            Ok((status.success(), bytes))
        };
        let result = tokio::select! {
            _ = cancel.cancelled() => Err("Collecte Claude Code annulée.".into()),
            result = tokio::time::timeout_at(deadline, work) => result.unwrap_or_else(|_| Err("Délai de collecte Claude Code dépassé.".into())),
        };
        drop(group);
        if result.is_err() {
            let _ = child.start_kill();
            let _ = tokio::time::timeout(Duration::from_secs(1), child.wait()).await;
        }
        result
    }
}

#[cfg(windows)]
pub(crate) struct ProcessGroup(#[allow(dead_code)] std::os::windows::io::OwnedHandle);

#[cfg(windows)]
impl ProcessGroup {
    pub(crate) fn new(child: &Child) -> Result<Self> {
        use std::{
            os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
            ptr,
        };
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject,
        };
        let error = "Isolation du processus Claude Code indisponible.";
        let process = child.raw_handle().ok_or(error)?;
        // SAFETY: The unnamed job is newly created; it owns no borrowed handles.
        let handle = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
        if handle.is_null() {
            return Err(error.into());
        }
        // SAFETY: Only this OwnedHandle closes the new job handle.
        let job = unsafe { OwnedHandle::from_raw_handle(handle) };
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: The handles are valid and the supplied buffer has the expected layout and size.
        let attached = unsafe {
            SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                ptr::from_ref(&limits).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            ) != 0
                && AssignProcessToJobObject(job.as_raw_handle(), process) != 0
        };
        if !attached {
            return Err(error.into());
        }
        Ok(Self(job))
    }
}

#[cfg(target_os = "linux")]
pub(crate) struct ProcessGroup(i32);

#[cfg(target_os = "linux")]
impl ProcessGroup {
    pub(crate) fn new(child: &Child) -> Result<Self> {
        child
            .id()
            .map(|id| Self(id as i32))
            .ok_or_else(|| "Processus Claude Code indisponible.".into())
    }
}

#[cfg(target_os = "linux")]
impl Drop for ProcessGroup {
    fn drop(&mut self) {
        unsafe extern "C" {
            fn kill(pid: i32, signal: i32) -> i32;
        }
        // SAFETY: A negative ID addresses the isolated process group created at spawn.
        unsafe {
            kill(-self.0, 9);
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
pub(crate) struct ProcessGroup;

#[cfg(not(any(windows, target_os = "linux")))]
impl ProcessGroup {
    pub(crate) fn new(_: &Child) -> Result<Self> {
        Ok(Self)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Auth {
    logged_in: bool,
    auth_method: String,
    email: Option<String>,
    org_id: Option<String>,
}

fn identity(data: &[u8], exited: bool, salt: &str) -> Result<String> {
    let auth: Auth =
        serde_json::from_slice(data).map_err(|_| "Statut de connexion Claude Code illisible.")?;
    if !auth.logged_in || auth.auth_method != "claude.ai" {
        return Err("Session d’abonnement Claude Code absente ou expirée.".into());
    }
    let (Some(email), Some(org)) = (auth.email, auth.org_id) else {
        return Err("Compte et organisation Claude Code non vérifiables.".into());
    };
    if !exited || email.trim().is_empty() || org.trim().is_empty() {
        return Err("Compte et organisation Claude Code non vérifiables.".into());
    }
    let mut mac = Hmac::<Sha256>::new_from_slice(salt.as_bytes())
        .map_err(|_| "Empreinte Claude Code impossible.")?;
    mac.update(
        &serde_json::to_vec(&("claude", email, org))
            .map_err(|_| "Identité Claude Code invalide.")?,
    );
    Ok(format!("{:x}", mac.finalize().into_bytes()))
}

fn parse_usage_stream(data: &[u8], now: DateTime<Utc>) -> Result<Vec<QuotaWindow>> {
    let mut response = None;
    for line in data.split_inclusive(|byte| *byte == b'\n') {
        let event: Value =
            serde_json::from_slice(line).map_err(|_| "Protocole Claude Code invalide.")?;
        if event["type"] != "control_response" || event["response"]["request_id"] != "quota" {
            continue;
        }
        if event["response"]["subtype"] != "success" || response.is_some() {
            return Err("Méthode de lecture Claude Code indisponible ou réponse ambiguë.".into());
        }
        response = event["response"].get("response").cloned();
        if response.is_none() {
            return Err("Réponse de quota Claude Code absente.".into());
        }
    }
    let response = response.ok_or("Réponse de quota Claude Code absente.")?;
    parse_usage_response(response, now)
}

#[derive(Deserialize)]
struct UsageResponse {
    rate_limits_available: bool,
    rate_limits: Option<Limits>,
}

#[derive(Deserialize)]
struct Limits {
    limits: Option<Vec<UsageRow>>,
}

#[derive(Deserialize)]
struct UsageRow {
    kind: String,
    group: String,
    percent: Option<f64>,
    resets_at: Option<DateTime<Utc>>,
    scope: Option<Scope>,
}

#[derive(Deserialize)]
struct Scope {
    model: Option<NamedScope>,
    surface: Option<NamedScope>,
}

#[derive(Deserialize)]
struct NamedScope {
    display_name: String,
}

fn scoped_bucket(kind: &str, name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() || name.len() > 128 {
        return Err("Identité de fenêtre Claude Code invalide.".into());
    }
    let lower = name.to_ascii_lowercase();
    let slug = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let slug = if slug.is_empty() || slug.len() > 40 {
        format!("{:x}", Sha256::digest(name.as_bytes()))[..16].into()
    } else {
        slug
    };
    Ok(format!("claude-{kind}-{slug}"))
}

fn parse_usage_response(response: Value, now: DateTime<Utc>) -> Result<Vec<QuotaWindow>> {
    let response: UsageResponse =
        serde_json::from_value(response).map_err(|_| "Réponse de quota Claude Code invalide.")?;
    if !response.rate_limits_available {
        return Err("Ce profil Claude Code ne fournit pas d’accès aux quotas d’abonnement.".into());
    }
    // Claude 2.1.289 removes these rows when returning its stale fallback.
    // Legacy five_hour and seven_day fields alone cannot establish freshness.
    let rows = response
        .rate_limits
        .and_then(|limits| limits.limits)
        .filter(|rows| !rows.is_empty() && rows.len() <= 64)
        .ok_or("Aucune fenêtre d’abonnement Claude Code récente disponible.")?;
    let mut windows = Vec::new();
    let mut seen = HashSet::new();
    for row in rows {
        let Some(used_percent) = row.percent else {
            continue;
        };
        let (bucket, window, minutes) = match (row.kind.as_str(), row.group.as_str()) {
            ("session", "session") => ("claude".into(), "session", 300),
            ("weekly_all", "weekly") => ("claude".into(), "weekly", 10080),
            ("weekly_scoped", "weekly") => {
                let Some(scope) = row.scope else { continue };
                let bucket = match (scope.model, scope.surface) {
                    (Some(model), None) => scoped_bucket("model", &model.display_name)?,
                    (None, Some(surface)) => scoped_bucket("surface", &surface.display_name)?,
                    _ => continue,
                };
                (bucket, "weekly", 10080)
            }
            _ => continue,
        };
        if !seen.insert((bucket.clone(), window)) || windows.len() == 32 {
            return Err("Fenêtres Claude Code dupliquées ou trop nombreuses.".into());
        }
        let quota = QuotaWindow {
            bucket,
            window: window.into(),
            kind: "subscription".into(),
            window_minutes: Some(minutes),
            used_percent,
            resets_at: row.resets_at,
        };
        if !quota.validate(now) {
            return Err("Fenêtre de quota Claude Code invalide.".into());
        }
        windows.push(quota);
    }
    if windows.is_empty() {
        return Err("Aucune fenêtre d’abonnement Claude Code exploitable.".into());
    }
    Ok(windows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn frame(response: Value) -> Vec<u8> {
        format!("{{\"type\":\"system\",\"subtype\":\"ui_invalidate\"}}\n{}\n", json!({"type":"control_response","response":{"subtype":"success","request_id":"quota","response":response}})).into_bytes()
    }

    #[test]
    fn provider_rows_preserve_scope_precision_and_missing_resets() {
        let data = frame(
            json!({"rate_limits_available":true,"rate_limits":{"limits":[
            {"kind":"session","group":"session","percent":0,"resets_at":null},
            {"kind":"weekly_all","group":"weekly","percent":34.25,"resets_at":"2026-11-10T01:00:00Z"},
            {"kind":"weekly_scoped","group":"weekly","percent":51,"scope":{"model":{"display_name":"Fable 5.1"}}},
            {"kind":"weekly_scoped","group":"weekly","percent":null,"scope":{"surface":{"display_name":"Cowork"}}},
            {"kind":"spend","group":"monthly","percent":99}
        ],"extra_usage":{"utilization":100}}}),
        );
        let now = "2026-11-06T08:00:00Z".parse().unwrap();
        let rows = parse_usage_stream(&data, now).unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(
            (
                rows[0].window_minutes,
                rows[0].used_percent,
                rows[0].resets_at
            ),
            (Some(300), 0.0, None)
        );
        assert_eq!(rows[1].used_percent, 34.25);
        assert!(rows[1].resets_at.is_some());
        assert_eq!(rows[2].bucket, "claude-model-fable-5-1");
        assert_eq!(rows[2].window_minutes, Some(10080));
    }

    #[test]
    fn rejects_seeded_and_malformed_rows() {
        let unavailable = frame(json!({"rate_limits_available":false,"rate_limits":null}));
        assert!(
            parse_usage_stream(&unavailable, Utc::now())
                .unwrap_err()
                .contains("accès aux quotas")
        );
        let no_rows = frame(json!({"rate_limits_available":true,"rate_limits":null}));
        assert!(
            parse_usage_stream(&no_rows, Utc::now())
                .unwrap_err()
                .contains("récente")
        );
        for payload in [
            json!({"rate_limits_available":true,"rate_limits":{"five_hour":{"utilization":42}}}),
            json!({"rate_limits_available":true,"rate_limits":{"limits":[]}}),
            json!({"rate_limits_available":true,"rate_limits":{"limits":[{"kind":"weekly_all","group":"weekly","percent":101}]}}),
            json!({"rate_limits_available":true,"rate_limits":{"limits":[{"kind":"weekly_all","group":"weekly","percent":32,"resets_at":"bad"}]}}),
        ] {
            assert!(parse_usage_stream(&frame(payload), Utc::now()).is_err());
        }
        assert!(parse_usage_stream(b"unexpected stdout\n", Utc::now()).is_err());
    }

    #[test]
    fn auth_requires_subscription_identity_and_does_not_expose_it() {
        let profile = br#"{"loggedIn":true,"authMethod":"claude.ai","email":"fixture@example.invalid","orgId":"example"}"#;
        let id = identity(profile, true, "salt").unwrap();
        assert_eq!(id.len(), 64);
        assert_ne!(id, identity(profile, true, "another-salt").unwrap());
        assert!(identity(profile, false, "salt").is_err());
        assert!(identity(br#"{"loggedIn":true,"authMethod":"api_key"}"#, true, "salt").is_err());
    }

    #[tokio::test]
    #[ignore = "Explicit opt-in Claude Code subscription quota read; uses the current native CLI session"]
    async fn live_read_only() {
        let source = Source {
            id: "live-claude".into(),
            label: "Local".into(),
            enabled: true,
            binary: String::new(),
            codex_home: None,
            provider: "claude".into(),
            profile_dir: None,
            hub_source_id: None,
        };
        let result = collect(
            &source,
            "ephemeral-live-claude-smoke",
            30,
            &CancellationToken::new(),
        )
        .await;
        for quota in result.expect("Claude subscription read failed").1 {
            println!(
                "{} {}: {:.2}% used, reset {}",
                quota.bucket,
                quota.window,
                quota.used_percent,
                quota
                    .resets_at
                    .map(|value| value.to_rfc3339())
                    .as_deref()
                    .unwrap_or("unknown")
            );
        }
    }
}
