use super::*;
use crate::notifications::{Channel, DestinationInput};

#[test]
fn legacy_sources_and_unknown_windows() {
    let legacy = json!({"id":"old","label":"Codex","enabled":true,"binary":"","codex_home":null});
    let s: Source = serde_json::from_value(legacy).unwrap();
    assert_eq!(s.provider, "codex");
    assert!(s.profile_dir.is_none() && s.hub_source_id.is_none());
    let mut config = Config::default();
    config.sources.push(s.clone());
    assert!(config.validate().is_ok());
    config.sources[0].provider = "grok".into();
    config.sources[0].profile_dir = Some("relative-profile".into());
    assert!(config.validate().is_err());
    config.sources[0].profile_dir = None;
    config.sources[0].codex_home = Some("/unrelated-codex".into());
    assert!(config.validate().is_err());

    let mut window = observation().windows.remove(0);
    window.window_minutes = None;
    assert!(window.validate(Utc::now()));
    let value = serde_json::to_value(window).unwrap();
    assert!(value.get("window_minutes").is_none() || value["window_minutes"].is_null());
    assert_eq!(value["used_percent"], 25.0);
}

#[tokio::test]
async fn declared_link_blocks_existing_queue_and_local_alert_even_if_hub_offline() {
    let dir = tempfile::tempdir().unwrap();
    let server = mock("401").await;
    let mut rt = runtime(&dir);
    rt.notification_endpoint = Some(server.config.url.parse().unwrap());
    rt.set_notification_destination(DestinationInput {
        channel: Channel::Discord,
        webhook: Some("https://discord.com/api/webhooks/123/FAKE_TOKEN".into()),
        token: None,
        chat_id: None,
        remember: false,
    })
    .await
    .unwrap();
    rt.save_notifications(true, 80.0, true).await.unwrap();
    let mut src = source(String::new(), None);
    src.id = "local".into();
    let mut obs = observation();
    obs.source_id = "a".repeat(64);
    obs.windows[0].used_percent = 90.0;
    {
        let mut state = rt.state.lock().await;
        state.data.config.sources = vec![src.clone()];
        state.data.records = vec![Record {
            source_id: src.id.clone(),
            identity: Some(obs.source_id.clone()),
            latest: Some(obs.clone()),
            ..Default::default()
        }];
        state.data.history.push(obs.clone());
        state.data.pending.push(Pending {
            observation: obs.clone(),
            attempts: 1,
            next_attempt: Utc::now(),
            blocked: false,
            error: None,
        });
    }
    let mut config = rt.snapshot().await.config;
    config.sources[0].hub_source_id = Some("hub-source".into());
    assert!(!config.hub.enabled);
    rt.save_config(config).await.unwrap();
    let saved = rt.storage.load().unwrap();
    assert_eq!(saved.history.len(), 1);
    assert_eq!(saved.pending.len(), 1);
    assert!(saved.pending[0].blocked);
    assert_eq!(saved.pending[0].observation.id, obs.id);
    rt.notify_local("local", &obs).await.unwrap();
    assert!(server.state.lock().await.requests.is_empty());
    assert!(
        rt.storage
            .load()
            .unwrap()
            .notifications
            .transitions
            .is_empty()
    );
    let mut config = rt.snapshot().await.config;
    config.sources[0].hub_source_id = None;
    rt.save_config(config).await.unwrap();
    rt.notify_local("local", &obs).await.unwrap();
    assert_eq!(server.state.lock().await.requests.len(), 1);
}

#[tokio::test]
async fn hub_links_belong_to_the_configured_destination() {
    let dir = tempfile::tempdir().unwrap();
    let rt = runtime(&dir);
    let mut config = Config::default();
    config.hub.url = "https://hub-a.example.invalid".into();
    config.hub.enabled = true;
    config.sources.push(source(String::new(), None));
    rt.save_config(config).await.unwrap();
    rt.set_key(KEY_A.into(), false).await.unwrap();

    let mut config = rt.snapshot().await.config;
    config.sources[0].hub_source_id = Some("linked-hub-source".into());
    rt.save_config(config.clone()).await.unwrap();
    rt.set_key(KEY_A.into(), false).await.unwrap();
    assert_eq!(
        rt.snapshot().await.config.sources[0].hub_source_id,
        config.sources[0].hub_source_id
    );

    config.hub.enabled = false;
    rt.save_config(config.clone()).await.unwrap();
    assert_eq!(
        rt.snapshot().await.config.sources[0].hub_source_id,
        config.sources[0].hub_source_id
    );
    rt.set_key(KEY_B.into(), false).await.unwrap();
    assert!(
        rt.storage.load().unwrap().config.sources[0]
            .hub_source_id
            .is_none()
    );

    rt.save_config(config.clone()).await.unwrap();
    config.hub.url = "https://hub-b.example.invalid".into();
    rt.save_config(config.clone()).await.unwrap();
    assert!(
        rt.storage.load().unwrap().config.sources[0]
            .hub_source_id
            .is_none()
    );

    config.hub.enabled = true;
    rt.import(&serde_json::to_string(&config).unwrap(), true)
        .await
        .unwrap();
    let saved = rt.storage.load().unwrap().config;
    assert!(!saved.hub.enabled);
    assert!(saved.sources[0].hub_source_id.is_none());
}

fn antigravity_source(dir: &std::path::Path, high_window: &str) -> Source {
    let stub = dir.join("agy_stub.rs");
    let exe = dir.join(if cfg!(windows) { "agy.exe" } else { "agy" });
    std::fs::write(&stub, r###"
fn main() {
    std::thread::sleep(std::time::Duration::from_millis(50));
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--version"] {
        println!("1.5.2");
    } else {
        assert_eq!(args, ["-p", "/usage", "--output-format", "json"]);
        println!("{}", r#"{"status":"SUCCESS","num_turns":0,"command":{"name":"usage","data":{"groups":[{"buckets":[{"id":"gemini-weekly","window":"weekly","remaining_fraction":0.8},{"id":"gemini-HIGH_WINDOW","window":"HIGH_WINDOW","remaining_fraction":0.05}]}]}}}"#);
    }
}
"###.replace("HIGH_WINDOW", high_window)).unwrap();
    assert!(
        std::process::Command::new("rustc")
            .args(["--edition", "2024"])
            .arg(&stub)
            .arg("-o")
            .arg(&exe)
            .status()
            .unwrap()
            .success()
    );

    let mut source = source(exe.to_string_lossy().into_owned(), None);
    source.id = "agy".into();
    source.provider = "antigravity".into();
    source.profile_dir = Some(dir.to_string_lossy().into_owned());
    source
}

#[tokio::test]
async fn unknown_window_duration_stays_local_and_alerts_with_sync_enabled() {
    let dir = tempfile::tempdir().unwrap();
    let src = antigravity_source(dir.path(), "custom");

    let server = mock("401").await;
    let mut rt = runtime(&dir);
    rt.notification_endpoint = Some(server.config.url.parse().unwrap());
    rt.set_notification_destination(DestinationInput {
        channel: Channel::Discord,
        webhook: Some("https://discord.com/api/webhooks/123/FAKE_TOKEN".into()),
        token: None,
        chat_id: None,
        remember: false,
    })
    .await
    .unwrap();
    rt.save_notifications(true, 80.0, true).await.unwrap();
    let config = Config {
        hub: server.config.clone(),
        sources: vec![src],
        ..Config::default()
    };
    rt.save_config(config).await.unwrap();
    rt.set_key(KEY_A.into(), false).await.unwrap();
    rt.refresh("agy").await.unwrap();

    let saved = rt.storage.load().unwrap();
    assert_eq!(saved.history.len(), 1);
    assert!(
        saved.history[0]
            .windows
            .iter()
            .any(|window| window.window_minutes.is_none())
    );
    assert!(saved.pending.is_empty());
    assert_eq!(server.state.lock().await.requests.len(), 1);
    assert_eq!(saved.notifications.transitions.len(), 2);
    assert!(
        saved
            .notifications
            .transitions
            .iter()
            .any(|t| t.minutes.is_none() && t.above)
    );
    assert!(
        saved
            .notifications
            .transitions
            .iter()
            .any(|t| t.minutes.is_some() && !t.above)
    );
}

#[tokio::test]
async fn advertised_unknown_durations_sync_without_starving_known_windows_on_downgrade() {
    let dir = tempfile::tempdir().unwrap();
    let src = antigravity_source(dir.path(), "custom");
    let server = mock("ok").await;
    server.state.lock().await.unknown_duration = true;
    let rt = runtime(&dir);
    rt.save_config(Config {
        hub: server.config.clone(),
        sources: vec![src],
        ..Config::default()
    })
    .await
    .unwrap();
    rt.set_key(KEY_A.into(), false).await.unwrap();
    rt.hub_cycle(true).await.unwrap();
    rt.refresh("agy").await.unwrap();
    let mixed = {
        let mut state = rt.state.lock().await;
        assert_eq!(state.data.pending.len(), 1);
        let pending = state.data.pending[0].clone();
        assert_eq!(pending.observation.windows.len(), 2);
        assert!(
            pending
                .observation
                .windows
                .iter()
                .any(|w| w.window_minutes.is_none())
        );
        assert!(
            pending
                .observation
                .windows
                .iter()
                .any(|w| w.window_minutes.is_some())
        );
        for _ in 0..10 {
            let mut clone = pending.clone();
            clone.observation.id = id();
            state.data.pending.push(clone);
        }
        state.data.pending.push(Pending {
            observation: observation(),
            ..pending.clone()
        });
        pending.observation
    };

    server.state.lock().await.unknown_duration = false;
    rt.hub_cycle(true).await.unwrap();
    let snapshot = rt.snapshot().await;
    assert_eq!(snapshot.pending_count, 11);
    assert_eq!(snapshot.blocked_count, 0);
    assert!(snapshot.sync_error.unwrap().contains("durée inconnue"));
    assert_eq!(server.state.lock().await.events.len(), 1);
    assert!(
        !server
            .state
            .lock()
            .await
            .events
            .contains_key(&(KEY_A.into(), mixed.id.clone()))
    );

    server.state.lock().await.unknown_duration = true;
    rt.hub_cycle(true).await.unwrap();
    rt.hub_cycle(true).await.unwrap();
    assert_eq!(rt.snapshot().await.pending_count, 0);
    {
        let state = server.state.lock().await;
        assert_eq!(state.events.len(), 12);
        let sent = &state.events[&(KEY_A.into(), mixed.id)];
        assert_eq!(sent["windows"], json!(mixed.windows));
    }

    rt.refresh("agy").await.unwrap();
    server.state.lock().await.downgrade_on_post = true;
    rt.hub_cycle(true).await.unwrap();
    let snapshot = rt.snapshot().await;
    assert_eq!(snapshot.pending_count, 1);
    assert_eq!(snapshot.blocked_count, 0);
    assert!(snapshot.sync_error.unwrap().contains("durée inconnue"));
    assert_eq!(server.state.lock().await.events.len(), 12);

    server.state.lock().await.unknown_duration = true;
    rt.hub_cycle(true).await.unwrap();
    assert_eq!(rt.snapshot().await.pending_count, 0);
    assert_eq!(server.state.lock().await.events.len(), 13);

    rt.refresh("agy").await.unwrap();
    {
        let mut state = server.state.lock().await;
        state.downgrade_on_post = true;
        state.fail_read_after_downgrade = true;
    }
    assert!(rt.hub_cycle(true).await.is_err());
    let snapshot = rt.snapshot().await;
    assert_eq!(snapshot.pending_count, 1);
    assert_eq!(snapshot.blocked_count, 0);
    assert_eq!(rt.storage.load().unwrap().pending[0].attempts, 0);
    rt.hub_cycle(true).await.unwrap();
    assert!(
        rt.snapshot()
            .await
            .sync_error
            .unwrap()
            .contains("durée inconnue")
    );

    server.state.lock().await.unknown_duration = true;
    rt.hub_cycle(true).await.unwrap();
    assert_eq!(rt.snapshot().await.pending_count, 0);
    assert_eq!(server.state.lock().await.events.len(), 14);

    rt.refresh("agy").await.unwrap();
    server.state.lock().await.reject_next_observation = true;
    assert!(rt.hub_cycle(true).await.is_err());
    assert_eq!(rt.snapshot().await.blocked_count, 1);
    assert_eq!(server.state.lock().await.events.len(), 14);
}

#[tokio::test]
async fn full_queue_keeps_existing_receipts_and_routes_only_new_local_measure_to_alerts() {
    let dir = tempfile::tempdir().unwrap();
    let src = antigravity_source(dir.path(), "5h");
    let hub = mock("ok").await;
    let delivery = mock("401").await;
    let mut rt = runtime(&dir);
    rt.notification_endpoint = Some(delivery.config.url.parse().unwrap());
    rt.set_notification_destination(DestinationInput {
        channel: Channel::Discord,
        webhook: Some("https://discord.com/api/webhooks/123/FAKE_TOKEN".into()),
        token: None,
        chat_id: None,
        remember: false,
    })
    .await
    .unwrap();
    rt.save_notifications(true, 80.0, true).await.unwrap();
    rt.save_config(Config {
        hub: hub.config.clone(),
        sources: vec![src],
        ..Config::default()
    })
    .await
    .unwrap();
    rt.set_key(KEY_A.into(), false).await.unwrap();
    rt.hub_cycle(true).await.unwrap();
    rt.refresh("agy").await.unwrap();
    assert_eq!(rt.snapshot().await.pending_count, 1);
    assert!(delivery.state.lock().await.requests.is_empty());
    let expected = {
        let mut state = rt.state.lock().await;
        for _ in 1..100 {
            state.data.pending.push(Pending {
                observation: observation(),
                attempts: 0,
                next_attempt: Utc::now(),
                blocked: false,
                error: None,
            });
        }
        state
            .data
            .pending
            .iter()
            .map(|p| p.observation.id.clone())
            .collect::<Vec<_>>()
    };
    rt.refresh("agy").await.unwrap();
    let saved = rt.storage.load().unwrap();
    assert_eq!(saved.history.len(), 2);
    assert_eq!(
        saved
            .pending
            .iter()
            .map(|p| p.observation.id.clone())
            .collect::<Vec<_>>(),
        expected
    );
    assert!(!expected.contains(&saved.history[1].id));
    assert_eq!(delivery.state.lock().await.requests.len(), 1);
    let snapshot = rt.snapshot().await;
    assert!(snapshot.sync_error.unwrap().contains("pleine"));
    assert!(snapshot.remote.error.is_none());
}
