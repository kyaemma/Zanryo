fn main() {
    tauri_build::build();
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
