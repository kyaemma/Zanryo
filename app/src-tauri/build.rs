/// Every command the interface may invoke. Listing them turns each into an `allow-…` permission, so a
/// window only reaches the commands its capability grants (see `capabilities/`). A test keeps this
/// list identical to `generate_handler!` in `src/lib.rs`.
const COMMANDS: &[&str] = &[
    "get_hub_installations",
    "install_hub_provider",
    "hub_provider_login",
    "hub_managed_source",
    "open_provider_login",
    "get_snapshot",
    "provider_availability",
    "get_hub_provider_capabilities",
    "create_hub_provider_source",
    "get_hub_provider_source",
    "save_notifications",
    "set_source_alert_rule",
    "get_local_activity",
    "get_hub_activity",
    "get_hub_source_alert_rules",
    "set_hub_source_alert_rule",
    "set_notification_destination",
    "remove_notification_destination",
    "test_notification",
    "test_hub_alert",
    "save_config",
    "refresh_source",
    "rename_source",
    "set_hub_alias",
    "set_hub_key",
    "test_hub",
    "clear_pending",
    "export_config",
    "export_config_file",
    "reveal_export",
    "preview_import",
    "import_config",
    "get_local_history",
    "get_hub_history",
    "quit_app",
    "show_main",
    "hide_tray",
    "tray_ready",
    "tray_resize",
    "set_close_to_tray",
    "confirm_close_to_tray",
    "create_hub_codex_source",
    "get_hub_codex_source",
    "start_hub_codex_login",
    "delete_hub_source",
    "get_hub_codex_login",
    "cancel_hub_codex_login",
    "get_hub_alert_settings",
    "patch_hub_alert_settings",
];

fn main() {
    let app = tauri_build::AppManifest::new().commands(COMMANDS);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(app))
        .expect("Unable to configure the Tauri build");
    // Unit-test executables also link Tauri/Wry. Without this activation context,
    // Windows loads comctl32 v5 and fails before the test harness starts because
    // TaskDialogIndirect requires v6. Tauri's normal binary manifest is insufficient.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rustc-link-arg-tests=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-tests=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'"
        );
    }
}
