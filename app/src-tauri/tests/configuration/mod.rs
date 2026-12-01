use super::{Config, ConfigChange, runtime, source};

#[tokio::test]
async fn desktop_source_changes_apply_to_current_config_in_both_lock_orders() {
    for reverse in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let rt = runtime(&dir);
        let sources = vec![source(String::new(), None), source(String::new(), None)];
        rt.save_config(Config {
            sources: sources.clone(),
            ..Default::default()
        })
        .await
        .unwrap();
        let start = rt.snapshot().await;
        let change = |index: usize| {
            rt.change_config(
                ConfigChange::SourceEnabled {
                    id: sources[index].id.clone(),
                    enabled: false,
                },
                start.snapshot_revision,
            )
        };
        // Both views submit from the same capture. Tokio polls these futures in the listed order.
        let (first, second) =
            tokio::join!(biased; change(usize::from(reverse)), change(usize::from(!reverse)));
        first.unwrap();
        second.unwrap();
        let after = rt.snapshot().await;
        assert!(after.snapshot_revision > start.snapshot_revision);
        assert!(after.config.sources.iter().all(|source| !source.enabled));
        assert_eq!(rt.storage.load().unwrap().config, after.config);
    }
}

#[tokio::test]
async fn a_capture_from_before_import_cannot_enable_an_imported_source() {
    let dir = tempfile::tempdir().unwrap();
    let rt = runtime(&dir);
    let item = source(String::new(), None);
    let config = Config {
        sources: vec![item.clone()],
        ..Default::default()
    };
    rt.save_config(config.clone()).await.unwrap();
    let before = rt.snapshot().await.snapshot_revision;
    rt.import(&serde_json::to_string(&config).unwrap(), true)
        .await
        .unwrap();
    let enable = || ConfigChange::SourceEnabled {
        id: item.id.clone(),
        enabled: true,
    };
    assert!(rt.change_config(enable(), before).await.is_err());
    let imported = rt.snapshot().await;
    assert!(!imported.config.sources[0].enabled);
    rt.change_config(enable(), imported.snapshot_revision)
        .await
        .unwrap();
    assert!(rt.snapshot().await.config.sources[0].enabled);
}

#[tokio::test]
async fn a_link_captured_for_one_hub_cannot_be_applied_to_another() {
    let dir = tempfile::tempdir().unwrap();
    let rt = runtime(&dir);
    let item = source(String::new(), None);
    rt.save_config(Config {
        sources: vec![item.clone()],
        ..Default::default()
    })
    .await
    .unwrap();
    let before = rt.snapshot().await;
    rt.change_config(
        ConfigChange::Hub {
            url: Some("https://hub.example.invalid".into()),
            enabled: Some(true),
            sync_enabled: None,
            allow_insecure_local: None,
        },
        before.snapshot_revision,
    )
    .await
    .unwrap();
    let failed = rt
        .change_config(
            ConfigChange::SourceLink {
                id: item.id,
                hub_source_id: Some("studio".into()),
                hub_context_revision: before.hub_context_revision,
            },
            before.snapshot_revision,
        )
        .await;
    assert!(failed.is_err());
    assert!(
        rt.snapshot().await.config.sources[0]
            .hub_source_id
            .is_none()
    );
}

#[tokio::test]
async fn tray_activation_and_main_threshold_can_change_in_both_orders() {
    for reverse in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let rt = runtime(&dir);
        let revision = rt.snapshot().await.snapshot_revision;
        let enabled = || rt.patch_notifications(Some(true), None, None, revision);
        let threshold = || rt.patch_notifications(None, Some(93.0), None, revision);
        let (first, second) = if reverse {
            tokio::join!(biased; threshold(), enabled())
        } else {
            tokio::join!(biased; enabled(), threshold())
        };
        first.unwrap();
        second.unwrap();
        let stored = rt.storage.load().unwrap().notifications;
        assert!(stored.enabled);
        assert_eq!(stored.threshold, 93.0);
    }
}

#[tokio::test]
async fn a_tray_notification_change_captured_before_import_cannot_override_it() {
    for import_first in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let rt = runtime(&dir);
        let payload = serde_json::to_string(&Config::default()).unwrap();
        let revision = rt.snapshot().await.snapshot_revision;
        let change = || rt.patch_notifications(Some(true), None, None, revision);
        if import_first {
            rt.import(&payload, true).await.unwrap();
            assert!(
                change().await.is_err(),
                "pre-import action must be rejected"
            );
        } else {
            change().await.unwrap();
            rt.import(&payload, true).await.unwrap();
        }
        assert!(!rt.storage.load().unwrap().notifications.enabled);
        let current = rt.snapshot().await.snapshot_revision;
        rt.patch_notifications(Some(true), None, None, current)
            .await
            .unwrap();
        assert!(rt.storage.load().unwrap().notifications.enabled);
    }
}
