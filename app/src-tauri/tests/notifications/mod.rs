use super::*;
use crate::notifications::{
    Channel, DISCORD_AVATAR, DeliveryStatus, Destination, DestinationInput, Settings, Transport,
    valid_discord, valid_telegram,
};
use std::sync::atomic::{AtomicUsize, Ordering};

const WEBHOOK: &str = "https://discord.com/api/webhooks/123/FAKE_TOKEN";
const TOKEN: &str = "123:FAKE_TOKEN";

async fn seed(rt: &Runtime, observation: &Observation) {
    let mut s = rt.state.lock().await;
    s.data.config.sources = vec![Source {
        id: "local".into(),
        label: "Private name".into(),
        enabled: true,
        binary: "".into(),
        codex_home: None,
        provider: "codex".into(),
        profile_dir: None,
        hub_source_id: None,
    }];
    s.data.records = vec![Record {
        source_id: "local".into(),
        identity: Some(observation.source_id.clone()),
        latest: Some(observation.clone()),
        ..Default::default()
    }];
}

#[tokio::test]
async fn persistent_cooldown_is_shared_by_tests_and_automatic_delivery_without_shortening() {
    let server = sink(429, "{}", "Retry-After: 172800\r\n", 0).await;
    let dir = tempfile::tempdir().unwrap();
    let mut rt = runtime(&dir);
    rt.notification_endpoint = Some(server.config.url.parse().unwrap());
    rt.set_notification_destination(input(Channel::Discord))
        .await
        .unwrap();
    rt.save_notifications(true, 80.0, true).await.unwrap();
    let high = measured(90.0, 0);
    seed(&rt, &high).await;
    let before = Utc::now();
    assert_eq!(
        rt.test_notification(Channel::Discord)
            .await
            .unwrap()
            .retry_after,
        Some(172800)
    );
    let saved = rt.storage.load().unwrap();
    assert!(
        saved.notifications.discord.cooldown_until.unwrap()
            >= before + chrono::Duration::seconds(172800)
    );
    rt.set_notification_destination(input(Channel::Discord))
        .await
        .unwrap();
    assert_eq!(
        rt.storage
            .load()
            .unwrap()
            .notifications
            .discord
            .cooldown_until,
        saved.notifications.discord.cooldown_until
    );
    rt.state
        .lock()
        .await
        .data
        .notifications
        .discord
        .next_test_at = None;
    rt.notify_local("local", &high).await.unwrap();
    assert_eq!(
        rt.test_notification(Channel::Discord).await.unwrap().status,
        DeliveryStatus::RateLimited
    );
    assert_eq!(server.count.load(Ordering::SeqCst), 1);
    assert!(
        rt.storage
            .load()
            .unwrap()
            .notifications
            .transitions
            .is_empty()
    );
}

#[tokio::test]
async fn storage_failure_prevents_both_automatic_and_explicit_network_sends() {
    let server = sink(200, r#"{"id":"123"}"#, "", 0).await;
    let dir = tempfile::tempdir().unwrap();
    let mut rt = runtime(&dir);
    rt.notification_endpoint = Some(server.config.url.parse().unwrap());
    rt.set_notification_destination(input(Channel::Discord))
        .await
        .unwrap();
    rt.save_notifications(true, 80.0, true).await.unwrap();
    let high = measured(90.0, 0);
    seed(&rt, &high).await;
    rt.storage.path = dir.path().join("directory-not-file");
    std::fs::create_dir(&rt.storage.path).unwrap();
    assert!(rt.test_notification(Channel::Discord).await.is_err());
    assert!(rt.notify_local("local", &high).await.is_err());
    assert_eq!(server.count.load(Ordering::SeqCst), 0);
    let state = rt.state.lock().await;
    assert!(state.data.notifications.transitions.is_empty());
    assert!(state.data.notifications.discord.next_test_at.is_none());
}

#[tokio::test]
async fn automatic_deduplication_survives_a_runtime_restart() {
    let server = sink(200, r#"{"id":"123"}"#, "", 0).await;
    let dir = tempfile::tempdir().unwrap();
    let mut rt = runtime(&dir);
    rt.notification_endpoint = Some(server.config.url.parse().unwrap());
    rt.set_notification_destination(input(Channel::Discord))
        .await
        .unwrap();
    rt.save_notifications(true, 80.0, true).await.unwrap();
    let high = measured(90.0, 0);
    seed(&rt, &high).await;
    rt.notify_local("local", &high).await.unwrap();
    let mut restarted = runtime(&dir);
    restarted.notification_endpoint = Some(server.config.url.parse().unwrap());
    restarted.state.lock().await.notification_secrets.set(
        Channel::Discord,
        Some(input(Channel::Discord).checked().unwrap()),
    );
    let next = measured(95.0, 1);
    seed(&restarted, &next).await;
    restarted.notify_local("local", &next).await.unwrap();
    assert_eq!(server.count.load(Ordering::SeqCst), 1);
}

#[cfg(windows)]
#[tokio::test]
#[ignore = "Explicit Windows vault smoke: fake destinations, random slots, no delivery"]
async fn windows_notification_vault_roundtrip() {
    struct Cleanup(String);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = hub::store_key(&self.0, None);
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let rt = runtime(&dir);
    for channel in Channel::ALL {
        let mut destination = input(channel);
        destination.remember = true;
        rt.set_notification_destination(destination).await.unwrap();
        let slot = rt
            .state
            .lock()
            .await
            .data
            .notifications
            .channel(channel)
            .credential_ref
            .clone()
            .unwrap();
        let _cleanup = Cleanup(slot.clone());
        let restarted = Runtime::open(
            Storage {
                path: rt.storage.path.clone(),
            },
            None,
        );
        let snapshot = restarted.snapshot().await;
        let view = match channel {
            Channel::Discord => snapshot.notifications.discord,
            Channel::Telegram => snapshot.notifications.telegram,
        };
        assert!(view.configured && view.persisted);
        assert!(
            !std::fs::read_to_string(&rt.storage.path)
                .unwrap()
                .contains("FAKE_TOKEN")
        );
        rt.remove_notification_destination(channel).await.unwrap();
        assert!(hub::saved_key(&slot).unwrap().is_none());
    }
}
pub(super) struct Sink {
    pub(super) config: HubConfig,
    requests: Arc<Mutex<Vec<(String, Value)>>>,
    pub(super) count: Arc<AtomicUsize>,
    task: tokio::task::JoinHandle<()>,
}
impl Drop for Sink {
    fn drop(&mut self) {
        self.task.abort();
    }
}
pub(super) async fn sink(status: u16, body: &str, extra: &str, delay_ms: u64) -> Sink {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let config = HubConfig {
        url: format!("http://{}", listener.local_addr().unwrap()),
        enabled: true,
        allow_insecure_local: true,
        ..Default::default()
    };
    let requests = Arc::new(Mutex::new(vec![]));
    let captured = requests.clone();
    let count = Arc::new(AtomicUsize::new(0));
    let calls = count.clone();
    let body = body.to_string();
    let extra = extra.to_string();
    let task = tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let captured = captured.clone();
            let calls = calls.clone();
            let body = body.clone();
            let extra = extra.clone();
            tokio::spawn(async move {
                let mut request = vec![];
                let mut buffer = [0_u8; 4096];
                loop {
                    let n = stream.read(&mut buffer).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    request.extend_from_slice(&buffer[..n]);
                    if let Some(end) = request.windows(4).position(|s| s == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&request[..end]).to_string();
                        let length = headers
                            .lines()
                            .find_map(|s| {
                                s.to_ascii_lowercase()
                                    .strip_prefix("content-length: ")
                                    .and_then(|s| s.parse::<usize>().ok())
                            })
                            .unwrap_or(0);
                        if request.len() >= end + 4 + length {
                            calls.fetch_add(1, Ordering::SeqCst);
                            captured.lock().await.push((
                                headers,
                                serde_json::from_slice(&request[end + 4..end + 4 + length])
                                    .unwrap_or(Value::Null),
                            ));
                            break;
                        }
                    }
                }
                if delay_ms > 0 {
                    tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                }
                let reply = format!(
                    "HTTP/1.1 {status} Fixture\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes()).await;
            });
        }
    });
    Sink {
        config,
        requests,
        count,
        task,
    }
}
fn input(channel: Channel) -> DestinationInput {
    serde_json::from_value(match channel {
        Channel::Discord => json!({"channel":"discord","webhook":WEBHOOK,"remember":false}),
        Channel::Telegram => {
            json!({"channel":"telegram","token":TOKEN,"chat_id":"-100123","remember":false})
        }
    })
    .unwrap()
}
fn measured(used: f64, second: i64) -> Observation {
    let mut o = observation();
    o.source_id = "a".repeat(64);
    o.label = "Private name @everyone".into();
    o.observed_at = Utc::now() + chrono::Duration::seconds(second);
    o.windows[0].used_percent = used;
    o
}

#[test]
fn strict_destinations_and_no_cross_channel_fields() {
    assert!(valid_discord(WEBHOOK));
    for value in [
        "http://discord.com/api/webhooks/1/t",
        "https://discord.com:443/api/webhooks/1/t",
        "https://user@discord.com/api/webhooks/1/t",
        "https://discord.com/api/webhooks/1/t?wait=true",
        "https://discord.com/api/webhooks/1/t#f",
        "https://discord.com/api/webhooks/%31/t",
        "https://evil.test/api/webhooks/1/t",
        "https://discord.com/api/webhooks/１/t",
        "https://discord.com/api/webhooks/1/t/",
    ] {
        assert!(!valid_discord(value));
    }
    for chat in ["1", "-100123", "@canal_1", "0001"] {
        assert!(valid_telegram(TOKEN, chat));
    }
    for chat in ["0", "-000", "+1", "@", "a/b", " 1", "１２", "1\n"] {
        assert!(!valid_telegram(TOKEN, chat));
    }
    for token in ["1:abc/def", "1:abc?", "1:abc:xyz", "1:", ":abc"] {
        assert!(!valid_telegram(token, "1"));
    }
    let mut mixed = input(Channel::Discord);
    mixed.token = Some(TOKEN.into());
    assert!(mixed.checked().is_err());
    let secret = input(Channel::Telegram).checked().unwrap();
    assert!(Destination::restore(&secret.stored(), Channel::Telegram).is_ok());
    assert!(Destination::restore(&secret.stored(), Channel::Discord).is_err());
}
#[test]
fn transitions_survive_restart_and_never_include_labels() {
    let mut settings = Settings::default();
    let low = measured(20.0, 0);
    assert!(settings.plan(Channel::Discord, &low).is_none());
    let high = measured(80.0, 1);
    let text = settings.plan(Channel::Discord, &high).unwrap();
    assert!(text.contains("80.0%") && text.contains("desktop") && !text.contains(&high.label));
    let mut restored: Settings =
        serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
    assert!(
        restored
            .plan(Channel::Discord, &measured(95.0, 2))
            .is_none()
    );
    assert!(restored.plan(Channel::Discord, &low).is_none());
    assert!(restored.plan(Channel::Telegram, &high).is_some());
    assert!(
        restored
            .plan(Channel::Discord, &measured(79.0, 3))
            .unwrap()
            .contains("retour sous")
    );
    assert!(
        restored
            .plan(Channel::Discord, &measured(78.0, 4))
            .is_none()
    );
    restored.recovery = false;
    assert!(
        restored
            .plan(Channel::Discord, &measured(90.0, 5))
            .is_some()
    );
    assert!(
        restored
            .plan(Channel::Discord, &measured(20.0, 6))
            .is_none()
    );
    assert!(
        restored
            .plan(Channel::Discord, &measured(81.0, 7))
            .is_some()
    );
}
#[test]
fn reactivating_a_rule_rebases_cycle_and_keeps_real_exhaustion() {
    let mut settings = Settings::default();
    let mut old = measured(100.0, 0);
    let at = old.observed_at;
    old.windows[0].resets_at = Some(at + chrono::Duration::minutes(1));
    assert!(
        settings
            .plan_for_source(Channel::Discord, "local", &old)
            .is_some()
    );

    settings
        .source_rules
        .push(crate::notifications::SourceRule {
            source_id: "local".into(),
            enabled: false,
            threshold: 80.0,
        });
    let mut baseline = old.clone();
    baseline.observed_at = at + chrono::Duration::minutes(2);
    baseline.windows[0].resets_at = Some(at + chrono::Duration::hours(5));
    baseline.windows[0].used_percent = 90.0;
    assert!(
        settings
            .plan_for_source(Channel::Discord, "local", &baseline)
            .is_none()
    );
    settings.source_rules[0].enabled = true;
    settings.rebase(&[Record {
        source_id: "local".into(),
        latest: Some(baseline.clone()),
        ..Default::default()
    }]);

    let mut repeat = baseline;
    repeat.observed_at += chrono::Duration::minutes(1);
    assert!(
        settings
            .plan_for_source(Channel::Discord, "local", &repeat)
            .is_none()
    );
    repeat.observed_at += chrono::Duration::minutes(1);
    repeat.windows[0].used_percent = 100.0;
    let text = settings
        .plan_for_source(Channel::Discord, "local", &repeat)
        .unwrap();
    assert!(text.contains("quota épuisé"));
    repeat.observed_at += chrono::Duration::minutes(1);
    assert!(
        settings
            .plan_for_source(Channel::Discord, "local", &repeat)
            .is_none()
    );
}

#[test]
fn a_reading_without_a_reset_does_not_hide_exhaustion_in_the_next_cycle() {
    for rebase in [false, true] {
        let mut settings = Settings::default();
        let mut initial = measured(100.0, 0);
        let at = initial.observed_at;
        initial.windows[0].resets_at = Some(at + chrono::Duration::minutes(1));
        assert!(settings.plan(Channel::Discord, &initial).is_some());

        let mut middle = initial.clone();
        middle.observed_at = at + chrono::Duration::seconds(30);
        middle.windows[0].used_percent = 90.0;
        middle.windows[0].resets_at = None;
        if rebase {
            settings.rebase(&[Record {
                source_id: initial.source_id.clone(),
                latest: Some(middle.clone()),
                ..Default::default()
            }]);
        } else {
            assert!(settings.plan(Channel::Discord, &middle).is_none());
        }

        let mut next = initial;
        next.observed_at = at + chrono::Duration::minutes(2);
        next.windows[0].resets_at = Some(at + chrono::Duration::hours(5));
        assert!(
            settings
                .plan(Channel::Discord, &next)
                .unwrap()
                .contains("quota épuisé")
        );
        next.observed_at += chrono::Duration::seconds(1);
        assert!(settings.plan(Channel::Discord, &next).is_none());
    }
}

#[test]
fn only_a_confirmed_new_cycle_rearms_high_and_payloads_are_bounded() {
    let mut settings = Settings::default();
    let mut high = measured(90.0, 0);
    let at = high.observed_at;
    high.windows[0].resets_at = Some(at + chrono::Duration::seconds(60));
    assert!(settings.plan(Channel::Discord, &high).is_some());
    high.observed_at = at + chrono::Duration::seconds(30);
    high.windows[0].resets_at = Some(at + chrono::Duration::seconds(61));
    assert!(settings.plan(Channel::Discord, &high).is_none());
    high.observed_at = at + chrono::Duration::seconds(70);
    high.windows[0].resets_at = None;
    assert!(settings.plan(Channel::Discord, &high).is_none());
    high.observed_at = at + chrono::Duration::seconds(80);
    high.windows[0].resets_at = Some(at + chrono::Duration::seconds(90));
    assert!(settings.plan(Channel::Discord, &high).is_none());
    high.observed_at = at + chrono::Duration::seconds(100);
    high.windows[0].resets_at = Some(at + chrono::Duration::seconds(190));
    assert!(settings.plan(Channel::Discord, &high).is_some());
    let mut many = measured(100.0, 200);
    many.windows = (0..32)
        .map(|i| {
            let mut w = many.windows[0].clone();
            w.window = format!("window-{i}-{}", "a".repeat(48));
            w
        })
        .collect();
    let text = Settings::default().plan(Channel::Discord, &many).unwrap();
    assert!(text.len() < 2000 && text.contains("autres transitions"));
}
#[tokio::test]
async fn provider_acceptance_mentions_and_telegram_payload() {
    for channel in Channel::ALL {
        let server = sink(
            200,
            if channel == Channel::Discord {
                r#"{"id":"123456"}"#
            } else {
                r#"{"ok":true}"#
            },
            "",
            0,
        )
        .await;
        let mut transport = Transport::new(2).unwrap();
        transport.endpoint = Some(server.config.url.parse().unwrap());
        assert_eq!(
            transport
                .send(
                    &input(channel).checked().unwrap(),
                    "Fixed fixture",
                    &CancellationToken::new()
                )
                .await
                .status,
            DeliveryStatus::Sent
        );
        let requests = server.requests.lock().await;
        let (headers, body) = &requests[0];
        if channel == Channel::Discord {
            assert!(headers.starts_with("POST /api/webhooks/123/FAKE_TOKEN?wait=true "));
            assert_eq!(
                body,
                &json!({"username":"Zanryo","avatar_url":DISCORD_AVATAR,"content":"Fixed fixture","allowed_mentions":{"parse":[]}})
            );
        } else {
            assert!(headers.starts_with("POST /bot123:FAKE_TOKEN/sendMessage "));
            assert_eq!(body, &json!({"text":"Fixed fixture","chat_id":"-100123"}));
        }
    }
}
#[tokio::test]
async fn provider_failures_limits_redirects_timeout_and_cancellation_never_retry() {
    for (status, body, extra, channel, expected) in [
        (
            200,
            r#"{"id":"not-numeric"}"#,
            "",
            Channel::Discord,
            DeliveryStatus::Failed,
        ),
        (204, "", "", Channel::Discord, DeliveryStatus::Failed),
        (
            200,
            r#"{"ok":false,"description":"sensitive-provider-reply"}"#,
            "",
            Channel::Telegram,
            DeliveryStatus::Failed,
        ),
        (
            302,
            "",
            "Location: http://127.0.0.1:1/never\r\n",
            Channel::Discord,
            DeliveryStatus::Failed,
        ),
        (
            429,
            r#"{"parameters":{"retry_after":90}}"#,
            "Retry-After: 12\r\n",
            Channel::Telegram,
            DeliveryStatus::RateLimited,
        ),
        (
            200,
            r#"{"ok":false,"error_code":429,"parameters":{"retry_after":90}}"#,
            "",
            Channel::Telegram,
            DeliveryStatus::RateLimited,
        ),
    ] {
        let server = sink(status, body, extra, 0).await;
        let mut transport = Transport::new(1).unwrap();
        transport.endpoint = Some(server.config.url.parse().unwrap());
        let result = transport
            .send(
                &input(channel).checked().unwrap(),
                "Fixture",
                &CancellationToken::new(),
            )
            .await;
        assert_eq!(result.status, expected);
        if expected == DeliveryStatus::RateLimited {
            assert_eq!(result.retry_after, Some(90));
        }
        assert!(!result.message.contains("sensitive") && !result.message.contains("FAKE_TOKEN"));
        assert_eq!(server.count.load(Ordering::SeqCst), 1);
    }
    for (body, delay) in [("x".repeat(65537), 0), ("{}".into(), 1400)] {
        let server = sink(200, &body, "", delay).await;
        let mut transport = Transport::new(1).unwrap();
        transport.endpoint = Some(server.config.url.parse().unwrap());
        assert_eq!(
            transport
                .send(
                    &input(Channel::Discord).checked().unwrap(),
                    "Fixture",
                    &CancellationToken::new()
                )
                .await
                .status,
            DeliveryStatus::Failed
        );
        assert_eq!(server.count.load(Ordering::SeqCst), 1);
    }
    let server = sink(200, r#"{"id":"123"}"#, "", 0).await;
    let mut transport = Transport::new(1).unwrap();
    transport.endpoint = Some(server.config.url.parse().unwrap());
    let cancel = CancellationToken::new();
    cancel.cancel();
    assert_eq!(
        transport
            .send(
                &input(Channel::Discord).checked().unwrap(),
                "Fixture",
                &cancel
            )
            .await
            .status,
        DeliveryStatus::Failed
    );
    assert_eq!(server.count.load(Ordering::SeqCst), 0);
}
#[tokio::test]
async fn hub_test_contract_and_older_servers() {
    for (status, body, extra, expected) in [
        (
            200,
            r#"{"destination":"discord","status":"sent"}"#,
            "",
            DeliveryStatus::Sent,
        ),
        (
            200,
            r#"{"destination":"telegram","status":"sent"}"#,
            "",
            DeliveryStatus::Failed,
        ),
        (404, "sensitive", "", DeliveryStatus::Unavailable),
        (405, "sensitive", "", DeliveryStatus::Unavailable),
        (409, "sensitive", "", DeliveryStatus::NotConfigured),
        (
            429,
            "sensitive",
            "Retry-After: 123\r\n",
            DeliveryStatus::RateLimited,
        ),
        (502, "sensitive", "", DeliveryStatus::Failed),
    ] {
        let server = sink(status, body, extra, 0).await;
        let result = Hub::new(&server.config, 1)
            .unwrap()
            .test_alert(KEY_A, Channel::Discord, &CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(result.status, expected);
        if status == 429 {
            assert_eq!(result.retry_after, Some(123));
        }
        assert!(!result.message.contains("sensitive"));
        let requests = server.requests.lock().await;
        assert_eq!(requests.len(), 1);
        assert!(requests[0].0.starts_with("POST /v1/alert-settings/test "));
        assert_eq!(requests[0].1, json!({"destination":"discord"}));
    }
    for status in [400, 401, 500] {
        let server = sink(status, "sensitive-provider-reply", "", 0).await;
        let error = Hub::new(&server.config, 1)
            .unwrap()
            .test_alert(KEY_A, Channel::Telegram, &CancellationToken::new())
            .await
            .unwrap_err();
        assert!(!error.contains("sensitive"));
        assert_eq!(
            server.requests.lock().await[0].1,
            json!({"destination":"telegram"})
        );
    }
}
#[tokio::test]
async fn runtime_tests_are_explicit_persisted_and_do_not_change_transitions_or_leak_secrets() {
    let server = sink(200, r#"{"id":"123"}"#, "", 0).await;
    let dir = tempfile::tempdir().unwrap();
    let mut rt = runtime(&dir);
    rt.notification_endpoint = Some(server.config.url.parse().unwrap());
    rt.set_notification_destination(input(Channel::Discord))
        .await
        .unwrap();
    rt.save_notifications(true, 80.0, true).await.unwrap();
    let snapshot = serde_json::to_string(&rt.snapshot().await).unwrap();
    assert!(!snapshot.contains("FAKE_TOKEN") && !snapshot.contains(WEBHOOK));
    assert_eq!(server.count.load(Ordering::SeqCst), 0);
    assert_eq!(
        rt.test_notification(Channel::Discord).await.unwrap().status,
        DeliveryStatus::Sent
    );
    assert_eq!(
        rt.test_notification(Channel::Discord).await.unwrap().status,
        DeliveryStatus::RateLimited
    );
    assert_eq!(server.count.load(Ordering::SeqCst), 1);
    let data = rt.storage.load().unwrap();
    assert!(data.notifications.transitions.is_empty());
    let disk = std::fs::read_to_string(&rt.storage.path).unwrap();
    assert!(!disk.contains("FAKE_TOKEN") && !disk.contains(WEBHOOK));
    let restarted = runtime(&dir);
    assert!(!restarted.snapshot().await.notifications.discord.configured);
    assert!(
        restarted
            .snapshot()
            .await
            .notifications
            .discord
            .next_test_at
            .is_some()
    );
    let exported = serde_json::to_string(&data.config).unwrap();
    assert!(!exported.contains("notification"));
    rt.import(&exported, true).await.unwrap();
    let snap = rt.snapshot().await;
    assert!(!snap.notifications.enabled && !snap.notifications.discord.configured);
    assert_eq!(server.count.load(Ordering::SeqCst), 1);
}
#[tokio::test]
async fn runtime_only_alerts_fresh_current_enabled_local_observations_and_reserves_before_send() {
    let server = sink(502, "sensitive-provider-reply", "", 0).await;
    let dir = tempfile::tempdir().unwrap();
    let mut rt = runtime(&dir);
    rt.notification_endpoint = Some(server.config.url.parse().unwrap());
    rt.set_notification_destination(input(Channel::Discord))
        .await
        .unwrap();
    let high = measured(90.0, 0);
    {
        let mut state = rt.state.lock().await;
        state.data.config.sources.push(Source {
            id: "local".into(),
            label: "Private name".into(),
            enabled: true,
            binary: "".into(),
            codex_home: None,
            provider: "codex".into(),
            profile_dir: None,
            hub_source_id: None,
        });
        state.data.records.push(Record {
            source_id: "local".into(),
            identity: Some(high.source_id.clone()),
            latest: Some(high.clone()),
            ..Default::default()
        });
    }
    rt.notify_local("local", &high).await.unwrap();
    rt.save_notifications(true, 80.0, true).await.unwrap();
    rt.state.lock().await.data.records[0].error = Some("failed".into());
    rt.notify_local("local", &high).await.unwrap();
    rt.state.lock().await.data.records[0].error = None;
    rt.state.lock().await.data.config.sources[0].enabled = false;
    rt.notify_local("local", &high).await.unwrap();
    rt.state.lock().await.data.config.sources[0].enabled = true;
    let mut stale = high.clone();
    stale.observed_at -= chrono::Duration::minutes(31);
    seed(&rt, &stale).await;
    rt.notify_local("local", &stale).await.unwrap();
    let mut expired = high.clone();
    expired.observed_at -= chrono::Duration::seconds(2);
    expired.windows[0].resets_at = Some(Utc::now() - chrono::Duration::seconds(1));
    seed(&rt, &expired).await;
    rt.notify_local("local", &expired).await.unwrap();
    seed(&rt, &high).await;
    let mut old = high.clone();
    old.id = id();
    rt.notify_local("local", &old).await.unwrap();
    assert_eq!(server.count.load(Ordering::SeqCst), 0);
    rt.notify_local("local", &high).await.unwrap();
    rt.notify_local("local", &high).await.unwrap();
    assert_eq!(server.count.load(Ordering::SeqCst), 1);
    let data = rt.storage.load().unwrap();
    assert_eq!(data.notifications.transitions.len(), 1);
    assert_eq!(
        data.notifications.discord.last_result.unwrap().status,
        DeliveryStatus::Failed
    );
    assert!(
        !server.requests.lock().await[0]
            .1
            .to_string()
            .contains("Private name")
    );
    rt.remove_notification_destination(Channel::Discord)
        .await
        .unwrap();
    assert!(!rt.snapshot().await.notifications.discord.configured);
}
