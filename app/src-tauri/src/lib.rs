mod codex;
mod hub;
mod model;
mod runtime;
mod storage;

use model::{Config, Result};
use runtime::{Runtime, Snapshot};
use std::sync::Arc;
use tauri::{Manager, State};

#[tauri::command]
async fn get_snapshot(runtime: State<'_, Arc<Runtime>>) -> Result<Snapshot> {
    Ok(runtime.snapshot().await)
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
        .setup(|app| {
            let root = app.path().app_data_dir()?;
            let runtime = Arc::new(Runtime::open(
                storage::Storage {
                    path: root.join("zanryo-v1.json"),
                },
                Some(app.handle().clone()),
            ));
            app.manage(runtime.clone());
            tauri::async_runtime::spawn(runtime.run());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            save_config,
            refresh_source,
            set_hub_key,
            test_hub,
            clear_pending,
            export_config,
            preview_import,
            import_config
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
                            if state.collecting.is_empty() && !state.hub_busy {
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
