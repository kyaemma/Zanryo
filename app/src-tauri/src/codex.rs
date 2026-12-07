//! Read-only app-server client. Account material never leaves this module.
use crate::model::{QuotaWindow, Result, Source, valid_id};
use chrono::{TimeZone, Utc};
use hmac::{Hmac, Mac};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::Sha256;
use std::{collections::BTreeMap, path::PathBuf, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{ChildStdin, ChildStdout, Command},
};
use tokio_util::sync::CancellationToken;

struct Rpc {
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}
impl Rpc {
    async fn request(&mut self, id: u32, method: &str, params: Value) -> Result<Value> {
        self.send(json!({"id":id,"method":method,"params":params}))
            .await?;
        for _ in 0..1000 {
            let mut line = Vec::new();
            (&mut self.output)
                .take(1_048_577)
                .read_until(b'\n', &mut line)
                .await
                .map_err(|_| "Lecture Codex impossible.")?;
            if line.is_empty() || line.len() > 1_048_576 {
                return Err("Réponse Codex absente ou trop volumineuse.".into());
            }
            let v: Value =
                serde_json::from_slice(&line).map_err(|_| "Protocole Codex invalide.")?;
            if v.get("id").and_then(Value::as_u64) != Some(u64::from(id)) {
                continue;
            }
            if v.get("error").is_some_and(|v| !v.is_null()) {
                return Err("Codex refuse la lecture : vérifiez la session existante et la version de la CLI.".into());
            }
            return v
                .get("result")
                .filter(|v| !v.is_null())
                .cloned()
                .ok_or("Réponse Codex vide.".into());
        }
        Err("Trop de notifications Codex ; lecture abandonnée.".into())
    }
    async fn send(&mut self, v: Value) -> Result<()> {
        let mut data = serde_json::to_vec(&v).map_err(|_| "Requête Codex invalide.")?;
        data.push(b'\n');
        self.input
            .write_all(&data)
            .await
            .map_err(|_| "Écriture Codex impossible.".into())
    }
}

pub fn binary(source: &Source) -> Result<PathBuf> {
    if !source.binary.is_empty() {
        let p = PathBuf::from(&source.binary);
        if p.extension().is_some_and(|e| {
            e.eq_ignore_ascii_case("cmd")
                || e.eq_ignore_ascii_case("bat")
                || e.eq_ignore_ascii_case("ps1")
        }) {
            return Err("Shim shell non pris en charge. Choisissez le vrai codex.exe de l’installation, pas codex.cmd/.bat/.ps1.".into());
        }
        return Ok(p);
    }
    let name = if cfg!(windows) { "codex.exe" } else { "codex" };
    if let Some(paths) = std::env::var_os("PATH") {
        for folder in std::env::split_paths(&paths) {
            let p = folder.join(name);
            if p.is_file() {
                return Ok(p);
            }
        }
    }
    #[cfg(windows)]
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let root = PathBuf::from(local).join("OpenAI/Codex/bin");
        let mut entries: Vec<_> = std::fs::read_dir(root)
            .into_iter()
            .flatten()
            .flatten()
            .collect();
        entries.sort_by_key(|e| std::cmp::Reverse(e.metadata().and_then(|m| m.modified()).ok()));
        for entry in entries {
            let p = entry.path().join(name);
            if p.is_file() {
                return Ok(p);
            }
        }
    }
    Err("CLI Codex absente : installez-la puis sélectionnez le binaire natif dans la source. Aucune connexion automatique.".into())
}

// Experimental workspaceRouting is deliberately isolated here. Fail closed when unavailable.
fn identity(v: &Value, salt: &str) -> Result<String> {
    let account = &v["account"];
    if account["type"] != "chatgpt" {
        return Err("Session ChatGPT Codex absente (ou compte API). Authentifiez la CLI vous-même avant de rafraîchir.".into());
    }
    let email = account["email"].as_str().filter(|s| !s.trim().is_empty());
    let workspace = v["workspaceRouting"]["chatgptAccountId"]
        .as_str()
        .filter(|s| !s.trim().is_empty());
    let (Some(email), Some(workspace)) = (email, workspace) else {
        return Err("Identité non vérifiable : compte et workspace requis (champ expérimental workspaceRouting).".into());
    };
    let mut mac =
        Hmac::<Sha256>::new_from_slice(salt.as_bytes()).map_err(|_| "Empreinte impossible.")?;
    mac.update(&serde_json::to_vec(&(email, workspace)).map_err(|_| "Identité invalide.")?);
    Ok(format!("{:x}", mac.finalize().into_bytes()))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Window {
    used_percent: Option<f64>,
    window_duration_mins: Option<u32>,
    resets_at: Option<i64>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Bucket {
    limit_id: Option<String>,
    primary: Option<Window>,
    secondary: Option<Window>,
}
pub fn parse_limits(v: Value) -> Result<Vec<QuotaWindow>> {
    let mut buckets: BTreeMap<String, Bucket> =
        if let Some(map) = v.get("rateLimitsByLimitId").filter(|m| !m.is_null()) {
            serde_json::from_value(map.clone()).map_err(|_| "Buckets Codex invalides.")?
        } else if let Some(single) = v.get("rateLimits").filter(|m| !m.is_null()) {
            let b: Bucket =
                serde_json::from_value(single.clone()).map_err(|_| "Quota Codex invalide.")?;
            if b.limit_id.as_ref().is_some_and(|s| s != "codex") {
                return Err("Bucket historique ambigu.".into());
            }
            BTreeMap::from([("codex".into(), b)])
        } else {
            BTreeMap::new()
        };
    let mut out = vec![];
    for (bucket, b) in &mut buckets {
        if !valid_id(bucket) || b.limit_id.as_ref().is_some_and(|s| s != bucket) {
            return Err("Identité de bucket invalide.".into());
        }
        for (name, w) in [
            ("primary", b.primary.take()),
            ("secondary", b.secondary.take()),
        ] {
            let Some(w) = w else {
                continue;
            };
            let (Some(used), Some(minutes)) = (w.used_percent, w.window_duration_mins) else {
                // Unknown remains unknown; do not turn missing percentages into zero.
                continue;
            };
            let resets_at = match w.resets_at {
                Some(v) if v > 0 => Some(
                    Utc.timestamp_opt(v, 0)
                        .single()
                        .ok_or("Date de reset invalide.")?,
                ),
                _ => None,
            };
            let window = QuotaWindow {
                bucket: bucket.clone(),
                window: name.into(),
                kind: "subscription".into(),
                window_minutes: Some(minutes),
                used_percent: used,
                resets_at,
            };
            if !window.validate(Utc::now()) {
                return Err("Fenêtre Codex invalide.".into());
            }
            out.push(window);
        }
    }
    if out.is_empty() || out.len() > 32 {
        return Err(
            "Aucune fenêtre de quota d’abonnement exploitable (ou trop de fenêtres).".into(),
        );
    }
    Ok(out)
}

pub async fn collect(
    source: &Source,
    salt: &str,
    timeout: u32,
    cancel: &CancellationToken,
) -> Result<(String, Vec<QuotaWindow>)> {
    let path = binary(source)?;
    let mut command = Command::new(path);
    command
        .args(["app-server", "--listen", "stdio://"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    if let Some(home) = &source.codex_home {
        command.env("CODEX_HOME", home);
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, CREATE_SUSPENDED};
        command.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
    }
    #[cfg(target_os = "linux")]
    command.process_group(0);
    let mut child = command.spawn().map_err(
        |_| "Impossible de démarrer Codex. Vérifiez le chemin du binaire natif et ses permissions.",
    )?;
    let group = match crate::claude::ProcessGroup::new(&child) {
        Ok(group) => group,
        Err(_) => {
            let _ = child.start_kill();
            let _ = tokio::time::timeout(Duration::from_secs(1), child.wait()).await;
            return Err("Isolation du processus Codex indisponible.".into());
        }
    };
    #[cfg(windows)]
    if let Err(error) = resume_isolated_child(&child) {
        drop(group);
        let _ = tokio::time::timeout(Duration::from_secs(1), child.wait()).await;
        return Err(error);
    }
    let input = child.stdin.take().ok_or("Codex stdin indisponible.")?;
    let output = BufReader::new(child.stdout.take().ok_or("Codex stdout indisponible.")?);
    let mut rpc = Rpc { input, output };
    let work = async {
        rpc.request(1, "initialize", json!({"clientInfo":{"name":"zanryo_desktop","title":"Zanryo","version":"0.1.0"},"capabilities":{"experimentalApi":true}})).await?;
        rpc.send(json!({"method":"initialized"})).await?;
        let before = identity(
            &rpc.request(2, "account/read", json!({"refreshToken":false}))
                .await?,
            salt,
        )?;
        let limits = rpc
            .request(3, "account/rateLimits/read", json!(null))
            .await?;
        let after = identity(
            &rpc.request(4, "account/read", json!({"refreshToken":false}))
                .await?,
            salt,
        )?;
        if before != after {
            return Err("Identité modifiée pendant la lecture ; mesure refusée.".into());
        }
        // Newer CLIs may explicitly associate a usage response with its workspace.
        if let Some(account) = limits["accountId"].as_str() {
            let current = rpc
                .request(5, "account/read", json!({"refreshToken":false}))
                .await?;
            if identity(&current, salt)? != before
                || current["workspaceRouting"]["chatgptAccountId"].as_str() != Some(account)
            {
                return Err(
                    "Le workspace des quotas ne correspond pas au compte actif ; mesure refusée."
                        .into(),
                );
            }
        }
        Ok((before, parse_limits(limits)?))
    };
    let result = tokio::select! {
        _ = cancel.cancelled() => Err("Collecte annulée à la fermeture.".into()),
        result = tokio::time::timeout(Duration::from_secs(u64::from(timeout)), work) => result.unwrap_or_else(|_| Err("Délai de collecte Codex dépassé ; dernière mesure conservée.".into())),
    };
    // Terminate the group before the leader is reaped and its ID can be reused.
    drop(group);
    let _ = child.start_kill();
    let _ = tokio::time::timeout(Duration::from_secs(1), child.wait()).await;
    result
}

#[cfg(windows)]
fn resume_isolated_child(child: &tokio::process::Child) -> Result<()> {
    use std::{
        mem,
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    };
    use windows_sys::Win32::{
        Foundation::{ERROR_NO_MORE_FILES, INVALID_HANDLE_VALUE},
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First,
                Thread32Next,
            },
            Threading::{
                GetProcessIdOfThread, OpenThread, ResumeThread, THREAD_QUERY_LIMITED_INFORMATION,
                THREAD_SUSPEND_RESUME,
            },
        },
    };

    let error = "Le processus Codex isolé n’a pas pu être démarré.";
    let pid = child.id().ok_or(error)?;
    // SAFETY: This creates an owned read-only snapshot of threads in the system.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(error.into());
    }
    // SAFETY: The successful snapshot call returned a new handle.
    let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot) };
    let mut entry = THREADENTRY32 {
        dwSize: mem::size_of::<THREADENTRY32>() as u32,
        ..Default::default()
    };
    // SAFETY: The snapshot and the initialized output buffer are valid.
    if unsafe { Thread32First(snapshot.as_raw_handle(), &mut entry) } == 0 {
        return Err(error.into());
    }
    let mut initial = None;
    loop {
        if entry.dwSize
            < (mem::offset_of!(THREADENTRY32, th32OwnerProcessID) + mem::size_of::<u32>()) as u32
        {
            return Err(error.into());
        }
        if entry.th32OwnerProcessID == pid && initial.replace(entry.th32ThreadID).is_some() {
            return Err(error.into());
        }
        entry.dwSize = mem::size_of::<THREADENTRY32>() as u32;
        // SAFETY: The same valid snapshot and buffer are reused for the next entry.
        if unsafe { Thread32Next(snapshot.as_raw_handle(), &mut entry) } == 0 {
            if std::io::Error::last_os_error().raw_os_error() != Some(ERROR_NO_MORE_FILES as i32) {
                return Err(error.into());
            }
            break;
        }
    }

    // SAFETY: OpenThread returns a new handle with only query and resume rights.
    let thread = unsafe {
        OpenThread(
            THREAD_QUERY_LIMITED_INFORMATION | THREAD_SUSPEND_RESUME,
            0,
            initial.ok_or(error)?,
        )
    };
    if thread.is_null() {
        return Err(error.into());
    }
    // SAFETY: The successful OpenThread returned a new handle.
    let thread = unsafe { OwnedHandle::from_raw_handle(thread) };
    // SAFETY: Re-check ownership on the open handle before resuming the sole thread
    // of our still-owned child, which was created suspended and is now in the job.
    let resumed = unsafe {
        GetProcessIdOfThread(thread.as_raw_handle()) == pid
            && ResumeThread(thread.as_raw_handle()) == 1
    };
    if resumed { Ok(()) } else { Err(error.into()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn buckets_unknown_and_legacy() {
        let fixture = json!({"rateLimitsByLimitId":{"codex":{"limitId":"codex","primary":{"usedPercent":12.5,"windowDurationMins":300},"secondary":{"usedPercent":null,"windowDurationMins":10080}}},"rateLimits":{"primary":{"usedPercent":99,"windowDurationMins":1}}});
        let w = parse_limits(fixture).unwrap();
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].used_percent, 12.5);
        assert_eq!(w[0].resets_at, None);
        assert!(parse_limits(json!({"rateLimitsByLimitId":{},"rateLimits":{"primary":{"usedPercent":0,"windowDurationMins":1}}})).is_err());
        assert!(
            parse_limits(
                json!({"rateLimits":{"primary":{"usedPercent":101,"windowDurationMins":1}}})
            )
            .is_err()
        );
        assert!(
            parse_limits(
                json!({"rateLimits":{"primary":{"usedPercent":0,"windowDurationMins":1}}})
            )
            .is_ok()
        );
    }
    #[test]
    fn identity_requires_workspace_and_separates_accounts() {
        let a = json!({"account":{"type":"chatgpt","email":"fixture@example.invalid"},"workspaceRouting":{"chatgptAccountId":"workspace-test"}});
        let x = identity(&a, "salt-one").unwrap();
        assert_eq!(x.len(), 64);
        assert!(!x.contains("fixture"));
        assert_ne!(x, identity(&a, "salt-two").unwrap());
        assert!(identity(&json!({"account":{"type":"apiKey"}}), "salt").is_err());
        assert!(
            identity(
                &json!({"account":{"type":"chatgpt","email":"fixture@example.invalid"}}),
                "salt"
            )
            .is_err()
        );
    }
    #[tokio::test]
    async fn missing_cli_is_explicit() {
        let source = Source {
            id: "test".into(),
            label: "Test".into(),
            enabled: true,
            binary: "Z:/missing/zanryo-test-codex.exe".into(),
            codex_home: None,
            provider: "codex".into(),
            profile_dir: None,
            hub_source_id: None,
        };
        assert!(
            collect(&source, "salt", 1, &CancellationToken::new())
                .await
                .unwrap_err()
                .contains("démarrer")
        );
    }
    #[cfg(any(windows, target_os = "linux"))]
    #[tokio::test]
    async fn codex_stops_descendants_on_timeout_and_cancellation() {
        let directory = tempfile::tempdir().unwrap();
        let executable = directory.path().join(if cfg!(windows) {
            "codex-tree.exe"
        } else {
            "codex-tree"
        });
        let fixture =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/codex_tree.rs");
        assert!(
            std::process::Command::new("rustc")
                .arg(fixture)
                .args(["--edition", "2024", "-o"])
                .arg(&executable)
                .status()
                .unwrap()
                .success()
        );

        for cancelled in [false, true] {
            let home = tempfile::tempdir().unwrap();
            let unrelated = tempfile::tempdir().unwrap();
            let source = Source {
                id: "process-tree".into(),
                label: "Codex process tree fixture".into(),
                enabled: true,
                binary: executable.to_string_lossy().into_owned(),
                codex_home: Some(home.path().to_string_lossy().into_owned()),
                provider: "codex".into(),
                profile_dir: None,
                hub_source_id: None,
            };
            let mut unrelated_process = Command::new(&executable)
                .arg("descendant")
                .env("CODEX_HOME", unrelated.path())
                .kill_on_drop(true)
                .spawn()
                .unwrap();
            let cancellation = CancellationToken::new();
            let control = cancellation.clone();
            let collection = tokio::spawn(async move {
                collect(
                    &source,
                    "fixture-salt",
                    if cancelled { 5 } else { 1 },
                    &control,
                )
                .await
            });
            let wait_for = |path: PathBuf| async move {
                tokio::time::timeout(Duration::from_secs(2), async {
                    while !path.is_file() {
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    }
                })
                .await
                .expect("fixture did not start or complete");
            };
            wait_for(home.path().join("ready")).await;
            wait_for(unrelated.path().join("ready")).await;
            if cancelled {
                cancellation.cancel();
            }
            let error = collection.await.unwrap().unwrap_err();
            std::fs::write(unrelated.path().join("release"), []).unwrap();
            std::fs::write(home.path().join("release"), []).unwrap();
            wait_for(unrelated.path().join("continued")).await;
            assert!(unrelated_process.wait().await.unwrap().success());
            let continued = home.path().join("continued");
            let result = tokio::time::timeout(Duration::from_millis(400), async {
                while !continued.is_file() {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await;
            assert!(
                result.is_err(),
                "Codex descendant survived, cancellation={cancelled}"
            );
            assert!(error.contains(if cancelled { "annulée" } else { "Délai" }));
        }
    }

    #[tokio::test]
    #[ignore = "Explicit opt-in read-only local authenticated Codex smoke"]
    async fn live_read_only() {
        let source = Source {
            id: "live".into(),
            label: "Local".into(),
            enabled: true,
            binary: String::new(),
            codex_home: None,
            provider: "codex".into(),
            profile_dir: None,
            hub_source_id: None,
        };
        let (_, windows) = collect(
            &source,
            "ephemeral-live-smoke-salt",
            30,
            &CancellationToken::new(),
        )
        .await
        .unwrap();
        assert!(!windows.is_empty());
        println!(
            "Read-only live Codex: {} verified subscription windows; identity and values withheld.",
            windows.len()
        );
    }
}
