Windows x64 beta with a native Rust/GPUI per-user installer. No administrator rights or NSIS.
Install Evergreen WebView2 Runtime separately if absent.

Run `Zanryo-Installer-<version>-windows-x64.exe`. Keep its matching ZIP attached under the
original name: the installer downloads that exact asset and verifies its embedded SHA-256.
Draft assets are not publicly downloadable.

Executables are unsigned. SHA-256 verifies integrity, not publisher identity; SmartScreen may
warn. Review checksums and corresponding source before running.

Use Windows Settings → Apps → Zanryo to uninstall. Close Zanryo from the tray first.
Reinstallation and removal preserve configuration and provider sessions.

Original code: AGPL-3.0-only. LICENSE, source reference and third-party notices are attached
and installed with the application. Other resources retain their rights.
