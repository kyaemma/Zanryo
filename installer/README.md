# Zanryo Windows installer (GPUI)

Real per-user installer retaining the GPUI “Carte” interface. No NSIS or simulation mode.
A development build without an embedded package manifest refuses installation.

## Build

From the repository root on Windows x64 (PowerShell 7, Bun, Rust/MSVC and Tauri prerequisites):

```powershell
./installer/scripts/build-distribution.ps1 -Version 0.1.0-beta.1
```

Choose a fresh output directory (`-Output ...`). The script checks the four Desktop/installer
version manifests, builds Tauri with `--no-bundle` and locked inputs, packages the actual
`app.exe`, then builds GPUI with the exact version, HTTPS URL, size and SHA-256 embedded.
`package.json` is informational: an adjacent manifest or remote checksum is never trusted.
Keep installer and ZIP from the same build.

The GPUI distribution uses the static MSVC CRT. The build also runs the bound executable's
`--verify-package <zip>` mode: offline verification/extraction only, without installation.

The ZIP contains `app.exe`, `icon.ico`, `LICENSE`, `THIRD_PARTY_NOTICES.md`,
`DEPENDENCY_LICENSES.txt` and `SOURCE.txt` (source commit). Other entries, directories,
duplicates and symlinks are refused. Archive sizes are bounded. Upstream notices come from
locked Cargo/frontend inputs and pinned upstream copies in `notices/upstream.json`.

The manual **Release Desktop** workflow creates a **draft + prerelease**, without NSIS.
CI tests do not create releases. **Draft assets are not publicly downloadable.** The installer
can download its exact ZIP only after human publication. No `latest` fallback, token or local
payload override is used. The workflow refuses to overwrite an existing release.

## Installation and removal

- Windows x64, no elevation, in `%LOCALAPPDATA%\Programs\Zanryo`.
- Requires installed **Evergreen WebView2 Runtime**. User/machine registry views are checked;
  if missing, installation stops and displays Microsoft's download URL. Install it separately,
  then retry. Edge alone is insufficient. See [Microsoft's guidance](https://learn.microsoft.com/microsoft-edge/webview2/concepts/distribution).
- HTTPS download with real byte progress and cancellation during stalled requests. SHA-256
  checks integrity against the embedded digest. **Executables are unsigned**; this does not
  authenticate the publisher and SmartScreen may warn.
- Temporary staging under the user's Programs directory, then replacement of the managed
  application directory. Unknown files and junctions are refused. Close Zanryo from the tray
  before replacement/removal. Processes are never forcibly stopped.
- Start Menu shortcut and per-user uninstall registration; startup is opt-in (off by default).
  Launch after installation is optional.
- Ordinary replacement errors/cancellation restore the previous tree and shortcuts/registry.
  Closing while busy requests cancellation and waits. Forced termination/power loss is not a
  crash-proof transaction: staging/previous files may remain; retain them for recovery.
- Windows Settings → Apps → Zanryo invokes a temporary uninstaller copy, with confirmation.
  Only known application files are removed. The worker schedules its cleanup after exit.
  Blocked PowerShell makes integration fail explicitly; a temporary worker can remain.
- Tauri data (`fr.kyaemma.zanryo`), sessions, credentials and Hub data are never removal targets.
  Unknown files inside the install directory prevent removal rather than being erased.

## Qualification before publication

```powershell
cargo test --manifest-path installer/Cargo.toml --locked
cd app
bun run check
bun test tests/
```

Tests use synthetic ZIPs, temporary directories/shortcuts and a unique
`HKCU\Software\ZanryoInstallerTests\...` key, never a personal installation. They cover
integrity, unsafe/unexpected entries, incomplete/oversized downloads, cancellation, rollback,
reinstall/data preservation, limited removal and startup/registration restoration.

Before publishing:

1. Review/merge the PR; build the intended commit via the manual workflow. Review the draft's
   version, prerelease flag, source reference, notices, checksums and asset names. Preserve
   artifacts together: rebuilding only one breaks the embedded digest binding.
2. In a disposable Windows VM/account, test missing WebView2, installation, launch/tray,
   shortcuts, startup unchecked/checked, cancel/retry, reinstall while closed, refusal while
   running, uninstall and preservation of synthetic configuration. Include spaces/non-ASCII
   paths. No personal provider accounts are needed.
3. Public download cannot succeed while the release is a draft. After human publication,
   repeat installation from public assets in that environment, including offline/retry.
   Draft-only validation is not a successful public download.

No automatic updates, downgrade policy, publisher signing or WebView2 bootstrapper is included.
Do not call the beta qualified until the disposable-machine lifecycle test is completed.

## License

Original code: **AGPL-3.0-only**, per [LICENSE](../LICENSE). Third-party code/resources retain
their rights; see [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md). Source links and notices
accompany the binaries. No proprietary provider CLI is bundled.
