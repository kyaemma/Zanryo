use super::*;

#[tokio::test]
async fn complete_context_survives_local_edits_but_keeps_sync_revision_guards() {
    let dir = tempfile::tempdir().unwrap();
    let rt = runtime(&dir);
    let mut config = Config {
        hub: HubConfig {
            url: "https://old-hub.invalid".into(),
            enabled: true,
            ..Default::default()
        },
        ..Default::default()
    };
    rt.save_config(config.clone()).await.unwrap();
    rt.set_key(KEY_A.into(), false).await.unwrap();
    let initial = rt.snapshot().await;
    let context = initial.hub_context_revision;
    config.interval_minutes = 30;
    config.timeout_seconds = 40;
    config.hub.sync_enabled = true;
    rt.save_config(config).await.unwrap();
    rt.clear_pending().await.unwrap();
    rt.set_key(KEY_A.into(), false).await.unwrap();
    let snapshot = rt.snapshot().await;
    assert_eq!(snapshot.hub_context_revision, context);
    assert!(snapshot.hub_revision > initial.hub_revision);
    assert!(rt.check_hub_revision(initial.hub_revision).await.is_err());
    assert!(rt.check_hub_context_revision(context).await.is_ok());
    assert!(rt.hub_flow_context(Some(context)).await.is_ok());
    assert_eq!(
        serde_json::to_value(snapshot).unwrap()["hub_context_revision"],
        context
    );
}

#[tokio::test]
async fn complete_context_changes_only_with_connection_identity_or_security() {
    for change in ["url", "key", "enabled", "transport", "import", "cancel"] {
        let dir = tempfile::tempdir().unwrap();
        let rt = runtime(&dir);
        let mut config = Config {
            hub: HubConfig {
                url: "https://old-hub.invalid".into(),
                enabled: true,
                ..Default::default()
            },
            ..Default::default()
        };
        rt.save_config(config.clone()).await.unwrap();
        rt.set_key(KEY_A.into(), false).await.unwrap();
        let context = rt.snapshot().await.hub_context_revision;
        match change {
            "key" => rt.set_key(KEY_B.into(), false).await.unwrap(),
            "import" => rt
                .import(&serde_json::to_string(&config).unwrap(), true)
                .await
                .unwrap(),
            "cancel" => rt.cancel.cancel(),
            _ => {
                match change {
                    "url" => config.hub.url = "https://new-hub.invalid".into(),
                    "enabled" => config.hub.enabled = false,
                    "transport" => config.hub.allow_insecure_local = true,
                    _ => unreachable!(),
                }
                rt.save_config(config).await.unwrap();
            }
        }
        if change != "cancel" {
            assert!(
                rt.snapshot().await.hub_context_revision > context,
                "{change}"
            );
        }
        assert!(
            rt.check_hub_context_revision(context).await.is_err(),
            "{change}"
        );
        // Even a frontend that has not received the new snapshot cannot capture the new Hub.
        assert!(
            rt.hub_flow_context(Some(context)).await.is_err(),
            "{change}"
        );
        assert!(
            rt.hub_cycle_for_context(true, Some(context)).await.is_err(),
            "{change}"
        );
    }
}

#[tokio::test]
async fn complete_inflight_reply_survives_local_edit_and_rejects_old_hub() {
    for change in ["local", "queue", "url"] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (started_tx, started_rx) = tokio::sync::oneshot::channel();
        let (release_tx, release_rx) = tokio::sync::oneshot::channel();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut bytes = Vec::new();
            let mut chunk = [0; 1024];
            while !bytes.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = stream.read(&mut chunk).await.unwrap();
                assert_ne!(n, 0);
                bytes.extend_from_slice(&chunk[..n]);
            }
            started_tx.send(()).unwrap();
            release_rx.await.unwrap();
            let body = r#"[{"provider":"grok","status":"ready","installable":true}]"#;
            stream
                .write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .as_bytes(),
                )
                .await
                .unwrap();
        });
        let dir = tempfile::tempdir().unwrap();
        let rt = Arc::new(runtime(&dir));
        let mut config = Config {
            hub: HubConfig {
                url,
                enabled: true,
                allow_insecure_local: true,
                ..Default::default()
            },
            ..Default::default()
        };
        rt.save_config(config.clone()).await.unwrap();
        rt.set_key(KEY_A.into(), false).await.unwrap();
        let context = rt.snapshot().await.hub_context_revision;
        let (client, key, revision) = rt.hub_flow_context(Some(context)).await.unwrap();
        let worker = rt.clone();
        let request = tokio::spawn(async move {
            let rows = client.installations(&key, &worker.cancel).await?;
            worker.check_hub_context_revision(revision).await?;
            Ok::<_, String>(rows)
        });
        started_rx.await.unwrap();
        if change == "queue" {
            rt.clear_pending().await.unwrap();
        } else {
            if change == "local" {
                config.interval_minutes = 30;
            } else {
                config.hub.url = "https://new-hub.invalid".into();
            }
            rt.save_config(config).await.unwrap();
        }
        release_tx.send(()).unwrap();
        let result = request.await.unwrap();
        assert_eq!(result.is_ok(), change != "url", "{change}");
        if change == "url" {
            assert!(rt.hub_flow_context(Some(context)).await.is_err());
        }
        server.await.unwrap();
    }
}

struct CompleteMock {
    config: HubConfig,
    calls: Arc<Mutex<Vec<(String, String, Value)>>>,
    task: tokio::task::JoinHandle<()>,
}
impl Drop for CompleteMock {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn complete_mock(mode: &'static str) -> CompleteMock {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let config = HubConfig {
        url: format!("http://{}", listener.local_addr().unwrap()),
        enabled: true,
        sync_enabled: false,
        allow_insecure_local: true,
    };
    let calls = Arc::new(Mutex::new(Vec::new()));
    let target = calls.clone();
    let task = tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let calls = target.clone();
            tokio::spawn(async move {
                let mut bytes = Vec::new();
                let mut chunk = [0u8; 4096];
                let (header_end, len) = loop {
                    let n = stream.read(&mut chunk).await.unwrap();
                    if n == 0 {
                        return;
                    }
                    bytes.extend_from_slice(&chunk[..n]);
                    if bytes.len() > 32_768 {
                        return;
                    }
                    if let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&bytes[..end]).to_lowercase();
                        let len = headers
                            .lines()
                            .find_map(|l| {
                                l.strip_prefix("content-length: ")
                                    .and_then(|s| s.parse::<usize>().ok())
                            })
                            .unwrap_or(0);
                        break (end + 4, len);
                    }
                };
                while bytes.len() < header_end + len {
                    let n = stream.read(&mut chunk).await.unwrap();
                    if n == 0 {
                        return;
                    }
                    bytes.extend_from_slice(&chunk[..n]);
                }
                let headers = String::from_utf8_lossy(&bytes[..header_end]);
                let route = headers.lines().next().unwrap().to_owned();
                let key = headers
                    .lines()
                    .find_map(|line| {
                        line.strip_prefix("authorization: ")
                            .or_else(|| line.strip_prefix("Authorization: "))
                    })
                    .unwrap_or("")
                    .to_string();
                let body: Value = if len == 0 {
                    Value::Null
                } else {
                    serde_json::from_slice(&bytes[header_end..header_end + len]).unwrap()
                };
                calls.lock().await.push((route.clone(), key, body));
                let (status, reply) = if mode == "reauth" {
                    (
                        409,
                        json!({"state":"failed","error_code":"reauth_requires_new_source","message":"PRIVATE_REMOTE_DIAGNOSTIC"}),
                    )
                } else if mode == "malicious" {
                    (
                        200,
                        json!({"state":"awaiting_code","flow":"code","verification_url":"https://accounts.google.com.evil.invalid/o/oauth2/auth?redirect_uri=https%3A%2F%2Fantigravity.google%2Foauth-callback"}),
                    )
                } else if route.starts_with("GET /v1/provider-installations ") {
                    (
                        200,
                        json!([{"provider":"grok","status":"ready","version":"1.0.41","installable":true}]),
                    )
                } else if route.starts_with("POST /v1/provider-installations/grok ") {
                    (
                        202,
                        json!({"provider":"grok","status":"installing","version":"1.0.41","installable":true}),
                    )
                } else if route.starts_with("POST /v1/provider-sources/source/login/complete ") {
                    (
                        200,
                        json!({"state":"finalizing","flow":"code","user_code":"PRIVATE_IGNORED"}),
                    )
                } else if route.starts_with("POST /v1/provider-sources/source/login ") {
                    (
                        202,
                        json!({"state":"starting","flow":"code","verification_url":"https://evil.invalid/PRIVATE"}),
                    )
                } else if route.starts_with("GET /v1/provider-sources/source/login ") {
                    (
                        200,
                        json!({"state":"awaiting_code","flow":"code","verification_url":"https://accounts.google.com/o/oauth2/auth?redirect_uri=https%3A%2F%2Fantigravity.google%2Foauth-callback&state=fixture"}),
                    )
                } else if route.starts_with("GET /v1/managed-sources/source ")
                    || route.starts_with("PATCH /v1/managed-sources/source ")
                    || route.starts_with("POST /v1/managed-sources/source/test ")
                {
                    (
                        200,
                        json!({"id":"source","label":"Example","provider":"grok","enabled":false,"ready":true,"paused":true,"interval_minutes":60,"error":"PRIVATE_REMOTE_ERROR"}),
                    )
                } else {
                    (404, json!({}))
                };
                let body = reply.to_string();
                let phrase = match status {
                    200 => "OK",
                    202 => "Accepted",
                    409 => "Conflict",
                    _ => "Not Found",
                };
                let response = format!(
                    "HTTP/1.1 {status} {phrase}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes()).await;
            });
        }
    });
    CompleteMock {
        config,
        calls,
        task,
    }
}

#[tokio::test]
async fn complete_hub_contract_and_transient_auth() {
    let server = complete_mock("normal").await;
    let hub = Hub::new(&server.config, 5).unwrap();
    let cancel = CancellationToken::new();
    let rows = hub.installations(KEY_A, &cancel).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].status, "ready");
    assert_eq!(
        hub.install_provider(KEY_A, "grok", &cancel)
            .await
            .unwrap()
            .status,
        "installing"
    );
    let started = hub
        .provider_login(KEY_A, "source", "antigravity", "start", None, &cancel)
        .await
        .unwrap();
    assert_eq!(started.state, "starting");
    assert!(started.verification_url.is_none());
    let pending = hub
        .provider_login(KEY_A, "source", "antigravity", "get", None, &cancel)
        .await
        .unwrap();
    assert_eq!(pending.state, "awaiting_code");
    assert!(
        pending
            .verification_url
            .unwrap()
            .starts_with("https://accounts.google.com/")
    );
    let finished = hub
        .provider_login(
            KEY_A,
            "source",
            "antigravity",
            "complete",
            Some("SYNTHETIC_CODE"),
            &cancel,
        )
        .await
        .unwrap();
    assert_eq!(finished.state, "finalizing");
    assert!(finished.user_code.is_none());
    for action in ["get", "test"] {
        let detail = hub
            .managed_detail(KEY_A, "source", action, None, None, &cancel)
            .await
            .unwrap();
        assert!(!detail.enabled);
        assert!(detail.paused);
        assert_eq!(detail.interval_minutes, 60);
        assert!(!detail.error.unwrap().contains("PRIVATE"));
    }
    let saved = hub
        .managed_detail(KEY_A, "source", "save", Some(false), Some(60), &cancel)
        .await
        .unwrap();
    assert!(!saved.enabled);
    assert!(saved.paused);
    let calls = server.calls.lock().await;
    assert!(
        calls
            .iter()
            .all(|(_, key, _)| key == &format!("Bearer {KEY_A}"))
    );
    let complete = calls
        .iter()
        .find(|(route, _, _)| route.starts_with("POST /v1/provider-sources/source/login/complete "))
        .unwrap();
    assert_eq!(complete.2, json!({"code":"SYNTHETIC_CODE"}));
    let patch = calls
        .iter()
        .find(|(route, _, _)| route.starts_with("PATCH /v1/managed-sources/source "))
        .unwrap();
    assert_eq!(patch.2, json!({"enabled":false,"interval_minutes":60}));
}

#[tokio::test]
async fn complete_rejects_untrusted_url_and_sanitizes_conflict() {
    let older: hub::ManagedDetail = serde_json::from_value(json!({"id":"source","label":"Example","provider":"grok","enabled":false,"ready":false,"interval_minutes":15})).unwrap();
    assert!(!older.paused);
    let server = complete_mock("malicious").await;
    let hub = Hub::new(&server.config, 5).unwrap();
    let cancel = CancellationToken::new();
    assert!(
        hub.provider_login(KEY_A, "source", "antigravity", "get", None, &cancel)
            .await
            .is_err()
    );
    assert!(!hub::provider_login_url(
        "antigravity",
        &format!(
            "https://accounts.google.com/o/oauth2/auth?state={}",
            "x".repeat(8193)
        )
    ));
    let before = server.calls.lock().await.len();
    assert!(
        hub.provider_login(
            KEY_A,
            "source",
            "antigravity",
            "complete",
            Some(&"x".repeat(1025)),
            &cancel
        )
        .await
        .is_err()
    );
    assert_eq!(server.calls.lock().await.len(), before);
    let server = complete_mock("reauth").await;
    let hub = Hub::new(&server.config, 5).unwrap();
    let err = match hub
        .provider_login(KEY_A, "source", "antigravity", "start", None, &cancel)
        .await
    {
        Ok(_) => panic!("conflict accepted"),
        Err(e) => e,
    };
    assert!(err.contains("nouveau profil"));
    assert!(!err.contains("PRIVATE_REMOTE_DIAGNOSTIC"));
}
