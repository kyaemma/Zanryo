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

use model::{Config, ConfigChange, Result};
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
async fn get_hub_installations(
    context_revision: Option<u64>,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<Vec<hub::ProviderInstallation>> {
    let (hub, key, revision) = runtime.hub_flow_context(context_revision).await?;
    let result = hub.installations(&key, &runtime.cancel).await?;
    runtime.check_hub_context_revision(revision).await?;
    Ok(result)
}
#[tauri::command]
async fn install_hub_provider(
    provider: String,
    context_revision: Option<u64>,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<hub::ProviderInstallation> {
    let (hub, key, revision) = runtime.hub_flow_context(context_revision).await?;
    let result = hub
        .install_provider(&key, &provider, &runtime.cancel)
        .await?;
    runtime.check_hub_context_revision(revision).await?;
    Ok(result)
}
#[tauri::command]
async fn hub_provider_login(
    id: String,
    provider: String,
    action: String,
    code: Option<String>,
    context_revision: Option<u64>,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<hub::ProviderLogin> {
    let code = code.map(zeroize::Zeroizing::new);
    let (hub, key, revision) = runtime.hub_flow_context(context_revision).await?;
    let result = hub
        .provider_login(
            &key,
            &id,
            &provider,
            &action,
            code.as_ref().map(|c| c.as_str()),
            &runtime.cancel,
        )
        .await?;
    runtime.check_hub_context_revision(revision).await?;
    Ok(result)
}
#[tauri::command]
async fn hub_managed_source(
    id: String,
    action: String,
    enabled: Option<bool>,
    interval: Option<u32>,
    context_revision: Option<u64>,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<hub::ManagedDetail> {
    let (hub, key, revision) = runtime.hub_flow_context(context_revision).await?;
    let result = hub
        .managed_detail(&key, &id, &action, enabled, interval, &runtime.cancel)
        .await?;
    runtime.check_hub_context_revision(revision).await?;
    Ok(result)
}
#[tauri::command]
async fn delete_hub_source(
    id: String,
    context_revision: u64,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<Snapshot> {
    runtime.delete_hub_source(&id, context_revision).await?;
    Ok(runtime.snapshot().await)
}
#[tauri::command]
async fn open_provider_login(
    id: String,
    provider: String,
    context_revision: Option<u64>,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<()> {
    let (hub, key, revision) = runtime.hub_flow_context(context_revision).await?;
    let url = if provider == "codex" {
        hub.login(&key, &id, reqwest::Method::GET, &runtime.cancel)
            .await?
            .verification_url
    } else {
        hub.provider_login(&key, &id, &provider, "get", None, &runtime.cancel)
            .await?
            .verification_url
    };
    runtime.check_hub_context_revision(revision).await?;
    let url = url
        .filter(|u| hub::provider_login_url(&provider, u))
        .ok_or("Aucune connexion navigateur en attente.")?;
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        let operation: Vec<u16> = "open\0".encode_utf16().collect();
        let target: Vec<u16> = url.encode_utf16().chain(Some(0)).collect();
        // SAFETY: NUL-terminated strings are alive for the synchronous OS call.
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                operation.as_ptr(),
                target.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
            )
        };
        if (result as isize) <= 32 {
            return Err("Impossible d’ouvrir le navigateur système.".into());
        }
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open")
            .arg(url)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|_| "Impossible d’ouvrir le navigateur système.")?;
    }
    Ok(())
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
    context_revision: Option<u64>,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<hub::ProviderSource> {
    let (hub, key, revision) = runtime.hub_flow_context(context_revision).await?;
    let result = hub
        .create_provider_source(&key, &id, &label, &provider, &runtime.cancel)
        .await?;
    runtime.check_hub_context_revision(revision).await?;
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
    enabled: Option<bool>,
    threshold: Option<f64>,
    recovery: Option<bool>,
    snapshot_revision: u64,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<Snapshot> {
    runtime
        .patch_notifications(enabled, threshold, recovery, snapshot_revision)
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
async fn save_config(
    change: ConfigChange,
    snapshot_revision: u64,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<Snapshot> {
    runtime.change_config(change, snapshot_revision).await?;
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
async fn test_hub(
    context_revision: Option<u64>,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<Snapshot> {
    runtime
        .hub_cycle_for_context(true, context_revision)
        .await?;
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
/// Fichier d’export écrit dans le dossier Téléchargements : l’interface sait où il est parti.
#[derive(serde::Serialize)]
struct ExportedFile {
    name: String,
    path: String,
    folder: String,
}

fn export_folder(app: &AppHandle) -> Result<std::path::PathBuf> {
    app.path()
        .download_dir()
        .or_else(|_| app.path().document_dir())
        .map_err(|_| "Dossier Téléchargements introuvable.".into())
}

#[tauri::command]
async fn export_config_file(app: AppHandle, runtime: State<'_, Arc<Runtime>>) -> Result<ExportedFile> {
    let text = serde_json::to_string_pretty(&runtime.state.lock().await.data.config)
        .map_err(|_| "Export impossible.")?;
    let folder = export_folder(&app)?;
    let stem = format!("zanryo-config-{}", chrono::Local::now().format("%Y-%m-%d-%H%M%S"));
    let mut name = format!("{stem}.json");
    let mut n = 2;
    while folder.join(&name).exists() {
        name = format!("{stem}-{n}.json");
        n += 1;
    }
    let path = folder.join(&name);
    std::fs::write(&path, text).map_err(|_| "Écriture de l’export impossible dans Téléchargements.")?;
    Ok(ExportedFile {
        name,
        path: path.to_string_lossy().into_owned(),
        folder: folder.to_string_lossy().into_owned(),
    })
}

/// Montre un export de Zanryo dans l’explorateur. Seuls les fichiers `zanryo-config-*.json` du dossier
/// d’export sont acceptés : la commande ne sert pas à ouvrir n’importe quel chemin.
#[tauri::command]
fn reveal_export(app: AppHandle, path: String) -> Result<()> {
    let folder = export_folder(&app)?
        .canonicalize()
        .map_err(|_| "Dossier Téléchargements introuvable.")?;
    let file = std::path::Path::new(&path)
        .canonicalize()
        .map_err(|_| "Cet export n’existe plus : il a été déplacé ou supprimé.")?;
    let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if file.parent() != Some(folder.as_path()) || !name.starts_with("zanryo-config-") || !name.ends_with(".json") {
        return Err("Fichier d’export inconnu.".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // canonicalize renvoie un chemin `\\?\` que l’explorateur ne sait pas sélectionner.
        let shown = file.to_string_lossy().trim_start_matches(r"\\?\").to_string();
        std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{shown}\""))
            .spawn()
            .map_err(|_| "Impossible d’ouvrir l’explorateur.")?;
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open")
            .arg(&folder)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|_| "Impossible d’ouvrir le dossier.")?;
    }
    Ok(())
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
fn show_main(app: AppHandle, view: Option<String>) {
    tray::show_main(&app);
    // Only known pages: the popover cannot steer the main window anywhere else.
    if let Some(view) = view.filter(|v| matches!(v.as_str(), "settings" | "notifications")) {
        let _ = tauri::Emitter::emit_to(&app, "main", "zanryo:navigate", view);
    }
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
    context_revision: Option<u64>,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<hub::ManagedSource> {
    let (hub, key, revision) = runtime.hub_flow_context(context_revision).await?;
    let result = hub
        .create_source(&key, &id, &label, &runtime.cancel)
        .await?;
    runtime.check_hub_context_revision(revision).await?;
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
    context_revision: Option<u64>,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<hub::LoginState> {
    let (hub, key, revision) = runtime.hub_flow_context(context_revision).await?;
    let result = hub.login(&key, &id, method, &runtime.cancel).await?;
    runtime.check_hub_context_revision(revision).await?;
    Ok(result)
}
#[tauri::command]
async fn start_hub_codex_login(
    id: String,
    context_revision: Option<u64>,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<hub::LoginState> {
    hub_login(id, reqwest::Method::POST, context_revision, runtime).await
}
#[tauri::command]
async fn get_hub_codex_login(
    id: String,
    context_revision: Option<u64>,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<hub::LoginState> {
    hub_login(id, reqwest::Method::GET, context_revision, runtime).await
}
#[tauri::command]
async fn cancel_hub_codex_login(
    id: String,
    context_revision: Option<u64>,
    runtime: State<'_, Arc<Runtime>>,
) -> Result<hub::LoginState> {
    hub_login(id, reqwest::Method::DELETE, context_revision, runtime).await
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
    #[cfg(target_os = "linux")]
    if let Some(success) = hub::run_vault_worker() {
        std::process::exit(i32::from(!success));
    }
    #[cfg(target_os = "linux")]
    tray::prefer_x11();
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
            // Same frame as the popover: no grey 1 px border around the undecorated main window.
            if let Some(window) = app.get_webview_window("main") {
                tray::round_corners(&window);
            }
            let tray = tray::init(app.handle());
            let tray_ok = tray.is_ok();
            tauri::async_runtime::block_on(
                runtime.set_tray_status(tray_ok, tray.unwrap_or(false)),
            );
            if tray_ok {
                tray::watch_tooltip(app.handle(), runtime.clone());
            }
            tauri::async_runtime::spawn(runtime.run());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_hub_installations,
            install_hub_provider,
            hub_provider_login,
            hub_managed_source,
            open_provider_login,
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
            export_config_file,
            reveal_export,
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
            delete_hub_source,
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
