mod activity;
mod antigravity;
mod claude;
mod codex;
mod collectors;
mod grok;
mod hub;
mod model;
mod notifications;
mod placement;
mod runtime;
mod storage;
mod tray;

use model::{Config, Result};
use runtime::{Runtime, Snapshot};
use std::sync::{Arc, atomic::Ordering};
use tauri::{AppHandle, Manager, State};
use tray::TrayState;

#[tauri::command]
async fn get_snapshot(runtime: State<'_, Arc<Runtime>>) -> Result<Snapshot> {
    Ok(runtime.snapshot().await)
}

#[tauri::command]
fn provider_availability(source: model::Source) -> collectors::Availability {
    collectors::availability(&source)
}

#[tauri::command]
async fn get_hub_provider_capabilities(
    runtime: State<'_, Arc<Runtime>>,
) -> Result<Vec<hub::ProviderCapability>> {
    let (hub, key, revision) = runtime.hub_context().await?;
    let result = hub.provider_capabilities(&key, &runtime.cancel).await?;
    runtime.check_hub_revision(revision).await?;
    Ok(result)
}
#[tauri::command]
async fn create_hub_provider_source(
    id: String,
    label: String,
    provider: String,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<hub::ProviderSource> {
    let (hub, key, revision) = runtime.hub_context().await?;
    let result = hub
        .create_provider_source(&key, &id, &label, &provider, &runtime.cancel)
        .await?;
    runtime.check_hub_revision(revision).await?;
    Ok(result)
}
#[tauri::command]
async fn get_hub_provider_source(
    id: String,
    test: bool,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<hub::ProviderSource> {
    let (hub, key, revision) = runtime.hub_context().await?;
    let result = hub
        .provider_source(&key, &id, test, &runtime.cancel)
        .await?;
    runtime.check_hub_revision(revision).await?;
    Ok(result)
}
#[tauri::command]
async fn save_notifications(
    enabled: bool,
    threshold: f64,
    recovery: bool,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<Snapshot> {
    runtime
        .save_notifications(enabled, threshold, recovery)
        .await?;
    Ok(runtime.snapshot().await)
}
#[tauri::command]
async fn set_source_alert_rule(
    source_id: String,
    rule: Option<notifications::SourceRule>,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<Snapshot> {
    runtime.set_source_alert_rule(&source_id, rule).await?;
    Ok(runtime.snapshot().await)
}
#[tauri::command]
async fn get_local_activity(runtime: State<'_, Arc<Runtime>>) -> Result<activity::Journal> {
    let mut journal = runtime.state.lock().await.data.activity.clone();
    journal.prune(chrono::Utc::now());
    journal.failed.clear();
    Ok(journal)
}
#[tauri::command]
async fn get_hub_activity(runtime: State<'_, Arc<Runtime>>) -> Result<activity::Journal> {
    let (hub, key, revision) = runtime.hub_context().await?;
    let result = hub.activity(&key, &runtime.cancel).await?;
    runtime.check_hub_revision(revision).await?;
    Ok(result)
}
#[tauri::command]
async fn get_hub_source_alert_rules(
    runtime: State<'_, Arc<Runtime>>,
) -> Result<Vec<notifications::SourceRule>> {
    let (hub, key, revision) = runtime.hub_context().await?;
    let result = hub.source_alert_rules(&key, None, &runtime.cancel).await?;
    runtime.check_hub_revision(revision).await?;
    Ok(result)
}
#[tauri::command]
async fn set_hub_source_alert_rule(
    source_id: String,
    rule: Option<notifications::SourceRule>,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<Vec<notifications::SourceRule>> {
    let (hub, key, revision) = runtime.hub_context().await?;
    let result = hub
        .source_alert_rules(&key, Some((&source_id, rule.as_ref())), &runtime.cancel)
        .await?;
    runtime.check_hub_revision(revision).await?;
    Ok(result)
}
#[tauri::command]
async fn set_notification_destination(
    input: notifications::DestinationInput,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<Snapshot> {
    runtime.set_notification_destination(input).await?;
    Ok(runtime.snapshot().await)
}
#[tauri::command]
async fn remove_notification_destination(
    channel: notifications::Channel,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<Snapshot> {
    runtime.remove_notification_destination(channel).await?;
    Ok(runtime.snapshot().await)
}
#[tauri::command]
async fn test_notification(
    channel: notifications::Channel,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<notifications::Delivery> {
    runtime.test_notification(channel).await
}
#[tauri::command]
async fn test_hub_alert(
    channel: notifications::Channel,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<notifications::Delivery> {
    let (hub, key, revision) = runtime.hub_context().await?;
    let result = hub.test_alert(&key, channel, &runtime.cancel).await?;
    runtime.check_hub_revision(revision).await?;
    Ok(result)
}
#[tauri::command]
async fn save_config(config: Config, runtime: State<'_, Arc<Runtime>>) -> Result<Snapshot> {
    runtime.save_config(config).await?;
    Ok(runtime.snapshot().await)
}
#[tauri::command]
async fn refresh_source(source_id: String, runtime: State<'_, Arc<Runtime>>) -> Result<Snapshot> {
    runtime.refresh(&source_id).await?;
    Ok(runtime.snapshot().await)
}
#[tauri::command]
async fn rename_source(
    source_id: String,
    label: String,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<Snapshot> {
    runtime.rename_source(&source_id, &label).await?;
    Ok(runtime.snapshot().await)
}
#[tauri::command]
async fn set_hub_alias(
    source_id: String,
    label: Option<String>,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<Snapshot> {
    runtime.set_hub_alias(&source_id, label.as_deref()).await?;
    Ok(runtime.snapshot().await)
}
#[tauri::command]
async fn set_hub_key(
    key: String,
    remember: bool,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<Snapshot> {
    runtime.set_key(key, remember).await?;
    Ok(runtime.snapshot().await)
}
#[tauri::command]
async fn test_hub(runtime: State<'_, Arc<Runtime>>) -> Result<Snapshot> {
    runtime.hub_cycle(true).await?;
    Ok(runtime.snapshot().await)
}
#[tauri::command]
async fn clear_pending(runtime: State<'_, Arc<Runtime>>) -> Result<Snapshot> {
    runtime.clear_pending().await?;
    Ok(runtime.snapshot().await)
}
#[tauri::command]
async fn export_config(runtime: State<'_, Arc<Runtime>>) -> Result<String> {
    serde_json::to_string_pretty(&runtime.state.lock().await.data.config)
        .map_err(|_| "Export impossible.".into())
}
#[tauri::command]
fn preview_import(text: String) -> Result<Config> {
    runtime::preview_import(&text)
}
#[tauri::command]
async fn import_config(
    text: String,
    confirmed: bool,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<Snapshot> {
    runtime.import(&text, confirmed).await?;
    Ok(runtime.snapshot().await)
}

/// Window and tray commands. They carry no secret and only drive the shell of the app.
#[tauri::command]
fn quit_app(app: AppHandle) {
    app.exit(0);
}
#[tauri::command]
fn show_main(app: AppHandle) {
    tray::show_main(&app);
}
#[tauri::command]
fn hide_tray(app: AppHandle) {
    tray::hide_popover(&app, false);
}
#[tauri::command]
fn tray_ready(app: AppHandle) {
    tray::ready(&app);
}
#[tauri::command]
fn tray_resize(height: f64, app: AppHandle) {
    tray::resize(&app, height);
}
#[tauri::command]
async fn set_close_to_tray(
    enabled: bool,
    runtime: State<'_, Arc<Runtime>>,
    tray: State<'_, TrayState>,
) -> Result<Snapshot> {
    runtime.set_ui(Some(enabled), None).await?;
    tray.close_to_tray.store(enabled, Ordering::SeqCst);
    Ok(runtime.snapshot().await)
}
/// After the one-time notice: remember it was shown, then hide the window.
#[tauri::command]
async fn confirm_close_to_tray(
    app: AppHandle,
    runtime: State<'_, Arc<Runtime>>,
    tray: State<'_, TrayState>,
) -> Result<Snapshot> {
    // The notice counts as seen even if the preference file cannot be written (read-only storage).
    tray.notice_seen.store(true, Ordering::SeqCst);
    let saved = runtime.set_ui(None, Some(true)).await;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    saved?;
    Ok(runtime.snapshot().await)
}

#[tauri::command]
async fn get_local_history(
    source_id: String,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<hub::History> {
    runtime.local_history(&source_id).await
}
#[tauri::command]
async fn get_hub_history(
    source_id: String,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<hub::History> {
    let (hub, key, revision) = runtime.hub_context().await?;
    let result = hub.history(&key, &source_id, &runtime.cancel).await?;
    runtime.check_hub_revision(revision).await?;
    Ok(result)
}
#[tauri::command]
async fn create_hub_codex_source(
    id: String,
    label: String,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<hub::ManagedSource> {
    let (hub, key, revision) = runtime.hub_context().await?;
    let result = hub
        .create_source(&key, &id, &label, &runtime.cancel)
        .await?;
    runtime.check_hub_revision(revision).await?;
    Ok(result)
}
#[tauri::command]
async fn get_hub_codex_source(
    id: String,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<hub::ManagedSourceDetail> {
    let (hub, key, revision) = runtime.hub_context().await?;
    let result = hub.source(&key, &id, &runtime.cancel).await?;
    runtime.check_hub_revision(revision).await?;
    Ok(result)
}
async fn hub_login(
    id: String,
    method: reqwest::Method,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<hub::LoginState> {
    let (hub, key, revision) = runtime.hub_context().await?;
    let result = hub.login(&key, &id, method, &runtime.cancel).await?;
    runtime.check_hub_revision(revision).await?;
    Ok(result)
}
#[tauri::command]
async fn start_hub_codex_login(
    id: String,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<hub::LoginState> {
    hub_login(id, reqwest::Method::POST, runtime).await
}
#[tauri::command]
async fn get_hub_codex_login(
    id: String,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<hub::LoginState> {
    hub_login(id, reqwest::Method::GET, runtime).await
}
#[tauri::command]
async fn cancel_hub_codex_login(
    id: String,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<hub::LoginState> {
    hub_login(id, reqwest::Method::DELETE, runtime).await
}
#[tauri::command]
async fn get_hub_alert_settings(runtime: State<'_, Arc<Runtime>>) -> Result<hub::AlertSettings> {
    let (hub, key, revision) = runtime.hub_context().await?;
    let result = hub.alerts(&key, None, &runtime.cancel).await?;
    runtime.check_hub_revision(revision).await?;
    Ok(result)
}
#[tauri::command]
async fn patch_hub_alert_settings(
    patch: hub::AlertPatch,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<hub::AlertSettings> {
    let (hub, key, revision) = runtime.hub_context().await?;
    let result = hub.alerts(&key, Some(&patch), &runtime.cancel).await?;
    runtime.check_hub_revision(revision).await?;
    Ok(result)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .on_window_event(tray::on_window_event)
        .setup(|app| {
            let root = app.path().app_data_dir()?;
            let runtime = Arc::new(Runtime::open(
                storage::Storage {
                    path: root.join("zanryo-v1.json"),
                },
                Some(app.handle().clone()),
            ));
            let prefs = tauri::async_runtime::block_on(runtime.ui_prefs());
            app.manage(TrayState::new(&prefs));
            app.manage(runtime.clone());
            // A tray failure must never prevent the app from starting: without the icon the window
            // simply keeps its plain close-quits behaviour.
            let tray_ok = tray::init(app.handle()).is_ok();
            tauri::async_runtime::block_on(
                runtime.set_tray_status(tray_ok, tray_ok && tray::popover_supported()),
            );
            if tray_ok {
                tray::watch_tooltip(app.handle(), runtime.clone());
            }
            tauri::async_runtime::spawn(runtime.run());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            provider_availability,
            get_hub_provider_capabilities,
            create_hub_provider_source,
            get_hub_provider_source,
            save_notifications,
            set_source_alert_rule,
            get_local_activity,
            get_hub_activity,
            get_hub_source_alert_rules,
            set_hub_source_alert_rule,
            set_notification_destination,
            remove_notification_destination,
            test_notification,
            test_hub_alert,
            save_config,
            refresh_source,
            rename_source,
            set_hub_alias,
            set_hub_key,
            test_hub,
            clear_pending,
            export_config,
            preview_import,
            import_config,
            get_local_history,
            get_hub_history,
            quit_app,
            show_main,
            hide_tray,
            tray_ready,
            tray_resize,
            set_close_to_tray,
            confirm_close_to_tray,
            create_hub_codex_source,
            get_hub_codex_source,
            start_hub_codex_login,
            get_hub_codex_login,
            cancel_hub_codex_login,
            get_hub_alert_settings,
            patch_hub_alert_settings
        ])
        .build(tauri::generate_context!())
        .expect("Unable to initialize Zanryo desktop");
    app.run(|app, event| {
        if let tauri::RunEvent::ExitRequested { api, .. } = event {
            let runtime = app.state::<Arc<Runtime>>().inner().clone();
            if !runtime.cancel.is_cancelled() {
                api.prevent_exit();
                runtime.cancel.cancel();
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    // Let cancellation reap app-server children and finish any atomic write.
                    for _ in 0..40 {
                        {
                            let state = runtime.state.lock().await;
                            if state.collecting.is_empty()
                                && !state.hub_busy
                                && !state.notification_busy
                            {
                                break;
                            }
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                    }
                    handle.exit(0);
                });
            }
        }
    });
}
