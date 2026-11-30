Windows x64 beta with a native Rust/GPUI per-user installer. No administrator rights or NSIS.
Install Evergreen WebView2 Runtime separately if absent.

Run `Zanryo-Installer.exe`. It reads the signed release manifest of the beta channel, verifies its
signature with its embedded public key, then downloads this version's ZIP and checks its SHA-256
before installing. The same installer also updates Zanryo later. Draft assets are not publicly
downloadable, and an unsigned manifest is never accepted.

Executables are not Authenticode-signed: SmartScreen may warn. The manifest signature
authenticates the published version; review checksums and corresponding source before running.

Use Windows Settings → Apps → Zanryo to modify (update, reset) or uninstall. Close Zanryo from the
tray first. Reinstallation, update and removal preserve configuration and provider sessions.

Original code: AGPL-3.0-only. LICENSE, source reference and third-party notices are attached
and installed with the application. Other resources retain their rights.
