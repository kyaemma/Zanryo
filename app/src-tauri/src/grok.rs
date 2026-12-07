//! Read-only Grok ACP billing client. No model session is created.
use crate::model::{QuotaWindow, Result, Source};
use chrono::{DateTime, Utc};
use hmac::{Hmac, Mac};
use serde_json::{Value, json};
use sha2::Sha256;
use std::{path::PathBuf, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
};
use tokio_util::sync::CancellationToken;

struct Rpc {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}
impl Rpc {
    async fn request(&mut self, id: u32, method: &str, params: Value) -> Result<Value> {
        let mut bytes =
            serde_json::to_vec(&json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))
                .map_err(|_| "Requête Grok invalide.")?;
        bytes.push(b'\n');
        self.input
            .write_all(&bytes)
            .await
            .map_err(|_| "Écriture Grok impossible.")?;
        for _ in 0..100 {
            let mut line = Vec::new();
            (&mut self.output)
                .take(1_048_577)
                .read_until(b'\n', &mut line)
                .await
                .map_err(|_| "Lecture Grok impossible.")?;
            if line.is_empty() || line.len() > 1_048_576 {
                return Err("Réponse Grok absente ou trop volumineuse.".into());
            }
            let v: Value = serde_json::from_slice(&line).map_err(|_| "Protocole Grok invalide.")?;
            if v.get("id").and_then(Value::as_u64) != Some(id.into()) {
                continue;
            }
            if let Some(err) = v.get("error").filter(|v| !v.is_null()) {
                return Err(if err.get("code").and_then(Value::as_i64) == Some(-32601) {
                    "Méthode Grok non prise en charge par cette version."
                } else {
                    "Lecture Grok refusée : vérifiez la session et la version CLI."
                }
                .into());
            }
            return v
                .get("result")
                .filter(|v| !v.is_null())
                .cloned()
                .ok_or("Réponse Grok vide.".into());
        }
        Err("Trop de notifications Grok.".into())
    }
}

fn identity(v: &Value, salt: &str) -> Result<String> {
    if v.get("methodId").is_none_or(Value::is_null) {
        return Err("Session Grok.com absente ou expirée dans ce profil.".into());
    }
    if v["methodId"] != "cached_token" {
        return Err("Session Grok.com requise ; authentification API ou inconnue refusée.".into());
    }
    let principal = v["principalId"]
        .as_str()
        .filter(|s| !s.trim().is_empty() && s.len() <= 1024)
        .ok_or("Identité Grok indisponible.")?;
    let team = v["teamId"].as_str().unwrap_or("");
    if team.len() > 1024 {
        return Err("Identité Grok invalide.".into());
    }
    let mut mac =
        Hmac::<Sha256>::new_from_slice(salt.as_bytes()).map_err(|_| "Empreinte impossible.")?;
    mac.update(&serde_json::to_vec(&("grok", principal, team)).map_err(|_| "Identité invalide.")?);
    Ok(format!("{:x}", mac.finalize().into_bytes()))
}

pub fn parse_limits(v: Value) -> Result<Vec<QuotaWindow>> {
    let config = v
        .get("config")
        .and_then(Value::as_object)
        .ok_or("Quota Grok indisponible.")?;
    let used = config
        .get("creditUsagePercent")
        .and_then(Value::as_f64)
        .filter(|n| n.is_finite() && (0.0..=100.0).contains(n))
        .ok_or("Pourcentage Grok indisponible ou invalide.")?;
    let period = config.get("currentPeriod");
    let name = match period.and_then(|p| p.get("type")).and_then(Value::as_str) {
        Some("USAGE_PERIOD_TYPE_WEEKLY") => "weekly",
        Some("USAGE_PERIOD_TYPE_MONTHLY") => "monthly",
        _ => "period",
    };
    let date = |key: &str| {
        period
            .and_then(|p| p.get(key))
            .and_then(Value::as_str)
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            .map(|v| v.with_timezone(&Utc))
    };
    let start = date("start");
    let end = date("end");
    let minutes = match (start, end) {
        (Some(a), Some(b)) => {
            let delta = b.signed_duration_since(a);
            let secs = delta.num_seconds();
            if secs > 0
                && secs % 60 == 0
                && delta == chrono::Duration::seconds(secs)
                && secs / 60 <= 5_256_000
            {
                Some((secs / 60) as u32)
            } else {
                None
            }
        }
        _ => None,
    };
    let window = QuotaWindow {
        bucket: "grok_included".into(),
        window: name.into(),
        kind: "subscription".into(),
        window_minutes: minutes,
        used_percent: used,
        resets_at: end,
    };
    if !window.validate(Utc::now()) {
        return Err("Fenêtre Grok invalide.".into());
    }
    Ok(vec![window])
}

pub fn binary(source: &Source) -> Result<PathBuf> {
    if !source.binary.is_empty() {
        let p = PathBuf::from(&source.binary);
        if p.extension().is_some_and(|e| {
            e.eq_ignore_ascii_case("cmd")
                || e.eq_ignore_ascii_case("bat")
                || e.eq_ignore_ascii_case("ps1")
        }) {
            return Err("Choisissez le binaire Grok natif, pas un script shell.".into());
        }
        return Ok(p);
    }
    let name = if cfg!(windows) { "grok.exe" } else { "grok" };
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let p = dir.join(name);
            if p.is_file() {
                return Ok(p);
            }
        }
    }
    if let Some(home) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) {
        let p = PathBuf::from(home).join(".grok").join("bin").join(name);
        if p.is_file() {
            return Ok(p);
        }
    }
    Err("CLI Grok absente : installez-la et authentifiez-la vous-même.".into())
}

pub async fn collect(
    source: &Source,
    salt: &str,
    timeout: u32,
    cancel: &CancellationToken,
) -> Result<(String, Vec<QuotaWindow>)> {
    let binary = binary(source)?
        .canonicalize()
        .map_err(|_| "Exécutable Grok Build indisponible.")?;
    let work = tempfile::tempdir().map_err(|_| "Répertoire de collecte Grok indisponible.")?;
    let mut cmd = Command::new(binary);
    cmd.args(["agent", "--no-leader", "stdio"])
        .current_dir(work.path())
        .env("GROK_DISABLE_AUTOUPDATER", "1")
        .env_remove("XAI_API_KEY")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    if let Some(home) = &source.profile_dir {
        cmd.env("GROK_HOME", home);
    }
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    #[cfg(target_os = "linux")]
    cmd.process_group(0);
    let mut child = cmd.spawn().map_err(|_| "Impossible de démarrer Grok.")?;
    let group = match crate::claude::ProcessGroup::new(&child) {
        Ok(group) => group,
        Err(_) => {
            let _ = child.kill().await;
            return Err("Isolation du processus Grok indisponible.".into());
        }
    };
    let input = child.stdin.take().ok_or("Grok stdin indisponible.")?;
    let output = BufReader::new(child.stdout.take().ok_or("Grok stdout indisponible.")?);
    let mut rpc = Rpc {
        child,
        input,
        output,
    };
    let work = async {
        rpc.request(1, "initialize", json!({"protocolVersion":1,"clientCapabilities":{"fs":{"readTextFile":false,"writeTextFile":false},"terminal":false},"clientInfo":{"name":"zanryo","version":"0.1.0"}})).await?;
        let before = identity(&rpc.request(2, "_x.ai/auth/info", json!({})).await?, salt)?;
        let billing = rpc.request(3, "_x.ai/billing", json!({})).await?;
        let after = identity(&rpc.request(4, "_x.ai/auth/info", json!({})).await?, salt)?;
        if before != after {
            return Err("Identité Grok modifiée pendant la collecte.".into());
        }
        Ok((before, parse_limits(billing)?))
    };
    let result = tokio::select! { _ = cancel.cancelled() => Err("Collecte Grok annulée.".into()), r = tokio::time::timeout(Duration::from_secs(timeout.into()), work) => r.unwrap_or_else(|_| Err("Délai Grok dépassé.".into())) };
    drop(group);
    let _ = rpc.child.kill().await;
    let _ = rpc.child.wait().await;
    result
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::OnceLock;

    #[tokio::test]
    #[ignore = "explicit opt-in: reads the signed-in Grok subscription"]
    async fn live_read_only() {
        let source = Source {
            id: "live-grok".into(),
            label: "Grok".into(),
            enabled: true,
            binary: String::new(),
            codex_home: None,
            provider: "grok".into(),
            profile_dir: None,
            hub_source_id: None,
        };
        match collect(
            &source,
            "temporary-test-salt",
            30,
            &CancellationToken::new(),
        )
        .await
        {
            Ok((_, windows)) => {
                for w in windows {
                    println!(
                        "bucket={} window={} used_percent={} duration_minutes={:?} reset={:?}",
                        w.bucket, w.window, w.used_percent, w.window_minutes, w.resets_at
                    );
                }
            }
            Err(err) => panic!("Grok read failed: {err}"),
        }
    }

    pub(crate) fn fixture_binary() -> &'static std::path::Path {
        static BINARY: OnceLock<(tempfile::TempDir, PathBuf)> = OnceLock::new();
        &BINARY.get_or_init(|| {
            let dir = tempfile::Builder::new().prefix("grok fixture ").tempdir().unwrap();
            let src = dir.path().join("fixture.rs");
            let binary = dir.path().join(if cfg!(windows) { "grok-test.exe" } else { "grok-test" });
            std::fs::write(&src, r###"
use std::{env,fs,io::{self,BufRead,Write},path::PathBuf,time::Duration};
fn main() {
    let home = PathBuf::from(env::var_os("GROK_HOME").unwrap());
    if env::args().nth(1).as_deref() == Some("descendant") { std::thread::sleep(Duration::from_secs(2)); fs::write(home.join("escaped"), "alive").unwrap(); return; }
    let mode = fs::read_to_string(home.join("mode")).unwrap_or_default();
    eprintln!("PRIVATE_STDERR_FIXTURE");
    if mode == "timeout" { std::thread::sleep(Duration::from_secs(5)); return; }
    if mode == "large" { println!("{}", "x".repeat(1_048_577)); return; }
    let stdin=io::stdin();
    let mut calls=fs::File::create(home.join("calls")).unwrap();
    for line in stdin.lock().lines() {
        let line=line.unwrap(); writeln!(calls,"{line}").unwrap(); calls.flush().unwrap();
        if mode == "descendant" {
            let child=std::process::Command::new(env::current_exe().unwrap()).arg("descendant").stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap();
            fs::write(home.join("child-started"), child.id().to_string()).unwrap();
            std::thread::sleep(Duration::from_secs(5)); return;
        }
        let (id, result) = if line.contains("\"method\":\"initialize\"") { (1,"{}") }
        else if line.contains("\"method\":\"_x.ai/auth/info\"") {
            if line.contains("\"id\":2") { (2,r#"{"methodId":"cached_token","principalId":"p"}"#) }
            else { (4,r#"{"methodId":"cached_token","principalId":"p"}"#) }
        } else if line.contains("\"method\":\"_x.ai/billing\"") {
            if mode == "missing" { println!("{{\"jsonrpc\":\"2.0\",\"id\":3,\"error\":{{\"code\":-32601,\"message\":\"PRIVATE_REMOTE_FIXTURE\"}}}}"); continue; }
            if mode == "expired" { println!("{{\"jsonrpc\":\"2.0\",\"id\":3,\"error\":{{\"code\":-32000,\"message\":\"PRIVATE_REMOTE_FIXTURE\"}}}}"); continue; }
            (3,r#"{"config":{"creditUsagePercent":42,"isUnifiedBillingUser":true}}"#)
        } else { std::process::exit(2) };
        println!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{result}}}");
    }
}
"###).unwrap();
            let status = std::process::Command::new("rustc").arg(&src).args(["--edition", "2024", "-o"]).arg(&binary).status().unwrap();
            assert!(status.success());
            (dir, binary)
        }).1
    }

    #[tokio::test]
    async fn native_mock_protocol_and_failures() {
        let dir = tempfile::tempdir().unwrap();
        let source = Source {
            id: "test".into(),
            label: "Grok".into(),
            enabled: true,
            binary: fixture_binary().to_string_lossy().into(),
            codex_home: None,
            provider: "grok".into(),
            profile_dir: Some(dir.path().to_string_lossy().into()),
            hub_source_id: None,
        };
        let cancel = CancellationToken::new();
        let (_, windows) = collect(&source, "salt", 3, &cancel).await.unwrap();
        assert_eq!(windows[0].used_percent, 42.0);
        let calls = std::fs::read_to_string(dir.path().join("calls")).unwrap();
        let methods: Vec<_> = calls
            .lines()
            .map(|l| {
                serde_json::from_str::<Value>(l).unwrap()["method"]
                    .as_str()
                    .unwrap()
                    .to_owned()
            })
            .collect();
        assert_eq!(
            methods,
            [
                "initialize",
                "_x.ai/auth/info",
                "_x.ai/billing",
                "_x.ai/auth/info"
            ]
        );
        for (mode, expected) in [
            ("missing", "non prise en charge"),
            ("expired", "refusée"),
            ("large", "volumineuse"),
            ("timeout", "Délai"),
        ] {
            std::fs::write(dir.path().join("mode"), mode).unwrap();
            let err = collect(&source, "salt", 1, &cancel).await.unwrap_err();
            assert!(err.contains(expected), "{mode}: {err}");
            assert!(
                !err.contains("PRIVATE_STDERR_FIXTURE") && !err.contains("PRIVATE_REMOTE_FIXTURE")
            );
        }
        std::fs::write(dir.path().join("mode"), "descendant").unwrap();
        assert!(collect(&source, "salt", 1, &cancel).await.is_err());
        assert!(dir.path().join("child-started").exists());
        tokio::time::sleep(Duration::from_millis(2300)).await;
        assert!(
            !dir.path().join("escaped").exists(),
            "descendant survived timeout"
        );
    }
    #[test]
    fn quota_and_unknown() {
        let q = parse_limits(json!({"config":{"creditUsagePercent":0.0,"isUnifiedBillingUser":true,"currentPeriod":{"type":"USAGE_PERIOD_TYPE_WEEKLY"}}})).unwrap();
        assert_eq!(q[0].bucket, "grok_included");
        let without_shared = parse_limits(json!({"config":{"creditUsagePercent":0.0}})).unwrap();
        assert_eq!(q[0].bucket, without_shared[0].bucket);
        assert_eq!(q[0].window_minutes, None);
        assert_eq!(q[0].used_percent, 0.0);
        assert!(parse_limits(json!({"config":{}})).is_err());
        assert!(parse_limits(json!({"config":{"creditUsagePercent":101}})).is_err());
    }
    #[test]
    fn identity_requires_subscription_and_principal() {
        let missing = identity(&json!({"methodId":null,"principalId":null}), "salt").unwrap_err();
        assert!(missing.contains("absente ou expirée"));
        assert!(identity(&json!({"methodId":"xai.api_key","principalId":"p"}), "salt").is_err());
        assert!(identity(&json!({"methodId":"cached_token"}), "salt").is_err());
        assert_ne!(
            identity(
                &json!({"methodId":"cached_token","principalId":"p","teamId":"a"}),
                "salt"
            )
            .unwrap(),
            identity(
                &json!({"methodId":"cached_token","principalId":"p","teamId":"b"}),
                "salt"
            )
            .unwrap()
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn collect_with_mock_process() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("grok-mock");
        std::fs::write(&path, r##"#!/bin/sh
while IFS= read -r line; do
 case "$line" in
  *'"id":1'*) printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{}}';;
  *'"id":2'*) printf '%s\n' '{"jsonrpc":"2.0","id":2,"result":{"methodId":"cached_token","principalId":"p"}}';;
  *'"id":3'*) printf '%s\n' '{"jsonrpc":"2.0","id":3,"result":{"config":{"creditUsagePercent":50}}}';;
  *'"id":4'*) printf '%s\n' '{"jsonrpc":"2.0","id":4,"result":{"methodId":"cached_token","principalId":"p"}}';;
 esac
done
"##).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        let source = Source {
            id: "test".into(),
            label: "Grok".into(),
            enabled: true,
            binary: path.to_string_lossy().into(),
            codex_home: None,
            provider: "grok".into(),
            profile_dir: Some(dir.path().to_string_lossy().into()),
            hub_source_id: None,
        };
        let (id, windows) = collect(&source, "salt", 3, &CancellationToken::new())
            .await
            .unwrap();
        assert!(!id.is_empty());
        assert_eq!(windows[0].used_percent, 50.0);
        assert_eq!(windows[0].window_minutes, None);
    }
}
