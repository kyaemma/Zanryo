use super::*;
use crate::{
    activity::{Journal, Kind},
    notifications::{Channel, Settings, SourceRule},
};

fn reading(used: f64, minute: i64) -> Observation {
    let mut o = observation();
    o.observed_at = Utc::now() + chrono::Duration::minutes(minute);
    o.windows[0].used_percent = used;
    o
}

#[test]
fn journal_tracks_real_transitions_once_and_separates_identities_and_windows() {
    let mut j = Journal::default();
    let low = reading(20.0, 0);
    let high = reading(85.0, 1);
    let full = reading(100.0, 2);
    let recovered = reading(30.0, 3);
    j.record("local", None, Some(&low), low.observed_at, 80.0);
    j.record("local", Some(&low), Some(&high), high.observed_at, 80.0);
    j.record("local", Some(&high), Some(&high), high.observed_at, 80.0);
    j.record("local", Some(&high), Some(&full), full.observed_at, 80.0);
    j.record("local", Some(&full), None, full.observed_at, 80.0);
    j.record("local", Some(&full), None, full.observed_at, 80.0);
    let mut restored: Journal = serde_json::from_str(&serde_json::to_string(&j).unwrap()).unwrap();
    restored.record(
        "local",
        Some(&full),
        Some(&recovered),
        recovered.observed_at,
        80.0,
    );
    assert_eq!(
        restored
            .events
            .iter()
            .map(|e| e.kind.clone())
            .collect::<Vec<_>>(),
        vec![
            Kind::Threshold,
            Kind::Exhausted,
            Kind::CollectionFailed,
            Kind::CollectionRestored,
            Kind::Recovery
        ]
    );
    let mut other = reading(20.0, 4);
    other.source_id = "other-account".into();
    restored.record("local", Some(&full), Some(&other), other.observed_at, 80.0);
    assert_eq!(restored.events.len(), 5);
    let text = serde_json::to_string(&restored).unwrap();
    assert!(!text.contains(&high.label));
    restored.prune(Utc::now() + chrono::Duration::days(31));
    assert!(restored.events.is_empty());
}

#[test]
fn journal_retention_and_unconfirmed_resets_do_not_invent_events() {
    let mut j = Journal::default();
    let mut old: Option<Observation> = None;
    for n in 0..600 {
        let o = reading(if n % 2 == 0 { 85.0 } else { 20.0 }, n);
        j.record("local", old.as_ref(), Some(&o), o.observed_at, 80.0);
        old = Some(o);
    }
    assert_eq!(j.events.len(), 500);
    j.validate().unwrap();
    let mut j = Journal::default();
    let mut o = reading(95.0, 0);
    o.windows[0].resets_at = Some(o.observed_at - chrono::Duration::seconds(1));
    j.record("local", None, Some(&o), o.observed_at, 80.0);
    assert!(j.events.is_empty());
}

#[test]
fn local_rule_isolation_muting_exhaustion_and_legacy_defaults() {
    let mut s = Settings::default();
    s.source_rules.push(SourceRule {
        source_id: "local".into(),
        enabled: true,
        threshold: 95.0,
    });
    assert!(
        s.plan_for_source(Channel::Discord, "local", &reading(90.0, 0))
            .is_none()
    );
    assert!(
        s.plan_for_source(Channel::Discord, "local", &reading(96.0, 1))
            .is_some()
    );
    assert!(
        s.plan_for_source(Channel::Discord, "local", &reading(100.0, 2))
            .unwrap()
            .contains("épuisé")
    );
    assert!(
        s.plan_for_source(Channel::Discord, "local", &reading(100.0, 3))
            .is_none()
    );
    s.source_rules[0].enabled = false;
    assert!(
        s.plan_for_source(Channel::Telegram, "local", &reading(100.0, 4))
            .is_none()
    );
    assert!(
        s.plan_for_source(Channel::Telegram, "other", &reading(85.0, 5))
            .is_some()
    );
    let mut legacy = serde_json::to_value(&s).unwrap();
    legacy.as_object_mut().unwrap().remove("source_rules");
    let old: Settings = serde_json::from_value(legacy).unwrap();
    assert_eq!(old.rule("local"), (true, 80.0));
    s.source_rules[0].threshold = f64::NAN;
    assert!(s.validate().is_err());
}

#[tokio::test]
async fn source_rules_persist_rename_and_removal_do_not_reassign_policy() {
    let dir = tempfile::tempdir().unwrap();
    let rt = runtime(&dir);
    let src = source("missing-fixture.exe".into(), None);
    rt.save_config(Config {
        sources: vec![src.clone()],
        ..Default::default()
    })
    .await
    .unwrap();
    rt.set_source_alert_rule(
        &src.id,
        Some(SourceRule {
            source_id: src.id.clone(),
            enabled: false,
            threshold: 92.0,
        }),
    )
    .await
    .unwrap();
    rt.rename_source(&src.id, "Renamed fixture").await.unwrap();
    assert_eq!(
        runtime(&dir).snapshot().await.notifications.source_rules[0].threshold,
        92.0
    );
    let data = rt.storage.load().unwrap();
    assert_eq!(data.notifications.rule(&src.id), (false, 92.0));
    rt.save_config(Config::default()).await.unwrap();
    rt.save_config(Config {
        sources: vec![src.clone()],
        ..Default::default()
    })
    .await
    .unwrap();
    assert!(rt.snapshot().await.notifications.source_rules.is_empty());
    assert!(rt.set_source_alert_rule("missing", None).await.is_err());
    assert!(
        !serde_json::to_string(&rt.snapshot().await.config)
            .unwrap()
            .contains("source_rules")
    );
}

#[tokio::test]
async fn failed_collection_is_recorded_once_in_atomic_storage_without_notifications() {
    let dir = tempfile::tempdir().unwrap();
    let rt = runtime(&dir);
    let src = source("missing-fixture.exe".into(), None);
    rt.save_config(Config {
        sources: vec![src.clone()],
        ..Default::default()
    })
    .await
    .unwrap();
    rt.refresh(&src.id).await.unwrap();
    rt.refresh(&src.id).await.unwrap();
    let data = runtime(&dir).state.lock().await.data.clone();
    assert_eq!(data.activity.events.len(), 1);
    assert_eq!(data.activity.events[0].kind, Kind::CollectionFailed);
    assert!(!data.notifications.enabled);
}

#[tokio::test]
async fn hub_features_are_capability_gated_and_partial_patches_preserve_format() {
    let cancel = CancellationToken::new();
    let old = mock("managed").await;
    let oldhub = Hub::new(&old.config, 2).unwrap();
    let patch: hub::AlertPatch = serde_json::from_value(json!({"discord_format":"image"})).unwrap();
    assert!(oldhub.alerts(KEY_A, Some(&patch), &cancel).await.is_err());
    assert!(
        oldhub
            .source_alert_rules(KEY_A, None, &cancel)
            .await
            .is_err()
    );
    assert!(oldhub.activity(KEY_A, &cancel).await.is_err());
    assert!(
        old.state
            .lock()
            .await
            .requests
            .iter()
            .all(|r| r.0.starts_with("GET "))
    );
    let mock = mock("experience").await;
    let hub = Hub::new(&mock.config, 2).unwrap();
    assert!(matches!(
        hub.alerts(KEY_A, Some(&patch), &cancel)
            .await
            .unwrap()
            .discord_format,
        Some(hub::DiscordFormat::Image)
    ));
    let partial = serde_json::from_value(json!({"threshold":90})).unwrap();
    assert!(matches!(
        hub.alerts(KEY_A, Some(&partial), &cancel)
            .await
            .unwrap()
            .discord_format,
        Some(hub::DiscordFormat::Image)
    ));
    let rule = SourceRule {
        source_id: "fixture".into(),
        enabled: false,
        threshold: 95.0,
    };
    assert_eq!(
        hub.source_alert_rules(KEY_A, Some(("fixture", Some(&rule))), &cancel)
            .await
            .unwrap()[0],
        rule
    );
    assert!(
        hub.activity(KEY_A, &cancel)
            .await
            .unwrap()
            .events
            .is_empty()
    );
    assert!(
        mock.state
            .lock()
            .await
            .requests
            .iter()
            .all(|r| !r.0.starts_with("POST "))
    );
}
