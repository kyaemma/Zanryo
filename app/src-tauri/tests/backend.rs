// Exercise the native backend without starting a GUI or accessing the OS credential store.
#[path = "../src/activity.rs"]
mod activity;
#[path = "../src/antigravity.rs"]
mod antigravity;
#[path = "../src/claude.rs"]
mod claude;
#[path = "../src/codex.rs"]
mod codex;
#[path = "../src/collectors.rs"]
mod collectors;
#[path = "complete.rs"]
mod complete;
mod configuration;
#[path = "experience.rs"]
mod experience;
#[path = "../src/grok.rs"]
mod grok;
#[path = "../src/hub.rs"]
mod hub;
#[path = "../src/model.rs"]
mod model;
#[path = "multi_providers.rs"]
mod multi_providers;
#[path = "../src/notifications.rs"]
mod notifications;
#[path = "notifications/mod.rs"]
mod notifications_tests;
#[path = "../src/placement.rs"]
mod placement;
#[path = "../src/runtime.rs"]
#[allow(dead_code)]
mod runtime;
#[path = "../src/storage.rs"]
mod storage;

use crate::{
    hub::{Hub, Remote},
    model::*,
    runtime::{Runtime, preview_import},
    storage::Storage,
};
use chrono::Utc;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, OnceLock},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::Mutex,
};
use tokio_util::sync::CancellationToken;

fn source(binary: String, home: Option<String>) -> Source {
    Source {
        id: id(),
        label: "Codex fixture".into(),
        enabled: true,
        binary,
        codex_home: home,
        provider: "codex".into(),
        profile_dir: None,
        hub_source_id: None,
    }
}
fn observation() -> Observation {
    Observation {
        id: id(),
        source_id: "fixture-account".into(),
        label: "Synthetic".into(),
        provider: "codex".into(),
        observed_at: Utc::now(),
        provenance: None,
        identity_kind: None,
        windows: vec![QuotaWindow {
            bucket: "codex".into(),
            window: "primary".into(),
            kind: "subscription".into(),
            window_minutes: Some(300),
            used_percent: 25.0,
            resets_at: None,
        }],
    }
}
fn fixture_binary() -> String {
    static BINARY: OnceLock<(tempfile::TempDir, PathBuf)> = OnceLock::new();
    BINARY
        .get_or_init(|| {
            let dir = tempfile::Builder::new()
                .prefix("zanryo fixture with spaces ")
                .tempdir()
                .unwrap();
            let path = dir.path().join(if cfg!(windows) {
                "codex-stub.exe"
            } else {
                "codex-stub"
            });
            let status = std::process::Command::new("rustc")
                .arg(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/codex_stub.rs"))
                .args(["--edition", "2024", "-o"])
                .arg(&path)
                .status()
                .unwrap();
            assert!(status.success());
            (dir, path)
        })
        .1
        .to_string_lossy()
        .into_owned()
}
fn profile(mode: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("mode"), mode).unwrap();
    dir
}
fn runtime(dir: &tempfile::TempDir) -> Runtime {
    Runtime::test(Storage {
        path: dir.path().join("zanryo-v1.json"),
    })
}

#[test]
fn json_atomic_roundtrip_and_corruption_preserved() {
    let dir = tempfile::tempdir().unwrap();
    let store = Storage {
        path: dir.path().join("state.json"),
    };
    let mut data = store.load().unwrap();
    data.config.sources.push(source(String::new(), None));
    store.save(&data).unwrap();
    assert_eq!(store.load().unwrap().config, data.config);
    data.config.sources[0].label = "Renamed".into();
    store.save(&data).unwrap();
    assert_eq!(store.load().unwrap().config, data.config);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    std::fs::write(&store.path, b"{invalid").unwrap();
    assert!(store.load().is_err());
    assert_eq!(std::fs::read(&store.path).unwrap(), b"{invalid");
    std::fs::write(
        &store.path,
        serde_json::to_vec(&json!({"version":999})).unwrap(),
    )
    .unwrap();
    assert!(store.load().is_err());
}
#[test]
fn freshness_and_retention_are_honest() {
    let mut source = source(String::new(), None);
    let mut record = Record::default();
    assert!(matches!(
        freshness(&source, &record, 15, Utc::now()),
        Freshness::Missing
    ));
    record.latest = Some(observation());
    assert!(matches!(
        freshness(&source, &record, 15, Utc::now()),
        Freshness::Fresh
    ));
    record.error = Some("offline".into());
    assert!(matches!(
        freshness(&source, &record, 15, Utc::now()),
        Freshness::Stale
    ));
    record.error = None;
    source.enabled = false;
    assert!(matches!(
        freshness(&source, &record, 15, Utc::now()),
        Freshness::Stale
    ));
    source.enabled = true;
    record.latest.as_mut().unwrap().observed_at -= chrono::Duration::minutes(31);
    assert!(matches!(
        freshness(&source, &record, 15, Utc::now()),
        Freshness::Stale
    ));
    let mut data = Data {
        history: vec![observation(); 1100],
        ..Default::default()
    };
    data.prune();
    assert_eq!(data.history.len(), 1000);
    data.history[0].observed_at -= chrono::Duration::days(31);
    data.prune();
    assert_eq!(data.history.len(), 999);
}
#[test]
fn reset_freshness_preserves_values_for_multiple_windows() {
    let now = Utc::now();
    let source = source(String::new(), None);
    let mut obs = observation();
    obs.observed_at = now - chrono::Duration::minutes(1);
    let reset = now + chrono::Duration::seconds(1);
    obs.windows[0].resets_at = Some(reset);
    let mut other = obs.windows[0].clone();
    other.window = "secondary".into();
    other.resets_at = None;
    obs.windows.push(other);
    let mut record = Record {
        latest: Some(obs),
        ..Default::default()
    };
    assert!(matches!(
        freshness(&source, &record, 15, now),
        Freshness::Fresh
    ));
    assert!(matches!(
        freshness(&source, &record, 15, reset),
        Freshness::Stale
    ));
    assert!(matches!(
        freshness(&source, &record, 15, reset + chrono::Duration::seconds(1)),
        Freshness::Stale
    ));
    assert_eq!(
        record.latest.as_ref().unwrap().windows[0].used_percent,
        25.0
    );
    record.latest.as_mut().unwrap().observed_at = reset;
    assert!(matches!(
        freshness(&source, &record, 15, reset),
        Freshness::Fresh
    ));
    record.latest.as_mut().unwrap().windows[0].resets_at = None;
    assert!(matches!(
        freshness(&source, &record, 15, reset + chrono::Duration::minutes(31)),
        Freshness::Stale
    ));
}
#[tokio::test]
async fn imported_sources_are_inert_across_restart_until_enabled() {
    let profile = profile("");
    let dir = tempfile::tempdir().unwrap();
    let r = runtime(&dir);
    let src = source(
        fixture_binary(),
        Some(profile.path().to_string_lossy().into_owned()),
    );
    let config = Config {
        sources: vec![src.clone()],
        hub: HubConfig {
            url: "http://127.0.0.1:7007".into(),
            enabled: true,
            sync_enabled: true,
            allow_insecure_local: true,
        },
        ..Default::default()
    };
    r.set_key(KEY_A.into(), false).await.unwrap();
    let text = serde_json::to_string(&config).unwrap();
    assert!(r.import("{invalid", true).await.is_err());
    assert!(r.snapshot().await.has_hub_key);
    r.import(&text, true).await.unwrap();
    let snap = r.snapshot().await;
    assert!(
        !snap.config.sources[0].enabled
            && !snap.config.hub.enabled
            && !snap.config.hub.sync_enabled
            && !snap.has_hub_key
    );
    assert_eq!(snap.config.sources[0].binary, src.binary);
    assert!(
        !std::fs::read_to_string(&r.storage.path)
            .unwrap()
            .contains(KEY_A)
    );
    let restored = Arc::new(runtime(&dir));
    let task = tokio::spawn(restored.clone().run());
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!profile.path().join("calls").exists());
    assert!(restored.refresh(&src.id).await.is_err());
    let mut config = restored.snapshot().await.config;
    config.sources[0].enabled = true;
    restored.save_config(config).await.unwrap();
    restored.refresh(&src.id).await.unwrap();
    assert!(profile.path().join("calls").exists());
    restored.cancel.cancel();
    task.await.unwrap();
}
#[test]
fn import_validation_excludes_secrets_and_versions() {
    let config = Config::default();
    let value = serde_json::to_string(&config).unwrap();
    assert_eq!(preview_import(&value).unwrap(), config);
    let mut secret = json!(config);
    secret["key"] = json!("forbidden");
    assert!(preview_import(&secret.to_string()).is_err());
    secret.as_object_mut().unwrap().remove("key");
    secret["version"] = json!(2);
    assert!(preview_import(&secret.to_string()).is_err());
    assert!(preview_import(&" ".repeat(128 * 1024 + 1)).is_err());
}
#[tokio::test]
async fn corrupt_storage_is_read_only_and_import_requires_confirmation() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("zanryo-v1.json");
    std::fs::write(&path, b"broken").unwrap();
    let r = runtime(&dir);
    assert!(r.snapshot().await.read_only);
    assert!(r.save_config(Config::default()).await.is_err());
    assert!(
        r.import(&serde_json::to_string(&Config::default()).unwrap(), true)
            .await
            .is_err()
    );
    assert_eq!(std::fs::read(path).unwrap(), b"broken");
    let dir = tempfile::tempdir().unwrap();
    let r = runtime(&dir);
    assert!(
        r.import(&serde_json::to_string(&Config::default()).unwrap(), false)
            .await
            .is_err()
    );
}
#[tokio::test]
async fn codex_protocol_identity_duplicates_and_persistence() {
    let profile = profile("");
    let dir = tempfile::tempdir().unwrap();
    let r = runtime(&dir);
    let mut config = Config::default();
    let source = source(
        fixture_binary(),
        Some(profile.path().to_string_lossy().into_owned()),
    );
    config.sources.push(source.clone());
    r.save_config(config.clone()).await.unwrap();
    r.refresh(&source.id).await.unwrap();
    let snap = r.snapshot().await;
    assert!(matches!(snap.sources[0].freshness, Freshness::Fresh));
    assert_eq!(snap.history_count, 1);
    let identity = snap.sources[0].identity.clone();
    let data = std::fs::read_to_string(&r.storage.path).unwrap();
    assert!(!data.contains("synthetic@example.invalid"));
    assert!(!data.contains("fixture-workspace-one"));
    let restored = runtime(&dir);
    assert_eq!(restored.snapshot().await.sources[0].identity, identity);
    let mut duplicate = source.clone();
    duplicate.id = id();
    config.sources.push(duplicate.clone());
    r.save_config(config.clone()).await.unwrap();
    r.refresh(&duplicate.id).await.unwrap();
    assert!(
        r.snapshot().await.sources[1]
            .error
            .as_ref()
            .unwrap()
            .contains("déjà suivie")
    );
    std::fs::write(profile.path().join("mode"), "other").unwrap();
    r.refresh(&source.id).await.unwrap();
    let snap = r.snapshot().await;
    assert!(matches!(snap.sources[0].freshness, Freshness::Stale));
    assert_eq!(snap.sources[0].identity, identity);
    assert!(snap.sources[0].error.as_ref().unwrap().contains("changé"));
    assert_eq!(snap.history_count, 1);
    let calls = std::fs::read_to_string(profile.path().join("calls")).unwrap();
    for line in calls.lines() {
        let v: Value = serde_json::from_str(line).unwrap();
        assert!(matches!(
            v["method"].as_str().unwrap(),
            "initialize" | "initialized" | "account/read" | "account/rateLimits/read"
        ));
    }
}
#[tokio::test]
async fn codex_switch_timeout_cancel_and_sanitized_error() {
    let binary = fixture_binary();
    let cancel = CancellationToken::new();
    let profile = profile("switch");
    let s = source(
        binary.clone(),
        Some(profile.path().to_string_lossy().into_owned()),
    );
    assert!(
        codex::collect(&s, "salt", 3, &cancel)
            .await
            .unwrap_err()
            .contains("modifiée")
    );
    std::fs::write(profile.path().join("mode"), "error").unwrap();
    let error = codex::collect(&s, "salt", 3, &cancel).await.unwrap_err();
    assert!(!error.contains("SENSITIVE"));
    std::fs::write(profile.path().join("mode"), "hang").unwrap();
    assert!(
        codex::collect(&s, "salt", 1, &cancel)
            .await
            .unwrap_err()
            .contains("dépassé")
    );
    let started = std::time::Instant::now();
    let c = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        c.cancel();
    });
    assert!(
        codex::collect(&s, "salt", 10, &cancel)
            .await
            .unwrap_err()
            .contains("annulée")
    );
    assert!(started.elapsed() < Duration::from_secs(2));
}

const KEY_A: &str = "zry_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const KEY_B: &str = "zry_bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
#[derive(Clone, Default)]
struct ResponseGate {
    arrived: Arc<tokio::sync::Notify>,
    release: Arc<tokio::sync::Notify>,
}
#[derive(Default)]
struct MockState {
    requests: Vec<(String, String, Vec<u8>)>,
    events: HashMap<(String, String), Value>,
    alerts: Option<Value>,
    unknown_duration: bool,
    downgrade_on_post: bool,
    fail_read_after_downgrade: bool,
    reject_next_observation: bool,
    fail_next_sources: bool,
    deleted_sources: std::collections::HashSet<String>,
    next_latest: Option<ResponseGate>,
    next_delete: Option<ResponseGate>,
}
struct Mock {
    config: HubConfig,
    state: Arc<Mutex<MockState>>,
    task: tokio::task::JoinHandle<()>,
}
impl Drop for Mock {
    fn drop(&mut self) {
        self.task.abort();
    }
}
async fn mock(mode: &str) -> Mock {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let config = HubConfig {
        url: format!("http://{address}"),
        enabled: true,
        sync_enabled: true,
        allow_insecure_local: true,
    };
    let state = Arc::new(Mutex::new(MockState::default()));
    let shared = state.clone();
    let mode = mode.to_string();
    let task = tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let shared = shared.clone();
            let mode = mode.clone();
            tokio::spawn(async move {
                let mut bytes = vec![];
                let mut buf = [0; 4096];
                let (header_end, len) = loop {
                    let n = stream.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    bytes.extend_from_slice(&buf[..n]);
                    if let Some(end) = bytes.windows(4).position(|s| s == b"\r\n\r\n") {
                        let header = String::from_utf8_lossy(&bytes[..end]).to_lowercase();
                        let len = header
                            .lines()
                            .find_map(|line| {
                                line.strip_prefix("content-length: ")
                                    .and_then(|s| s.parse::<usize>().ok())
                            })
                            .unwrap_or(0);
                        break (end + 4, len);
                    }
                };
                while bytes.len() < header_end + len {
                    let n = stream.read(&mut buf).await.unwrap();
                    if n == 0 {
                        return;
                    }
                    bytes.extend_from_slice(&buf[..n]);
                }
                let header = String::from_utf8_lossy(&bytes[..header_end]);
                let route = header.lines().next().unwrap().to_string();
                let key = header
                    .lines()
                    .find_map(|line| {
                        line.to_lowercase()
                            .starts_with("authorization: bearer ")
                            .then(|| line[22..].trim().to_string())
                    })
                    .unwrap_or_default();
                let body = bytes[header_end..].to_vec();
                let mut state = shared.lock().await;
                state
                    .requests
                    .push((route.clone(), key.clone(), body.clone()));
                let (status, body, extra) = if mode == "401" || (key != KEY_A && key != KEY_B) {
                    (401, "{}".to_string(), "")
                } else if mode == "redirect" {
                    (
                        302,
                        "{}".to_string(),
                        "Location: http://127.0.0.1:1/steal\r\n",
                    )
                } else if mode == "managed" || mode == "experience" {
                    if route.starts_with("POST /v1/codex-sources ") {
                        (201, r#"{"id":"fixture","label":"Fixture","provider":"codex","origin":"hub"}"#.into(), "")
                    } else if route.starts_with("GET /v1/codex-sources/fixture ") {
                        (200, r#"{"id":"fixture","label":"Fixture","provider":"codex","origin":"hub","login":{"state":"idle"}}"#.into(), "")
                    } else if route.starts_with("POST /v1/codex-sources/fixture/login ") {
                        assert!(body.is_empty());
                        (202, r#"{"state":"starting"}"#.into(), "")
                    } else if route.starts_with("GET /v1/codex-sources/fixture/login ") {
                        let count = state.requests.iter().filter(|r| r.0 == route).count();
                        let response = match count {
                            1 => {
                                r#"{"state":"pending","verification_url":"https://auth.openai.com/codex/device","user_code":"ABCD-EFGH","expires_at":"2026-10-28T12:15:00Z"}"#
                            }
                            2 => r#"{"state":"succeeded"}"#,
                            _ => r#"{"state":"expired"}"#,
                        };
                        (200, response.into(), "")
                    } else if route.starts_with("DELETE /v1/codex-sources/fixture/login ") {
                        (200, r#"{"state":"cancelled"}"#.into(), "")
                    } else if route.contains("/v1/alert-settings ") {
                        let mut settings = state.alerts.clone().unwrap_or(json!({"source":"space","threshold":80,"discord_configured":true,"telegram_configured":true}));
                        if mode == "experience" && state.alerts.is_none() {
                            settings["discord_format"] = json!("text");
                            settings["source_rules_supported"] = json!(true);
                            settings["activity_supported"] = json!(true);
                        }
                        if route.starts_with("PATCH ") {
                            let patch: Value = serde_json::from_slice(&body).unwrap();
                            if let Some(v) = patch.get("threshold") {
                                settings["threshold"] = v.clone();
                            }
                            if let Some(v) = patch.get("discord_format") {
                                settings["discord_format"] = v.clone();
                            }
                            if let Some(v) = patch.get("discord_webhook") {
                                settings["discord_configured"] = json!(!v.is_null());
                            }
                            if let Some(v) = patch.get("telegram") {
                                settings["telegram_configured"] = json!(!v.is_null());
                            }
                            state.alerts = Some(settings.clone());
                        }
                        (200, settings.to_string(), "")
                    } else if mode == "experience" && route.contains("/v1/source-alert-rules") {
                        let rules = if route.starts_with("PUT ") {
                            format!("[{}]", String::from_utf8(body).unwrap())
                        } else {
                            "[]".into()
                        };
                        (200, rules, "")
                    } else if mode == "experience" && route.starts_with("GET /v1/activity ") {
                        (
                            200,
                            json!({"started_at":Utc::now(),"events":[]}).to_string(),
                            "",
                        )
                    } else {
                        (404, "{}".into(), "")
                    }
                } else if mode == "invalid" {
                    (200, "not json sensitive".into(), "")
                } else if mode == "oversized" {
                    (200, "x".repeat(2 * 1024 * 1024 + 1), "")
                } else if mode == "unexpected" {
                    (201, "{}".into(), "")
                } else if mode == "429" {
                    (429, "secret".into(), "")
                } else if mode == "400" || mode == "404" {
                    (mode.parse::<u16>().unwrap(), "{}".into(), "")
                } else if mode == "conflict" {
                    (409, "secret".into(), "")
                } else if [
                    "get408",
                    "get429",
                    "latest408",
                    "latest429",
                    "post408",
                    "post429",
                ]
                .contains(&mode.as_str())
                    && ((mode.starts_with("get") && route.starts_with("GET /v1/sources "))
                        || (mode.starts_with("latest") && route.starts_with("GET /v1/latest "))
                        || (mode.starts_with("post") && route.starts_with("POST ")))
                    && state
                        .requests
                        .iter()
                        .filter(|request| request.0 == route)
                        .count()
                        == 1
                {
                    (
                        if mode.ends_with("408") { 408 } else { 429 },
                        "{}".to_string(),
                        "",
                    )
                } else if mode == "post500" && route.starts_with("POST") {
                    (503, "{}".to_string(), "")
                } else if mode == "409" && route.starts_with("POST") {
                    (409, "{}".to_string(), "")
                } else if mode == "500" || (mode == "recover" && state.requests.len() <= 6) {
                    (503, "{}".to_string(), "")
                } else if route.starts_with("GET /v1/sources ") && state.fail_next_sources {
                    state.fail_next_sources = false;
                    (503, "{}".into(), "")
                } else if route.starts_with("GET /v1/sources ") {
                    (
                        200,
                        if state.deleted_sources.contains(&key) {
                            "[]".into()
                        } else {
                            format!(
                                r#"[{{"id":"source","label":"{}","provider":"codex","origin":"client"}}]"#,
                                if key == KEY_A { "Space A" } else { "Space B" }
                            )
                        },
                        if state.unknown_duration {
                            "Zanryo-Observation-Unknown-Duration: 1\r\n"
                        } else {
                            ""
                        },
                    )
                } else if route.starts_with("GET /v1/latest ") {
                    let body = if mode == "accounts" && !state.deleted_sources.contains(&key) {
                        r#"[{"source":"source","account":"alias-a","provider":"codex","origin":"hub","kind":"subscription","bucket":"codex","window":"primary","window_minutes":300,"used":25,"remaining":75,"collected_at":"2026-01-01T00:00:00Z","status":"ok","provenance":"fixture"},{"source":"source","account":"alias-b","provider":"codex","origin":"hub","kind":"subscription","bucket":"codex","window":"primary","window_minutes":300,"used":40,"remaining":60,"collected_at":"2026-01-01T00:00:00Z","status":"stale","provenance":"fixture"},{"source":"source","provider":"codex","origin":"client","kind":"subscription","bucket":"other","window":"primary","window_minutes":300,"used":10,"remaining":90,"collected_at":"2026-01-01T00:00:00Z","status":"ok","provenance":"fixture"}]"#
                    } else {
                        "[]"
                    };
                    (200, body.to_string(), "")
                } else if route.starts_with("GET /v1/history?") && mode.starts_with("history") {
                    let point = |used: f64, at: &str, account: Option<&str>| {
                        let mut v = json!({"source":"codex-vm","provider":"codex","origin":"hub","kind":"subscription","bucket":"codex","window":"primary","window_minutes":300,"unit":"percent","used":used,"remaining":100.0-used,"collected_at":at,"provenance":"fixture"});
                        if let Some(account) = account {
                            v["account"] = json!(account);
                        }
                        v
                    };
                    let body = match mode.as_str() {
                        "history" => json!([
                            point(20.0, "2026-01-01T10:00:00Z", None),
                            point(55.0, "2026-01-01T09:00:00Z", Some("alias-b")),
                            point(10.0, "2026-01-01T08:00:00Z", None)
                        ]),
                        "history-full" => Value::Array(
                            (0..500)
                                .map(|i| {
                                    point(
                                        5.0,
                                        &format!(
                                            "2026-01-0{}T{:02}:{:02}:00Z",
                                            1 + i / 100,
                                            (i % 100) / 5,
                                            (i % 5) * 10
                                        ),
                                        None,
                                    )
                                })
                                .collect(),
                        ),
                        _ => json!([point(120.0, "2026-01-01T10:00:00Z", None)]),
                    };
                    (200, body.to_string(), "")
                } else if route.starts_with("DELETE /v1/sources/source ") {
                    state.deleted_sources.insert(key);
                    (200, r#"{"deleted":true}"#.to_string(), "")
                } else if route.starts_with("POST /v1/observations ") && state.downgrade_on_post {
                    state.downgrade_on_post = false;
                    state.unknown_duration = false;
                    state.fail_next_sources = state.fail_read_after_downgrade;
                    (400, "{}".to_string(), "")
                } else if route.starts_with("POST /v1/observations ")
                    && state.reject_next_observation
                {
                    state.reject_next_observation = false;
                    (400, "{}".to_string(), "")
                } else if route.starts_with("POST /v1/observations ") {
                    let value: Value = serde_json::from_slice(&body).unwrap();
                    let event = (key, value["id"].as_str().unwrap().to_string());
                    match state.events.get(&event) {
                        Some(old) if old != &value => (409, "{}".to_string(), ""),
                        Some(_) => (200, r#"{"accepted":true,"duplicate":true}"#.to_string(), ""),
                        None => {
                            state.events.insert(event, value);
                            if mode == "uncertain" {
                                (503, "{}".to_string(), "")
                            } else {
                                (
                                    200,
                                    r#"{"accepted":true,"duplicate":false}"#.to_string(),
                                    "",
                                )
                            }
                        }
                    }
                } else {
                    (404, "{}".to_string(), "")
                };
                let gate = if route.starts_with("GET /v1/latest ") {
                    state.next_latest.take()
                } else if route.starts_with("DELETE /v1/sources/source ") {
                    state.next_delete.take()
                } else {
                    None
                };
                drop(state);
                if let Some(gate) = gate {
                    gate.arrived.notify_one();
                    gate.release.notified().await;
                }
                if mode == "timeout" {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                }
                let response = format!(
                    "HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes()).await;
            });
        }
    });
    Mock {
        config,
        state,
        task,
    }
}
#[tokio::test]
async fn hub_read_preserves_optional_measurement_accounts() {
    let mock = mock("accounts").await;
    let remote = Hub::new(&mock.config, 2)
        .unwrap()
        .read(KEY_A, &CancellationToken::new())
        .await
        .unwrap();
    let value = serde_json::to_value(remote).unwrap();
    assert_eq!(value["latest"][0]["account"], "alias-a");
    assert_eq!(value["latest"][1]["account"], "alias-b");
    assert!(value["latest"][2]["account"].is_null());
    assert_eq!(value["latest"].as_array().unwrap().len(), 3);
}

#[tokio::test]
async fn managed_routes_and_alert_patch() {
    let mock = mock("managed").await;
    let hub = Hub::new(&mock.config, 2).unwrap();
    let c = CancellationToken::new();
    assert_eq!(
        hub.create_source(KEY_A, "fixture", "Fixture", &c)
            .await
            .unwrap()
            .origin,
        "hub"
    );
    assert_eq!(
        hub.source(KEY_A, "fixture", &c).await.unwrap().source.id,
        "fixture"
    );
    assert!(matches!(
        hub.login(KEY_A, "fixture", reqwest::Method::POST, &c)
            .await
            .unwrap()
            .state,
        hub::LoginPhase::Starting
    ));
    let pending = hub
        .login(KEY_A, "fixture", reqwest::Method::GET, &c)
        .await
        .unwrap();
    assert_eq!(pending.user_code.as_deref(), Some("ABCD-EFGH"));
    for expected in ["succeeded", "expired"] {
        let v = serde_json::to_value(
            hub.login(KEY_A, "fixture", reqwest::Method::GET, &c)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(v["state"], expected);
        assert!(v.get("user_code").is_none());
    }
    assert!(matches!(
        hub.login(KEY_A, "fixture", reqwest::Method::DELETE, &c)
            .await
            .unwrap()
            .state,
        hub::LoginPhase::Cancelled
    ));
    assert!(
        hub.create_source(KEY_A, "../evil", "Fixture", &c)
            .await
            .is_err()
    );
    let settings = hub.alerts(KEY_A, None, &c).await.unwrap();
    assert!(settings.discord_configured && settings.telegram_configured);
    let patch: hub::AlertPatch = serde_json::from_value(json!({"discord_webhook":null})).unwrap();
    let settings = hub.alerts(KEY_A, Some(&patch), &c).await.unwrap();
    assert!(!settings.discord_configured && settings.telegram_configured);
    assert_eq!(settings.threshold, 80.0);
    let patch: hub::AlertPatch = serde_json::from_value(
        json!({"threshold":85,"telegram":{"token":"synthetic-token","chat_id":"synthetic-chat"}}),
    )
    .unwrap();
    let settings = hub.alerts(KEY_A, Some(&patch), &c).await.unwrap();
    assert_eq!(settings.threshold, 85.0);
    assert!(!settings.discord_configured && settings.telegram_configured);
    let patch: hub::AlertPatch = serde_json::from_value(json!({"telegram":null})).unwrap();
    let settings = hub.alerts(KEY_A, Some(&patch), &c).await.unwrap();
    assert!(!settings.discord_configured && !settings.telegram_configured);
    assert!(serde_json::from_value::<hub::AlertPatch>(json!({"telegram":{"token":"x"}})).is_err());
    let state = mock.state.lock().await;
    assert!(state.requests.iter().all(|r| r.1 == KEY_A));
    let sent = state
        .requests
        .iter()
        .find(|r| r.0.starts_with("PATCH"))
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&sent.2).unwrap(),
        json!({"discord_webhook":null})
    );
}

#[tokio::test]
async fn managed_errors_are_sanitized() {
    for (mode, expected) in [
        ("401", "401"),
        ("429", "429"),
        ("conflict", "409"),
        ("redirect", "redirection"),
        ("invalid", "contrat"),
        ("oversized", "volumineuse"),
        ("unexpected", "statut"),
    ] {
        let mock = mock(mode).await;
        let hub = Hub::new(&mock.config, 2).unwrap();
        let error = hub
            .login(
                KEY_A,
                "fixture",
                reqwest::Method::GET,
                &CancellationToken::new(),
            )
            .await
            .err()
            .unwrap();
        assert!(error.contains(expected), "{mode}: {error}");
        assert!(
            !error.contains(KEY_A) && !error.contains("secret") && !error.contains("sensitive")
        );
    }
    let mock = mock("managed").await;
    let hub = Hub::new(&mock.config, 2).unwrap();
    assert!(
        hub.source(KEY_A, "missing", &CancellationToken::new())
            .await
            .err()
            .unwrap()
            .contains("404")
    );
}

#[tokio::test]
async fn hub_authenticated_isolated_exact_payload_and_idempotent() {
    let mock = mock("").await;
    let client = Hub::new(&mock.config, 2).unwrap();
    let cancel = CancellationToken::new();
    assert_eq!(
        client.read(KEY_A, &cancel).await.unwrap().sources[0].label,
        "Space A"
    );
    assert_eq!(
        client.read(KEY_B, &cancel).await.unwrap().sources[0].label,
        "Space B"
    );
    let observation = observation();
    assert!(!client.post(KEY_A, &observation, &cancel).await.unwrap());
    assert!(client.post(KEY_A, &observation, &cancel).await.unwrap());
    let mut changed = observation.clone();
    changed.windows[0].used_percent = 26.0;
    assert!(
        client
            .post(KEY_A, &changed, &cancel)
            .await
            .unwrap_err()
            .contains("409")
    );
    let state = mock.state.lock().await;
    let posts = state
        .requests
        .iter()
        .filter(|r| r.0.starts_with("POST"))
        .collect::<Vec<_>>();
    assert_eq!(posts[0].2, posts[1].2);
    assert_eq!(
        serde_json::from_slice::<Observation>(&posts[0].2).unwrap(),
        observation
    );
    let value: Value = serde_json::from_slice(&posts[0].2).unwrap();
    assert_eq!(value.as_object().unwrap().len(), 6);
    assert!(value.get("account").is_none());
    assert!(!state.requests.iter().any(|r| r.0.contains("/health")));
}
#[tokio::test]
async fn hub_401_409_redirect_timeout_and_unavailable() {
    for (mode, expected) in [
        ("401", "401"),
        ("redirect", "redirection"),
        ("timeout", "délai"),
    ] {
        let mock = mock(mode).await;
        let client = Hub::new(&mock.config, 1).unwrap();
        let error = client
            .read(KEY_A, &CancellationToken::new())
            .await
            .unwrap_err();
        assert!(error.contains(expected), "{error}");
        assert!(!error.contains(KEY_A));
        assert_eq!(mock.state.lock().await.requests.len(), 1);
    }
    let mock = mock("409").await;
    assert!(
        Hub::new(&mock.config, 1)
            .unwrap()
            .post(KEY_A, &observation(), &CancellationToken::new())
            .await
            .unwrap_err()
            .contains("409")
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    let config = HubConfig {
        url: format!("http://{address}"),
        allow_insecure_local: true,
        ..Default::default()
    };
    assert!(
        Hub::new(&config, 1)
            .unwrap()
            .read(KEY_A, &CancellationToken::new())
            .await
            .is_err()
    );
}
#[tokio::test]
async fn runtime_conflict_blocks_and_key_switch_clears_destination() {
    let mock = mock("409").await;
    let dir = tempfile::tempdir().unwrap();
    let r = runtime(&dir);
    let config = Config {
        hub: mock.config.clone(),
        ..Default::default()
    };
    r.save_config(config).await.unwrap();
    r.set_key(KEY_A.into(), false).await.unwrap();
    {
        let mut s = r.state.lock().await;
        s.data.pending.push(Pending {
            observation: observation(),
            attempts: 0,
            next_attempt: Utc::now(),
            blocked: false,
            error: None,
        });
    }
    assert!(r.hub_cycle(true).await.is_err());
    let snapshot = r.snapshot().await;
    assert_eq!(snapshot.blocked_count, 1);
    r.hub_cycle(true).await.unwrap();
    assert_eq!(
        mock.state
            .lock()
            .await
            .requests
            .iter()
            .filter(|r| r.0.starts_with("POST"))
            .count(),
        1
    );
    assert_eq!(r.snapshot().await.pending_count, 1);
    r.set_key(KEY_B.into(), false).await.unwrap();
    assert_eq!(r.snapshot().await.pending_count, 0);
    assert!(r.snapshot().await.remote.sources.is_empty());
    let persisted = std::fs::read_to_string(&r.storage.path).unwrap();
    assert!(!persisted.contains(KEY_A));
    assert!(!persisted.contains(KEY_B));
}
#[tokio::test]
async fn uncertain_delivery_retries_identical_body_after_restart() {
    let mock = mock("uncertain").await;
    let dir = tempfile::tempdir().unwrap();
    let r = runtime(&dir);
    r.save_config(Config {
        hub: mock.config.clone(),
        ..Default::default()
    })
    .await
    .unwrap();
    r.set_key(KEY_A.into(), false).await.unwrap();
    let observation = observation();
    {
        let mut state = r.state.lock().await;
        state.data.pending.push(Pending {
            observation: observation.clone(),
            attempts: 0,
            next_attempt: Utc::now(),
            blocked: false,
            error: None,
        });
    }
    assert!(r.hub_cycle(true).await.is_err());
    {
        let state = r.state.lock().await;
        assert_eq!(state.data.pending[0].attempts, 1);
        assert!(state.data.pending[0].next_attempt > Utc::now());
    }
    let restored = runtime(&dir);
    {
        let mut state = restored.state.lock().await;
        state.key = Some(zeroize::Zeroizing::new(KEY_A.into()));
        state.data.pending[0].next_attempt = Utc::now();
    }
    restored.hub_cycle(true).await.unwrap();
    assert_eq!(restored.snapshot().await.pending_count, 0);
    let state = mock.state.lock().await;
    let posts = state
        .requests
        .iter()
        .filter(|r| r.0.starts_with("POST"))
        .collect::<Vec<_>>();
    assert_eq!(posts.len(), 2);
    assert_eq!(posts[0].2, posts[1].2);
    assert_eq!(state.events.len(), 1);
}
#[tokio::test]
async fn failed_reads_do_not_consume_attempts_and_recover_after_restart() {
    let mock = mock("recover").await;
    let dir = tempfile::tempdir().unwrap();
    let r = runtime(&dir);
    r.save_config(Config {
        hub: mock.config.clone(),
        ..Default::default()
    })
    .await
    .unwrap();
    r.set_key(KEY_A.into(), false).await.unwrap();
    let obs = observation();
    r.state.lock().await.data.pending.push(Pending {
        observation: obs.clone(),
        attempts: 0,
        next_attempt: Utc::now(),
        blocked: false,
        error: None,
    });
    for _ in 0..6 {
        r.state.lock().await.data.pending[0].next_attempt = Utc::now();
        assert!(r.hub_cycle(true).await.is_err());
        let state = r.state.lock().await;
        assert_eq!(state.data.pending[0].attempts, 0);
        assert!(!state.data.pending[0].blocked);
        assert!(state.data.pending[0].next_attempt > Utc::now());
        assert_eq!(state.data.pending[0].observation, obs);
    }
    assert!(
        !mock
            .state
            .lock()
            .await
            .requests
            .iter()
            .any(|r| r.0.starts_with("POST"))
    );
    let restored = runtime(&dir);
    {
        let mut state = restored.state.lock().await;
        state.key = Some(zeroize::Zeroizing::new(KEY_A.into()));
        state.data.pending[0].next_attempt = Utc::now();
    }
    restored.hub_cycle(true).await.unwrap();
    assert_eq!(restored.snapshot().await.pending_count, 0);
    let state = mock.state.lock().await;
    let post = state
        .requests
        .iter()
        .find(|r| r.0.starts_with("POST"))
        .unwrap();
    assert_eq!(serde_json::from_slice::<Observation>(&post.2).unwrap(), obs);
}
#[tokio::test]
async fn prolonged_uncertain_posts_remain_retryable() {
    let mock = mock("post500").await;
    let dir = tempfile::tempdir().unwrap();
    let r = runtime(&dir);
    r.save_config(Config {
        hub: mock.config.clone(),
        ..Default::default()
    })
    .await
    .unwrap();
    r.set_key(KEY_A.into(), false).await.unwrap();
    let obs = observation();
    r.state.lock().await.data.pending.push(Pending {
        observation: obs.clone(),
        attempts: 0,
        next_attempt: Utc::now(),
        blocked: false,
        error: None,
    });
    for _ in 0..7 {
        r.state.lock().await.data.pending[0].next_attempt = Utc::now();
        assert!(r.hub_cycle(true).await.is_err());
    }
    let state = r.state.lock().await;
    assert_eq!(state.data.pending[0].attempts, 5);
    assert!(!state.data.pending[0].blocked);
    assert_eq!(state.data.pending[0].observation, obs);
    drop(state);
    let state = mock.state.lock().await;
    let posts: Vec<_> = state
        .requests
        .iter()
        .filter(|r| r.0.starts_with("POST"))
        .collect();
    assert_eq!(posts.len(), 7);
    assert!(posts.iter().all(|p| p.2 == posts[0].2));
}
#[tokio::test]
async fn http_408_and_429_are_retried_after_recovery() {
    for mode in [
        "get408",
        "get429",
        "latest408",
        "latest429",
        "post408",
        "post429",
    ] {
        let mock = mock(mode).await;
        let dir = tempfile::tempdir().unwrap();
        let r = runtime(&dir);
        r.save_config(Config {
            hub: mock.config.clone(),
            ..Default::default()
        })
        .await
        .unwrap();
        r.set_key(KEY_A.into(), false).await.unwrap();
        let obs = observation();
        r.state.lock().await.data.pending.push(Pending {
            observation: obs.clone(),
            attempts: 0,
            next_attempt: Utc::now(),
            blocked: false,
            error: None,
        });
        let error = r.hub_cycle(true).await.unwrap_err();
        assert!(error.contains(&mode[mode.len() - 3..]), "{mode}: {error}");
        {
            let mut state = r.state.lock().await;
            let pending = &mut state.data.pending[0];
            assert!(!pending.blocked, "{mode}");
            assert_eq!(
                pending.attempts,
                u32::from(mode.starts_with("post")),
                "{mode}"
            );
            assert!(pending.next_attempt > Utc::now(), "{mode}");
            assert_eq!(pending.observation, obs);
            pending.next_attempt = Utc::now();
        }
        r.hub_cycle(true).await.unwrap();
        assert_eq!(r.snapshot().await.pending_count, 0, "{mode}");
        let state = mock.state.lock().await;
        let posts: Vec<_> = state
            .requests
            .iter()
            .filter(|request| request.0.starts_with("POST "))
            .collect();
        assert_eq!(
            posts.len(),
            if mode.starts_with("post") { 2 } else { 1 },
            "{mode}"
        );
        assert!(
            posts
                .iter()
                .all(|post| serde_json::from_slice::<Observation>(&post.2).unwrap() == obs)
        );
        if posts.len() == 2 {
            assert_eq!(posts[0].2, posts[1].2);
        }
    }
}
#[tokio::test]
async fn permanent_read_failure_blocks_without_post() {
    let mock = mock("401").await;
    let dir = tempfile::tempdir().unwrap();
    let r = runtime(&dir);
    r.save_config(Config {
        hub: mock.config.clone(),
        ..Default::default()
    })
    .await
    .unwrap();
    r.set_key(KEY_A.into(), false).await.unwrap();
    r.state.lock().await.data.pending.push(Pending {
        observation: observation(),
        attempts: 0,
        next_attempt: Utc::now(),
        blocked: false,
        error: None,
    });
    assert!(r.hub_cycle(true).await.is_err());
    let snapshot = r.snapshot().await;
    assert_eq!(snapshot.blocked_count, 1);
    assert!(snapshot.sync_error.unwrap().contains("401"));
    assert!(
        !mock
            .state
            .lock()
            .await
            .requests
            .iter()
            .any(|r| r.0.starts_with("POST"))
    );
}

#[tokio::test]
async fn explicit_bad_request_and_missing_route_block_sync() {
    for mode in ["400", "404"] {
        let mock = mock(mode).await;
        let dir = tempfile::tempdir().unwrap();
        let r = runtime(&dir);
        r.save_config(Config {
            hub: mock.config.clone(),
            ..Default::default()
        })
        .await
        .unwrap();
        r.set_key(KEY_A.into(), false).await.unwrap();
        r.state.lock().await.data.pending.push(Pending {
            observation: observation(),
            attempts: 0,
            next_attempt: Utc::now(),
            blocked: false,
            error: None,
        });
        assert!(r.hub_cycle(true).await.is_err());
        assert_eq!(r.snapshot().await.blocked_count, 1);
    }
}
#[tokio::test]
async fn native_scheduler_and_local_collection_survive_hub_failure() {
    let mock = mock("401").await;
    let profile = profile("");
    let dir = tempfile::tempdir().unwrap();
    let r = Arc::new(runtime(&dir));
    let s = source(
        fixture_binary(),
        Some(profile.path().to_string_lossy().into_owned()),
    );
    let config = Config {
        sources: vec![s],
        hub: mock.config.clone(),
        ..Default::default()
    };
    r.save_config(config).await.unwrap();
    r.set_key(KEY_A.into(), false).await.unwrap();
    let task = tokio::spawn(r.clone().run());
    for _ in 0..100 {
        if r.snapshot().await.history_count == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(r.snapshot().await.history_count, 1);
    assert!(matches!(
        r.snapshot().await.sources[0].freshness,
        Freshness::Fresh
    ));
    r.cancel.cancel();
    task.await.unwrap();
}
#[tokio::test]
async fn saving_same_hub_key_preserves_pending_receipts_and_history() {
    let dir = tempfile::tempdir().unwrap();
    let r = runtime(&dir);
    r.save_config(Config {
        hub: HubConfig {
            url: "https://hub.example.invalid".into(),
            enabled: true,
            sync_enabled: true,
            ..Default::default()
        },
        ..Default::default()
    })
    .await
    .unwrap();
    r.set_key(KEY_A.into(), false).await.unwrap();
    let obs = observation();
    {
        let mut s = r.state.lock().await;
        s.data.history.push(obs.clone());
        s.data.pending.push(Pending {
            observation: obs.clone(),
            attempts: 2,
            next_attempt: Utc::now(),
            blocked: false,
            error: None,
        });
    }
    let before = r.snapshot().await;
    r.set_key(KEY_A.into(), false).await.unwrap();
    let saved = r.storage.load().unwrap();
    assert_eq!(saved.pending.len(), 1);
    assert_eq!(saved.pending[0].observation, obs);
    assert_eq!(saved.pending[0].attempts, 2);
    assert_eq!(saved.history, vec![obs]);
    assert_eq!(
        r.snapshot().await.hub_context_revision,
        before.hub_context_revision
    );
    r.set_key(KEY_B.into(), false).await.unwrap();
    assert!(r.storage.load().unwrap().pending.is_empty());
}

#[tokio::test]
async fn retyping_temporary_key_after_startup_preserves_only_a_verified_destination() {
    let dir = tempfile::tempdir().unwrap();
    let rt = runtime(&dir);
    let mut config = Config {
        hub: HubConfig {
            url: "https://hub.example.invalid".into(),
            enabled: true,
            sync_enabled: true,
            ..Default::default()
        },
        sources: vec![source(String::new(), None)],
        ..Default::default()
    };
    rt.save_config(config.clone()).await.unwrap();
    rt.set_key(KEY_A.into(), false).await.unwrap();
    let obs = observation();
    {
        let mut s = rt.state.lock().await;
        s.data.history.push(obs.clone());
        s.data.pending.push(Pending {
            observation: obs.clone(),
            attempts: 2,
            next_attempt: Utc::now(),
            blocked: false,
            error: None,
        });
    }
    config.sources[0].hub_source_id = Some("hub-source".into());
    rt.save_config(config).await.unwrap();
    let saved = std::fs::read_to_string(&rt.storage.path).unwrap();
    assert!(!saved.contains(KEY_A));
    drop(rt);

    let reopened = runtime(&dir);
    assert!(!reopened.snapshot().await.has_hub_key);
    assert_eq!(reopened.snapshot().await.pending_count, 1);
    reopened.set_key(KEY_A.into(), false).await.unwrap();
    let saved = reopened.storage.load().unwrap();
    assert_eq!(saved.pending.len(), 1);
    assert_eq!(saved.pending[0].observation, obs);
    assert_eq!(saved.pending[0].attempts, 2);
    assert_eq!(
        saved.config.sources[0].hub_source_id.as_deref(),
        Some("hub-source")
    );
    drop(reopened);

    let reopened = runtime(&dir);
    reopened.set_key(KEY_B.into(), false).await.unwrap();
    let saved = reopened.storage.load().unwrap();
    assert!(saved.pending.is_empty());
    assert!(saved.config.sources[0].hub_source_id.is_none());
    assert_eq!(saved.history, vec![obs]);
}

#[tokio::test]
async fn legacy_file_without_scope_never_retargets_its_queue_after_restart() {
    let dir = tempfile::tempdir().unwrap();
    let rt = runtime(&dir);
    let mut data = Data {
        config: Config {
            hub: HubConfig {
                url: "https://hub.example.invalid".into(),
                enabled: true,
                sync_enabled: true,
                ..Default::default()
            },
            sources: vec![source(String::new(), None)],
            ..Default::default()
        },
        ..Default::default()
    };
    data.config.sources[0].hub_source_id = Some("legacy-source".into());
    let obs = observation();
    data.history.push(obs.clone());
    data.pending.push(Pending {
        observation: obs.clone(),
        attempts: 1,
        next_attempt: Utc::now(),
        blocked: false,
        error: None,
    });
    let wire = serde_json::to_value(&data).unwrap();
    assert!(wire.get("hub_scope").is_none());
    rt.storage.save(&data).unwrap();
    drop(rt);

    let reopened = runtime(&dir);
    assert_eq!(reopened.snapshot().await.pending_count, 1);
    reopened.set_key(KEY_B.into(), false).await.unwrap();
    let saved = reopened.storage.load().unwrap();
    assert!(saved.pending.is_empty());
    assert!(saved.config.sources[0].hub_source_id.is_none());
    assert_eq!(saved.history, vec![obs]);
}

#[tokio::test]
async fn remote_cache_becomes_stale_on_failed_fetch_or_disable() {
    let dir = tempfile::tempdir().unwrap();
    let r = runtime(&dir);
    let w = crate::hub::RemoteWindow {
        account: None,
        source: "remote".into(),
        provider: "codex".into(),
        origin: "client".into(),
        kind: "subscription".into(),
        bucket: "codex".into(),
        window: "primary".into(),
        window_minutes: Some(300),
        used: 12.0,
        remaining: 88.0,
        resets_at: None,
        collected_at: Utc::now(),
        status: "ok".into(),
        provenance: "client-reported".into(),
        error: None,
    };
    {
        let mut s = r.state.lock().await;
        s.data.config.hub.enabled = true;
        s.remote = Remote {
            latest: vec![w],
            checked_at: Some(Utc::now()),
            ..Default::default()
        };
    }
    assert_eq!(r.snapshot().await.remote.latest[0].status, "ok");
    {
        let mut s = r.state.lock().await;
        s.data.config.interval_minutes = 15;
        s.remote.latest[0].collected_at = Utc::now() - chrono::Duration::minutes(40);
    }
    assert_eq!(r.snapshot().await.remote.latest[0].status, "ok");
    {
        let mut s = r.state.lock().await;
        s.remote.checked_at = Some(Utc::now() - chrono::Duration::minutes(3));
    }
    assert_eq!(r.snapshot().await.remote.latest[0].status, "stale");
    {
        let mut s = r.state.lock().await;
        s.remote.checked_at = Some(Utc::now());
        s.remote.latest[0].collected_at = Utc::now() - chrono::Duration::seconds(10);
        s.remote.latest[0].resets_at = Some(Utc::now() - chrono::Duration::seconds(1));
    }
    let snap = r.snapshot().await;
    // A recent successful read may mark a just-ended period fresh during the Hub's grace.
    assert_eq!(snap.remote.latest[0].status, "ok");
    assert_eq!(snap.remote.latest[0].used, 12.0);
    {
        let mut s = r.state.lock().await;
        s.remote.latest[0].resets_at = None;
    }
    r.state.lock().await.remote.error = Some("offline".into());
    assert_eq!(r.snapshot().await.remote.latest[0].status, "stale");
    {
        let mut s = r.state.lock().await;
        s.remote.error = None;
        s.data.config.hub.enabled = false;
    }
    assert_eq!(r.snapshot().await.remote.latest[0].status, "stale");
}

#[test]
fn old_measurements_are_stale_data_not_corrupt_configuration() {
    let dir = tempfile::tempdir().unwrap();
    let store = Storage {
        path: dir.path().join("state.json"),
    };
    let source = source(String::new(), None);
    let mut observation = observation();
    observation.source_id = "a".repeat(64);
    observation.observed_at -= chrono::Duration::days(400);
    let record = Record {
        source_id: source.id.clone(),
        identity: Some(observation.source_id.clone()),
        latest: Some(observation),
        ..Default::default()
    };
    let data = Data {
        config: Config {
            sources: vec![source.clone()],
            ..Default::default()
        },
        records: vec![record],
        ..Default::default()
    };
    store.save(&data).unwrap();
    let restored = store.load().unwrap();
    assert!(matches!(
        freshness(&source, &restored.records[0], 15, Utc::now()),
        Freshness::Stale
    ));
}

#[cfg(windows)]
#[tokio::test]
#[ignore = "Explicit opt-in Windows credential vault smoke; synthetic key and random slot only"]
async fn windows_credential_vault_roundtrip() {
    struct Cleanup(String);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = hub::store_key(&self.0, None);
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let r = runtime(&dir);
    r.save_config(Config {
        hub: HubConfig {
            url: "https://zanryo-vault-smoke.invalid".into(),
            ..Default::default()
        },
        ..Default::default()
    })
    .await
    .unwrap();
    r.set_key(KEY_A.into(), true).await.unwrap();
    let slot = r.state.lock().await.data.credential_ref.clone().unwrap();
    let _cleanup = Cleanup(slot.clone());
    assert!(r.snapshot().await.key_persisted);
    let restored = Runtime::open(
        Storage {
            path: r.storage.path.clone(),
        },
        None,
    );
    assert!(restored.snapshot().await.has_hub_key);
    assert!(
        restored
            .state
            .lock()
            .await
            .key
            .as_deref()
            .is_some_and(|key| key.as_str() == KEY_A)
    );
    assert!(
        !std::fs::read_to_string(&r.storage.path)
            .unwrap()
            .contains(KEY_A)
    );
    restored.set_key(String::new(), false).await.unwrap();
    assert!(hub::saved_key(&slot).unwrap().is_none());
}

#[tokio::test]
async fn concurrent_source_refresh_is_rejected_and_late_edits_are_respected() {
    let profile = profile("hang");
    let dir = tempfile::tempdir().unwrap();
    let r = Arc::new(runtime(&dir));
    let source = source(
        fixture_binary(),
        Some(profile.path().to_string_lossy().into_owned()),
    );
    let mut config = Config {
        sources: vec![source.clone()],
        timeout_seconds: 1,
        ..Default::default()
    };
    r.save_config(config.clone()).await.unwrap();
    let worker = r.clone();
    let source_id = source.id.clone();
    let task = tokio::spawn(async move { worker.refresh(&source_id).await });
    for _ in 0..100 {
        if !r.state.lock().await.collecting.is_empty() {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert!(
        r.refresh(&source.id)
            .await
            .unwrap_err()
            .contains("déjà en cours")
    );
    config.sources[0].enabled = false;
    r.save_config(config).await.unwrap();
    task.await.unwrap().unwrap();
    let snapshot = r.snapshot().await;
    assert!(!snapshot.sources[0].collecting);
    assert!(snapshot.sources[0].latest.is_none());
    assert_eq!(snapshot.history_count, 0);
}

#[tokio::test]
async fn confirmed_import_replaces_settings_and_requires_hub_reactivation() {
    let dir = tempfile::tempdir().unwrap();
    let r = runtime(&dir);
    {
        let mut state = r.state.lock().await;
        state.data.history.push(observation());
        state.key = Some(zeroize::Zeroizing::new(KEY_A.into()));
    }
    let config = Config {
        sources: vec![source(String::new(), None)],
        hub: HubConfig {
            url: "https://fixture-hub.invalid".into(),
            enabled: true,
            sync_enabled: true,
            ..Default::default()
        },
        ..Default::default()
    };
    r.import(&serde_json::to_string(&config).unwrap(), true)
        .await
        .unwrap();
    let snapshot = r.snapshot().await;
    let mut expected_sources = config.sources.clone();
    expected_sources[0].enabled = false;
    assert_eq!(snapshot.config.sources, expected_sources);
    assert_eq!(snapshot.history_count, 0);
    assert!(!snapshot.has_hub_key);
    assert!(!snapshot.config.hub.enabled);
    assert!(!snapshot.config.hub.sync_enabled);
    assert!(snapshot.sources[0].latest.is_none());
    assert_eq!(snapshot.config.hub.url, config.hub.url);
}

fn remote_source(id: &str, label: &str) -> hub::RemoteSource {
    hub::RemoteSource {
        enabled: None,
        id: id.into(),
        label: label.into(),
        provider: "codex".into(),
        origin: "hub".into(),
        last_observed: None,
        last_attempt: None,
        error: None,
    }
}
async fn hub_ready(r: &Runtime, key: &str, sources: &[(&str, &str)]) {
    let mut s = r.state.lock().await;
    s.data.config.hub = HubConfig {
        url: "https://fixture-hub.invalid".into(),
        enabled: true,
        ..Default::default()
    };
    s.key = Some(zeroize::Zeroizing::new(key.into()));
    s.remote = Remote {
        sources: sources.iter().map(|(i, l)| remote_source(i, l)).collect(),
        ..Default::default()
    };
}

#[tokio::test]
async fn hub_delete_acknowledgement_invalidates_older_read_without_failing_when_busy() {
    let dir = tempfile::tempdir().unwrap();
    let rt = runtime(&dir);
    let server = mock("accounts").await;
    rt.save_config(Config {
        hub: server.config.clone(),
        ..Default::default()
    })
    .await
    .unwrap();
    rt.set_key(KEY_A.into(), false).await.unwrap();
    rt.hub_cycle(true).await.unwrap();
    let before = rt.snapshot().await;
    assert_eq!(before.remote.sources.len(), 1);
    assert!(!before.remote.latest.is_empty());

    let gate = ResponseGate::default();
    server.state.lock().await.next_latest = Some(gate.clone());
    let mut stale_cycle = Box::pin(rt.hub_cycle(false));
    tokio::select! {
        _ = gate.arrived.notified() => {}
        _ = &mut stale_cycle => panic!("read completed without reaching the gate"),
    }
    assert!(rt.snapshot().await.hub_busy);
    rt.delete_hub_source("source", before.hub_context_revision)
        .await
        .unwrap();
    let after = rt.snapshot().await;
    assert!(after.remote.sources.is_empty());
    assert!(after.remote.latest.is_empty());

    gate.release.notify_one();
    stale_cycle.await.unwrap();
    assert!(rt.snapshot().await.remote.sources.is_empty());
    assert!(rt.snapshot().await.remote.latest.is_empty());
}

#[tokio::test]
async fn hub_delete_uses_confirmed_scope_and_preserves_a_new_spaces_same_id() {
    let dir = tempfile::tempdir().unwrap();
    let rt = runtime(&dir);
    let server = mock("accounts").await;
    rt.save_config(Config {
        hub: server.config.clone(),
        sources: vec![source(String::new(), None)],
        ..Default::default()
    })
    .await
    .unwrap();
    rt.set_key(KEY_A.into(), false).await.unwrap();
    rt.hub_cycle(true).await.unwrap();
    rt.set_hub_alias("source", Some("Alias A")).await.unwrap();
    let revision_a = rt.snapshot().await.hub_context_revision;

    let gate = ResponseGate::default();
    server.state.lock().await.next_delete = Some(gate.clone());
    let mut delete_a = Box::pin(rt.delete_hub_source("source", revision_a));
    tokio::select! {
        _ = gate.arrived.notified() => {}
        _ = &mut delete_a => panic!("delete completed without reaching the gate"),
    }
    rt.set_key(KEY_B.into(), false).await.unwrap();
    rt.hub_cycle(true).await.unwrap();
    rt.set_hub_alias("source", Some("Alias B")).await.unwrap();
    let mut config_b = rt.snapshot().await.config;
    config_b.sources[0].hub_source_id = Some("source".into());
    rt.save_config(config_b).await.unwrap();

    gate.release.notify_one();
    delete_a.await.unwrap();
    let snapshot = rt.snapshot().await;
    assert_eq!(snapshot.hub_aliases[0].label, "Alias B");
    assert_eq!(snapshot.remote.sources[0].label, "Space B");
    assert_eq!(
        snapshot.config.sources[0].hub_source_id.as_deref(),
        Some("source")
    );
    let saved = rt.storage.load().unwrap();
    assert_eq!(saved.hub_aliases.len(), 1);
    assert_eq!(saved.hub_aliases[0].label, "Alias B");

    assert!(rt.delete_hub_source("source", revision_a).await.is_err());
    let server = server.state.lock().await;
    let requests = server
        .requests
        .iter()
        .filter(|(route, _, _)| route.starts_with("DELETE "));
    let destinations = requests.map(|(_, key, _)| key.as_str()).collect::<Vec<_>>();
    assert_eq!(destinations.len(), 1);
    assert!(destinations[0] == KEY_A);
}

#[tokio::test]
async fn acknowledged_hub_delete_retries_local_cleanup_after_storage_recovers() {
    let dir = tempfile::tempdir().unwrap();
    let rt = runtime(&dir);
    let server = mock("accounts").await;
    let mut config = Config {
        hub: server.config.clone(),
        sources: vec![source(String::new(), None)],
        ..Default::default()
    };
    rt.save_config(config.clone()).await.unwrap();
    rt.set_key(KEY_B.into(), false).await.unwrap();
    rt.hub_cycle(true).await.unwrap();
    rt.set_hub_alias("source", Some("Alias B")).await.unwrap();
    rt.set_key(KEY_A.into(), false).await.unwrap();
    rt.hub_cycle(true).await.unwrap();
    rt.set_hub_alias("source", Some("Alias A")).await.unwrap();
    config.sources[0].hub_source_id = Some("source".into());
    rt.save_config(config).await.unwrap();
    let revision = rt.snapshot().await.hub_context_revision;

    let saved_original = dir.path().join("before-delete.json");
    std::fs::rename(&rt.storage.path, &saved_original).unwrap();
    std::fs::create_dir(&rt.storage.path).unwrap();
    rt.delete_hub_source("source", revision).await.unwrap();

    let snapshot = rt.snapshot().await;
    assert!(snapshot.remote.sources.is_empty());
    assert!(snapshot.hub_aliases.is_empty());
    assert!(snapshot.config.sources[0].hub_source_id.is_none());
    assert!(snapshot.storage_error.is_some());

    std::fs::remove_dir(&rt.storage.path).unwrap();
    std::fs::rename(&saved_original, &rt.storage.path).unwrap();
    rt.hub_cycle(true).await.unwrap();
    assert!(rt.snapshot().await.storage_error.is_none());
    let saved = rt.storage.load().unwrap();
    assert!(saved.config.sources[0].hub_source_id.is_none());
    assert_eq!(saved.hub_aliases.len(), 1);
    assert_eq!(saved.hub_aliases[0].label, "Alias B");
    let server = server.state.lock().await;
    assert_eq!(
        server
            .requests
            .iter()
            .filter(|(route, _, _)| route.starts_with("DELETE "))
            .count(),
        1
    );
}

#[tokio::test]
async fn local_rename_keeps_identity_history_and_collection_state() {
    let dir = tempfile::tempdir().unwrap();
    let r = runtime(&dir);
    let a = source(String::new(), None);
    let mut b = source(String::new(), None);
    b.label = "Codex VM".into();
    r.save_config(Config {
        sources: vec![a.clone(), b.clone()],
        ..Default::default()
    })
    .await
    .unwrap();
    let measured = observation();
    {
        let mut s = r.state.lock().await;
        s.data.records.push(Record {
            source_id: a.id.clone(),
            identity: Some("f".repeat(64)),
            latest: Some(Observation {
                source_id: "f".repeat(64),
                ..measured.clone()
            }),
            last_attempt: Some(Utc::now()),
            error: None,
        });
        s.data.history.push(measured.clone());
        s.data.pending.push(Pending {
            observation: measured.clone(),
            attempts: 0,
            next_attempt: Utc::now(),
            blocked: false,
            error: None,
        });
    }
    r.rename_source(&a.id, "  Codex bureau ").await.unwrap();
    let snap = r.snapshot().await;
    assert_eq!(snap.config.sources[0].label, "Codex bureau");
    assert_eq!(snap.config.sources[0].id, a.id);
    // Same identity, same measure, no spurious "settings changed" error, history and queue intact.
    assert_eq!(
        snap.sources[0].identity.as_deref(),
        Some("f".repeat(64).as_str())
    );
    assert!(snap.sources[0].latest.is_some());
    assert!(snap.sources[0].error.is_none());
    assert!(matches!(snap.sources[0].freshness, Freshness::Fresh));
    assert_eq!((snap.history_count, snap.pending_count), (1, 1));
    // Case-insensitive duplicates and invalid labels are refused; renaming to the same name is a no-op.
    assert!(
        r.rename_source(&b.id, "codex BUREAU")
            .await
            .unwrap_err()
            .contains("déjà ce nom")
    );
    assert!(r.rename_source(&b.id, "   ").await.is_err());
    assert!(r.rename_source(&b.id, &"é".repeat(61)).await.is_err());
    assert!(
        r.rename_source("absent", "Nom")
            .await
            .unwrap_err()
            .contains("inconnue")
    );
    r.rename_source(&a.id, "Codex bureau").await.unwrap();
    // A label-only save from the configuration path does not taint the measure either.
    let mut config = r.snapshot().await.config;
    config.sources[0].label = "Autre libellé".into();
    r.save_config(config).await.unwrap();
    assert!(r.snapshot().await.sources[0].error.is_none());
    // A real settings change still requires re-verification.
    let mut config = r.snapshot().await.config;
    config.sources[0].binary = "other".into();
    r.save_config(config).await.unwrap();
    assert!(r.snapshot().await.sources[0].error.is_some());
    // Persisted: a restart sees the new name.
    let reopened = Runtime::test(Storage {
        path: dir.path().join("zanryo-v1.json"),
    });
    assert_eq!(
        reopened.snapshot().await.config.sources[0].label,
        "Autre libellé"
    );
}

#[tokio::test]
async fn hub_alias_is_local_scoped_and_never_renames_the_hub() {
    let dir = tempfile::tempdir().unwrap();
    let r = runtime(&dir);
    let sources = [("codex-vm", "Codex VM"), ("claude-vm", "Claude VM")];
    // Without a connected Hub nothing can be aliased.
    assert!(
        r.set_hub_alias("codex-vm", Some("Mon Codex"))
            .await
            .is_err()
    );
    hub_ready(&r, KEY_A, &sources).await;
    assert!(
        r.set_hub_alias("absent", Some("X"))
            .await
            .unwrap_err()
            .contains("inconnue")
    );
    assert!(r.set_hub_alias("../x", Some("X")).await.is_err());
    r.set_hub_alias("codex-vm", Some(" Codex serveur "))
        .await
        .unwrap();
    let snap = r.snapshot().await;
    assert_eq!(snap.hub_aliases.len(), 1);
    assert_eq!(snap.hub_aliases[0].source_id, "codex-vm");
    assert_eq!(snap.hub_aliases[0].label, "Codex serveur");
    // The original Hub label stays available and untouched in the remote cache.
    assert_eq!(snap.remote.sources[0].label, "Codex VM");
    // Duplicates are checked against what is displayed.
    assert!(
        r.set_hub_alias("claude-vm", Some("codex SERVEUR"))
            .await
            .is_err()
    );
    r.set_hub_alias("claude-vm", Some("Codex VM"))
        .await
        .expect("the original name of an aliased source is free");
    // A source whose alias equals its original label simply has no alias.
    r.set_hub_alias("claude-vm", Some("Claude VM"))
        .await
        .unwrap();
    assert_eq!(r.snapshot().await.hub_aliases.len(), 1);
    // Another key means another space: the alias is neither shown nor reused there.
    r.state.lock().await.key = Some(zeroize::Zeroizing::new(KEY_B.into()));
    assert!(r.snapshot().await.hub_aliases.is_empty());
    {
        let mut s = r.state.lock().await;
        s.data.config.hub.url = "https://another-hub.invalid".into();
        s.key = Some(zeroize::Zeroizing::new(KEY_A.into()));
    }
    assert!(r.snapshot().await.hub_aliases.is_empty());
    r.state.lock().await.data.config.hub.url = "https://fixture-hub.invalid".into();
    assert_eq!(r.snapshot().await.hub_aliases.len(), 1);
    // Disabling the Hub hides aliases with its sources; the stored alias is kept for later.
    r.state.lock().await.data.config.hub.enabled = false;
    assert!(r.snapshot().await.hub_aliases.is_empty());
    r.state.lock().await.data.config.hub.enabled = true;
    // Persisted in the app JSON, without any key material.
    let text = std::fs::read_to_string(dir.path().join("zanryo-v1.json")).unwrap();
    assert!(text.contains("hub_aliases") && text.contains("Codex serveur"));
    assert!(!text.contains(KEY_A));
    let reopened = Runtime::test(Storage {
        path: dir.path().join("zanryo-v1.json"),
    });
    assert_eq!(reopened.state.lock().await.data.hub_aliases.len(), 1);
    // Clearing restores the Hub label.
    r.set_hub_alias("codex-vm", None).await.unwrap();
    assert!(r.snapshot().await.hub_aliases.is_empty());
}

#[tokio::test]
async fn import_forgets_hub_aliases_and_invalid_aliases_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let r = runtime(&dir);
    hub_ready(&r, KEY_A, &[("codex-vm", "Codex VM")]).await;
    r.set_hub_alias("codex-vm", Some("Alias")).await.unwrap();
    assert_eq!(r.state.lock().await.data.hub_aliases.len(), 1);
    r.import(&serde_json::to_string(&Config::default()).unwrap(), true)
        .await
        .unwrap();
    assert!(r.state.lock().await.data.hub_aliases.is_empty());
    let alias = HubAlias {
        scope: "a".repeat(64),
        source_id: "codex-vm".into(),
        label: "Alias".into(),
    };
    let mut data = Data {
        hub_aliases: vec![alias.clone()],
        ..Default::default()
    };
    data.validate().unwrap();
    data.hub_aliases.push(alias.clone());
    assert!(data.validate().is_err(), "duplicate alias");
    data.hub_aliases = vec![HubAlias {
        label: " padded ".into(),
        ..alias.clone()
    }];
    assert!(data.validate().is_err());
    data.hub_aliases = vec![HubAlias {
        scope: "short".into(),
        ..alias
    }];
    assert!(data.validate().is_err());
    // Files written before aliases existed still load.
    let mut old = serde_json::to_value(Data::default()).unwrap();
    old.as_object_mut().unwrap().remove("hub_aliases");
    let legacy: Data = serde_json::from_value(old).unwrap();
    legacy.validate().unwrap();
}

fn point_obs(identity: &str, minutes_ago: i64, used: f64) -> Observation {
    let mut o = observation();
    o.source_id = identity.into();
    o.observed_at = Utc::now() - chrono::Duration::minutes(minutes_ago);
    o.windows[0].used_percent = used;
    o
}

#[tokio::test]
async fn local_history_is_matched_on_identity_not_label() {
    let dir = tempfile::tempdir().unwrap();
    let r = runtime(&dir);
    let (a, b, c) = (
        source(String::new(), None),
        source(String::new(), None),
        source(String::new(), None),
    );
    // Three sources share one display label: only the verified identity may link measures.
    r.save_config(Config {
        sources: vec![a.clone(), b.clone(), c.clone()],
        ..Default::default()
    })
    .await
    .unwrap();
    let (id_a, id_b) = ("a".repeat(64), "b".repeat(64));
    {
        let mut s = r.state.lock().await;
        for (source, identity) in [(&a, &id_a), (&b, &id_b)] {
            s.data.records.push(Record {
                source_id: source.id.clone(),
                identity: Some(identity.clone()),
                ..Default::default()
            });
        }
        // History is stored out of order and includes an identity that no longer has a source.
        s.data.history = vec![
            point_obs(&id_a, 10, 30.0),
            point_obs(&id_b, 20, 90.0),
            point_obs(&id_a, 40, 20.0),
            point_obs(&"c".repeat(64), 30, 50.0),
        ];
        let secondary = QuotaWindow {
            window: "secondary".into(),
            window_minutes: Some(10080),
            used_percent: 61.0,
            ..s.data.history[0].windows[0].clone()
        };
        s.data.history[0].windows.push(secondary);
    }
    let history = r.local_history(&a.id).await.unwrap();
    assert_eq!(history.points.len(), 3);
    assert!(
        history
            .points
            .windows(2)
            .all(|w| w[0].collected_at <= w[1].collected_at)
    );
    assert_eq!(
        history.points.iter().map(|p| p.used).collect::<Vec<_>>(),
        [20.0, 30.0, 61.0]
    );
    assert!(
        history
            .points
            .iter()
            .all(|p| p.origin == "local" && p.source == a.id)
    );
    assert!(!history.truncated);
    let other = r.local_history(&b.id).await.unwrap();
    assert_eq!(other.points.len(), 1);
    assert_eq!(other.points[0].used, 90.0);
    // A source that never produced a verified measure has no history, not another account's.
    assert!(r.local_history(&c.id).await.unwrap().points.is_empty());
    assert!(r.local_history("absent").await.is_err());
    // Renaming does not detach the history.
    r.rename_source(&a.id, "Nouveau nom").await.unwrap();
    assert_eq!(r.local_history(&a.id).await.unwrap().points.len(), 3);
}

#[tokio::test]
async fn hub_history_is_authenticated_sorted_validated_and_flags_truncation() {
    let path = |m: &Mock| {
        m.state
            .try_lock()
            .unwrap()
            .requests
            .last()
            .map(|r| (r.0.clone(), r.1.clone()))
            .unwrap()
    };
    let ok = mock("history").await;
    let hub = Hub::new(&ok.config, 5).unwrap();
    let cancel = CancellationToken::new();
    let history = hub.history(KEY_A, "codex-vm", &cancel).await.unwrap();
    let (route, key) = path(&ok);
    assert!(route.starts_with("GET /v1/history?limit=500&source=codex-vm "));
    assert_eq!(key, KEY_A);
    // Newest-first from the Hub, oldest-first for the UI; accounts are preserved, nothing is merged.
    assert_eq!(history.points.len(), 3);
    assert_eq!(
        history.points.iter().map(|p| p.used).collect::<Vec<_>>(),
        [10.0, 55.0, 20.0]
    );
    assert_eq!(history.points[1].account.as_deref(), Some("alias-b"));
    assert_eq!((history.limit, history.truncated), (500, false));
    assert!(hub.history(KEY_A, "../x", &cancel).await.is_err());
    // A misbehaving Hub must not mix another source into the selected chart.
    assert!(hub.history(KEY_A, "another-source", &cancel).await.is_err());
    // 500 windows is the API ceiling: the UI must not claim a complete period.
    let full = mock("history-full").await;
    let truncated = Hub::new(&full.config, 5)
        .unwrap()
        .history(KEY_A, "codex-vm", &cancel)
        .await
        .unwrap();
    assert_eq!(truncated.points.len(), 500);
    assert!(truncated.truncated);
    // Out-of-range values reject the whole answer instead of being clamped into a chart.
    let bad = mock("history-invalid").await;
    let error = Hub::new(&bad.config, 5)
        .unwrap()
        .history(KEY_A, "codex-vm", &cancel)
        .await
        .unwrap_err();
    assert!(error.contains("Historique Hub invalide"));
    // The wrong key is a sanitized 401, never an empty history.
    let wrong = hub.history("zry_wrong", "codex-vm", &cancel).await;
    assert!(wrong.is_err());
}

#[test]
fn closing_never_hides_an_app_without_a_working_tray() {
    use CloseAction::*;
    // No tray icon: closing quits, whatever the preference says.
    assert_eq!(close_action(false, true, false), Quit);
    assert_eq!(close_action(false, true, true), Quit);
    // Preference off: closing quits.
    assert_eq!(close_action(true, false, true), Quit);
    // Tray + preference: the person is told once, then closing hides silently.
    assert_eq!(close_action(true, true, false), HideWithNotice);
    assert_eq!(close_action(true, true, true), HideSilently);
}

#[test]
fn window_preferences_persist_stay_optional_and_keep_old_files_readable() {
    let dir = tempfile::tempdir().unwrap();
    let store = Storage {
        path: dir.path().join("zanryo-v1.json"),
    };
    // A file that never used the new features carries neither field, so an older build still reads it.
    store.save(&Data::default()).unwrap();
    let text = std::fs::read_to_string(&store.path).unwrap();
    assert!(!text.contains("hub_aliases") && !text.contains("\"ui\""));
    // Platform default until the person chooses.
    assert_eq!(UiPrefs::default().close_to_tray(), cfg!(windows));
    let data = Data {
        ui: UiPrefs {
            close_to_tray: Some(false),
            close_notice_seen: true,
        },
        ..Default::default()
    };
    store.save(&data).unwrap();
    let loaded = store.load().unwrap();
    assert!(!loaded.ui.close_to_tray());
    assert!(loaded.ui.close_notice_seen);
    // Unknown keys are still refused rather than silently dropped.
    let mut value = serde_json::to_value(&data).unwrap();
    value["ui"]["secret"] = json!("x");
    std::fs::write(&store.path, serde_json::to_vec(&value).unwrap()).unwrap();
    assert!(store.load().is_err());
}

#[tokio::test]
async fn ui_preferences_are_exposed_and_the_tray_state_is_never_assumed() {
    let dir = tempfile::tempdir().unwrap();
    let r = runtime(&dir);
    let ui = r.snapshot().await.ui;
    assert!(
        !ui.tray_available && !ui.tray_popover,
        "no tray until the shell reports one"
    );
    assert!(!ui.close_notice_seen);
    r.set_tray_status(true, true).await;
    assert!(r.snapshot().await.ui.tray_popover);
    let prefs = r.set_ui(Some(false), None).await.unwrap();
    assert_eq!(prefs.close_to_tray, Some(false));
    r.set_ui(None, Some(true)).await.unwrap();
    let ui = r.snapshot().await.ui;
    assert!(!ui.close_to_tray && ui.close_notice_seen);
    // Persisted, and an import (which replaces configuration only) does not reset it.
    r.import(&serde_json::to_string(&Config::default()).unwrap(), true)
        .await
        .unwrap();
    let reopened = Runtime::test(Storage {
        path: dir.path().join("zanryo-v1.json"),
    });
    assert!(reopened.snapshot().await.ui.close_notice_seen);
}

#[tokio::test]
async fn tray_tooltip_counts_tracked_sources_and_those_needing_attention() {
    let dir = tempfile::tempdir().unwrap();
    let r = runtime(&dir);
    assert_eq!(r.snapshot().await.tooltip(), "Zanryo");
    let (a, b) = (source(String::new(), None), source(String::new(), None));
    let mut off = source(String::new(), None);
    off.enabled = false;
    r.save_config(Config {
        sources: vec![a.clone(), b.clone(), off],
        ..Default::default()
    })
    .await
    .unwrap();
    // Two enabled sources without a measure are waiting: they need a look. Disabled ones are not counted.
    assert_eq!(
        r.snapshot().await.tooltip(),
        "Zanryo · 2 sources suivies · 2 à vérifier"
    );
    {
        let mut s = r.state.lock().await;
        for (source, identity) in [(&a, "a".repeat(64)), (&b, "b".repeat(64))] {
            let mut measured = observation();
            measured.source_id = identity.clone();
            s.data.records.push(Record {
                source_id: source.id.clone(),
                identity: Some(identity),
                latest: Some(measured),
                last_attempt: Some(Utc::now()),
                error: None,
            });
        }
    }
    assert_eq!(r.snapshot().await.tooltip(), "Zanryo · 2 sources suivies");
    // A Hub source joins the count only while the Hub is connected, and a stale window is flagged.
    hub_ready(&r, KEY_A, &[("codex-vm", "Codex VM")]).await;
    assert_eq!(
        r.snapshot().await.tooltip(),
        "Zanryo · 3 sources suivies · 1 à vérifier"
    );
    r.state.lock().await.data.config.hub.enabled = false;
    assert_eq!(r.snapshot().await.tooltip(), "Zanryo · 2 sources suivies");
}

#[test]
fn every_handler_is_declared_in_the_build_manifest_and_granted_to_main() {
    // Commands without a permission cannot be invoked: keep build.rs, lib.rs and capabilities aligned.
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let lib = std::fs::read_to_string(root.join("src/lib.rs")).unwrap();
    let handler = lib
        .split("generate_handler![")
        .nth(1)
        .and_then(|rest| rest.split("])").next())
        .unwrap();
    let handlers: Vec<String> = handler
        .split(',')
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .collect();
    let build = std::fs::read_to_string(root.join("build.rs")).unwrap();
    let declared = build
        .split("COMMANDS: &[&str] = &[")
        .nth(1)
        .and_then(|rest| rest.split("];").next())
        .unwrap();
    let declared: Vec<String> = declared
        .split(',')
        .map(|name| name.trim().trim_matches('"').to_string())
        .filter(|name| !name.is_empty())
        .collect();
    assert_eq!(handlers, declared);
    let permission = |name: &str| format!("allow-{}", name.replace('_', "-"));
    let capability = |file: &str| -> Vec<String> {
        let value: Value = serde_json::from_str(
            &std::fs::read_to_string(root.join("capabilities").join(file)).unwrap(),
        )
        .unwrap();
        value["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p.as_str().unwrap().to_string())
            .collect()
    };
    let main = capability("default.json");
    for name in &handlers {
        assert!(main.contains(&permission(name)), "main lacks {name}");
    }
    // The tray popover reads the snapshot, opens or quits the app, and drives its quick settings
    // (alerts on/off, keep in tray, refresh). No config, source, key or destination command.
    let tray = capability("tray.json");
    let commands: Vec<&String> = tray.iter().filter(|p| p.starts_with("allow-")).collect();
    assert_eq!(
        commands.iter().map(|p| p.as_str()).collect::<Vec<_>>(),
        [
            "allow-get-snapshot",
            "allow-tray-ready",
            "allow-tray-resize",
            "allow-hide-tray",
            "allow-show-main",
            "allow-quit-app",
            "allow-save-notifications",
            "allow-set-close-to-tray",
            "allow-refresh-source",
            "allow-test-hub"
        ]
    );
    assert!(tray.iter().all(|p| !p.starts_with("core:default")));
}
