# Zanryo Windows installer (GPUI)

Real per-user installer retaining the GPUI “Carte” interface. No NSIS or simulation mode.

One `Zanryo-Installer.exe` serves several Zanryo Desktop versions without being rebuilt: it embeds
only the **release public key** and reads a **signed release manifest** from its channel. The
installer has its own version (`installer/Cargo.toml`), separate from the Desktop version.

## Signed release manifest

The channel is a fixed GitHub release, `channel-beta`, holding two files that change with each
publication:

- `zanryo-release.json`, the manifest;
- `zanryo-release.json.sig`, its signature (minisign Ed25519, as produced by `tauri signer`).

```json
{
  "schema": 1,
  "channel": "beta",
  "serial": 202612011030,
  "expires": "2027-05-30",
  "minimum_installer": "0.1.0-beta.2",
  "desktop": {
    "version": "0.1.0-beta.2",
    "url": "https://github.com/kyaemma/Zanryo/releases/download/v0.1.0-beta.2/Zanryo-0.1.0-beta.2-windows-x64.zip",
    "sha256": "<64 hex>",
    "size": 19293184
  }
}
```

Before downloading anything, the installer checks, in this order:

1. the **signature**, with the embedded public key only (legacy unhashed minisign signatures are
   refused); a failed signature is fetched again once, since the two files are replaced one after
   the other during a publication;
2. `minimum_installer`: an older installer says so and points to the latest `Zanryo-Installer.exe`,
   even for a manifest format it cannot read;
3. the format: `schema` 1, channel `beta`, no unknown field;
4. the package: strict semver Desktop version, official URL derived from it, SHA-256, size;
5. `expires` (UTC date, inclusive): an expired manifest is refused, so an old signed manifest cannot
   be served forever; renew publications before they expire;
6. anti-downgrade: `serial` at least the build's minimum (`ZANRYO_MINIMUM_SERIAL`, 0 by default),
   and, when Zanryo is installed, a Desktop version **not older** and a `serial` **not lower** than
   those recorded in `install.json`. Reinstalling the same publication is allowed.

The ZIP is then downloaded over HTTPS and checked against the signed size and SHA-256 before any
extraction. The ZIP contains `app.exe`, `icon.ico`, `LICENSE`, `THIRD_PARTY_NOTICES.md`,
`DEPENDENCY_LICENSES.txt` and `SOURCE.txt` (source commit). Other entries, directories,
duplicates and symlinks are refused. Archive sizes are bounded. Upstream notices come from
locked Cargo/frontend inputs and pinned upstream copies in `notices/upstream.json`.

`install.json` records `desktop_version`, `installer_version`, `serial` and `startup` (receipts
from before the manifest, with `version`, still read). The Settings entry shows the Desktop
version (`DisplayVersion`) and the installer's own one (`InstallerVersion`).

## Release key

The private key never enters Git or CI. Only `installer/keys/release.pub` is committed; until
it exists, distribution builds stop (CI builds a keyless control installer with `-NoReleaseKey`,
which can check but never install). Tests use throwaway keys generated in memory, and fixtures
signed with a test key whose private half is not in the repository.

Generate the real key once, on the Windows VM that will sign (from `app/`):

```powershell
New-Item -ItemType Directory "$env:USERPROFILE\.zanryo-release" | Out-Null
bun run tauri signer generate -w "$env:USERPROFILE\.zanryo-release\zanryo-release.key"
```

- Choose a long password when asked (a passphrase from a password manager). It encrypts the key
  file (scrypt); it is never stored next to it.
- Two files appear: `zanryo-release.key` (private, password-protected) and
  `zanryo-release.key.pub` (public). Copy only the public one to `installer/keys/release.pub`, then
  commit it.
- Encrypted backup on the personal PC: copy `zanryo-release.key` into an encrypted container
  (for example a 7-Zip archive with AES-256 and *Encrypt file names*, or a BitLocker To Go drive),
  protected by another password. Keep both passwords in the password manager, not in the same
  place as the files. Test the backup once by signing a dummy file with the restored copy.
- Check the installer embeds it: `Zanryo-Installer.exe --release-key` prints the same key ID as
  the first line of the `.pub` (`minisign public key: …`, base64-decoded).
- Use this key for installer manifests only; give a future Tauri updater its own key.

Losing the private key means building and distributing a new installer with a new public key.
Should it leak: generate a new key, rebuild the installer with a higher version, and publish
manifests signed with the new key only. Installers carrying the old key then refuse every new
manifest (signature) and users need the new `Zanryo-Installer.exe`.

## Build

From the repository root on Windows x64 (PowerShell 7, Bun, Rust/MSVC and Tauri prerequisites):

```powershell
./installer/scripts/build-distribution.ps1                 # Desktop ZIP, manifest and installer
./installer/scripts/build-distribution.ps1 -DesktopOnly    # a new Desktop version only
```

Choose a fresh output directory (`-Output ...`). The script checks the three Desktop version
manifests, builds Tauri with `--no-bundle` and locked inputs, packages the actual `app.exe`,
writes the **unsigned** `zanryo-release.json` (`new-release-manifest.ps1`) and, unless
`-DesktopOnly`, builds `Zanryo-Installer.exe` with the static MSVC CRT and the public key. The built
installer then runs `--check-release <manifest> <zip>`: manifest rules, size, SHA-256 and safe
extraction, without installation.

The manual **Release Desktop** workflow creates a **draft + prerelease** `v<version>` with the
ZIP, the unsigned manifest and the installer for beta.2 or when explicitly requested.
CI never signs or publishes.
**Draft assets are not publicly downloadable.** The workflow refuses to overwrite a release.

## Publishing a version (manual)

1. Run **Release Desktop** for the version; review the draft (version, prerelease flag, source
   reference, notices, checksums). Publish `v<version>` (still a prerelease) so its ZIP becomes
   downloadable.
2. On the signing VM, get the ZIP and the manifest (`gh release download v<version>`), then sign
   with the installer you distribute:

   ```powershell
   ./installer/scripts/sign-release.ps1 -Manifest .\zanryo-release.json `
       -Key "$env:USERPROFILE\.zanryo-release\zanryo-release.key" `
       -Installer .\Zanryo-Installer.exe -Archive .\Zanryo-<version>-windows-x64.zip
   ```

   It asks the key password (hidden), signs with `tauri signer`, then has the installer verify
   signature, rules, size, SHA-256 and extraction (`--verify-release`).
3. When the installer changes, upload it to the channel first. For beta.2, confirm the
   [stable download](https://github.com/kyaemma/Zanryo/releases/download/channel-beta/Zanryo-Installer.exe)
   serves the exact new installer before replacing either manifest file. Then upload both
   manifest files in one command (GitHub still replaces the assets separately):

   ```powershell
   gh release upload channel-beta zanryo-release.json zanryo-release.json.sig --clobber
   ```

   (Create the channel once: `gh release create channel-beta --prerelease --title "Zanryo beta channel" --notes "Signed release manifest read by Zanryo-Installer.exe."`.)
4. Renewal before `expires`, without rebuilding: regenerate the manifest from the same ZIP
   (`new-release-manifest.ps1 -Archive … -Version …`, new serial and expiry), sign, upload.

`serial` defaults to the UTC time `yyyyMMddHHmm`, always increasing. `-ExpiresInDays` (180 by
default, at most 400) sets the expiry. The beta.2 floor is `-MinimumInstaller 0.1.0-beta.2`.
Keep it when renewing the beta.2 manifest.

## Installation and removal

- Windows x64, no elevation, in `%LOCALAPPDATA%\Programs\Zanryo`.
- Requires installed **Evergreen WebView2 Runtime**. User/machine registry views are checked;
  if missing, installation stops and displays Microsoft's download URL. Install it separately,
  then retry. Edge alone is insufficient. See [Microsoft's guidance](https://learn.microsoft.com/microsoft-edge/webview2/concepts/distribution).
- Signed manifest, then HTTPS download with real byte progress and cancellation during stalled
  requests. SHA-256 checks the ZIP against the signed digest. **Executables are not
  Authenticode-signed**: SmartScreen may warn about the installer itself.
- Temporary staging under the user's Programs directory, then replacement of the managed
  application directory. Unknown files and junctions are refused. Close Zanryo from the tray
  before replacement/removal. Processes are never forcibly stopped.
- Start Menu shortcut and per-user uninstall registration; startup is opt-in (off by default).
  Launch after installation is optional.
- Ordinary replacement errors/cancellation restore the previous tree and shortcuts/registry.
  Closing while busy requests cancellation and waits. Forced termination/power loss is not a
  crash-proof transaction: staging/previous files may remain; retain them for recovery.
- English or French, following the Windows display language (`--lang en|fr` forces one).

## Maintenance, reset and uninstallation

Running the installer again, or **Windows Settings → Apps → Zanryo → Modify**
(`uninstall.exe --maintenance`), opens the GPUI maintenance screen: **Reset Zanryo**,
**Uninstall Zanryo**, and **Update to <version>** when the channel offers a newer signed version
(**Reinstall** when it is the same). The maintenance screen states why an update is unavailable
(offline, expired or older manifest…) and can check again.

**Settings → Modify** and **Settings → Uninstall** start the installed `uninstall.exe`, which
copies itself to `%TEMP%\zanryo-worker-*\uninstall.exe` and exits. The copy waits for the
installed process to exit before showing the maintenance screen or the uninstall confirmation.
This releases the installed executable for replacement or removal. On closing, the copy schedules
removal of its executable and its empty temporary directory. If **Modify** on an earlier installation
still hits the executable lock, run the corrected `Zanryo-Installer.exe` from outside the installation
folder and reinstall once to update the installed maintenance copy.

Maintenance operations require Zanryo to be closed (single-instance mutex
`fr.kyaemma.zanryo-sim`). The confirmation screen refreshes the status automatically.

| Local data covered by **Reset** or **Uninstall and delete** | Location |
| --- | --- |
| Sources, settings, local history, send queue | `%APPDATA%\fr.kyaemma.zanryo\zanryo-v1.json`, its `.hub-scope` sidecar and temporary files named `zanryo-v1.json.tmp-*` |
| Interface preferences (language, gauges, hidden windows…) | `%LOCALAPPDATA%\fr.kyaemma.zanryo\EBWebView` (WebView2 profile) |
| Hub key, saved alert destinations | Windows Credential Manager, targets `<32 hex>.fr.kyaemma.zanryo` only |

Provider CLI sessions (`~/.codex`, `~/.claude`…), other credentials and remote Hub data are
preserved. Unknown entries directly in the Zanryo data folders are listed and kept, including
legacy `.tmp*` files whose source cannot be determined. **Uninstall and delete** covers the entire
WebView2 profile shown above. A junction to that profile is kept with its target.

The default **Uninstall** action keeps all local data. To erase it, open **Deletion options…**
and confirm on the separate screen. Program removal proceeds in order: shortcuts first, then
program files, then the Settings registration, and only then `uninstall.exe` and `install.json`,
so Settings can always retry an interrupted removal. A missing receipt, an already removed part,
or a foreign shortcut with the same name no longer blocks it. A foreign file remains in place even
when it is read-only or open without sharing. Uninstall lists and keeps staging workspaces
(`.zanryo-stage-*`), which can contain recovery files or belong to an installation in progress.

## Qualification before publication

```powershell
cargo test --manifest-path installer/Cargo.toml --locked
cd app
bun run check
bun test tests/
```

Release tests sign manifests with throwaway in-memory keys and check a fixture produced by the
real `tauri signer` (`fixtures/`): signature, tampering, other keys, legacy signatures, expiry,
`minimum_installer`, unknown formats and fields, URL/size/digest constraints, downgrade and
replay. Tests use synthetic ZIPs, temporary directories/shortcuts and a unique
`HKCU\Software\ZanryoInstallerTests\...` key, never a personal installation. They cover
integrity, unsafe/unexpected entries, incomplete/oversized downloads, cancellation, rollback,
reinstall/data preservation, limited removal and startup/registration restoration.
Data tests use temporary folders, a unique test credential service and a unique mutex name; they
cover deletion, credentials that are not Zanryo's, junctions, refusal while running and replays.
`cargo test -- --ignored real_vault_read_only` only counts the real Zanryo vault entries.

### Real lifecycle in an isolated profile

`--features qualification` builds a variant that is never distributed: it installs under
`ZANRYO_QUALIFY_ROOT`, reads `zanryo-release.json`, its `.sig` and the ZIP from
`ZANRYO_QUALIFY_DIR` (verified exactly like the real channel, with the key given by
`ZANRYO_RELEASE_PUBKEY`, e.g. a test key) and uses its own identity `fr.kyaemma.zanryo.qualification` (data folders,
credentials, mutex, Settings entry **Zanryo (qualification)**). The real GUI, registry, shortcuts,
Settings buttons and temporary uninstaller copy are exercised without touching an existing
Zanryo or its data. A development build also accepts `--preview <screen>` to review screens
without running any action.

Before publishing:

1. Review/merge the PR; build the intended commit via the manual workflow. Review the draft's
   version, prerelease flag, source reference, notices, checksums and asset names. Sign the
   manifest from the published ZIP, never from a rebuilt one.
2. In a disposable Windows VM/account, test missing WebView2, installation, launch/tray,
   shortcuts, startup unchecked/checked, cancel/retry, reinstall while closed, refusal while
   running, uninstall and preservation of synthetic configuration. Include spaces/non-ASCII
   paths. No personal provider accounts are needed.
3. Public download cannot succeed while the release is a draft. After human publication,
   repeat installation from public assets in that environment, including offline/retry.
   Draft-only validation is not a successful public download.

### Migrating from the Tauri NSIS installer

The Windows NSIS package before commit \`92945a9\` reported Desktop \`0.1.0\`.
It installed under \`%LOCALAPPDATA%\Zanryo\`, with its own \`Uninstall\Zanryo\`
and \`Software\kyaemma\Zanryo\` entries. The old release workflow and the
[Tauri CLI 2.12.4 NSIS template](https://github.com/tauri-apps/tauri/blob/tauri-cli-v2.12.4/crates/tauri-bundler/src/bundle/windows/nsis/installer.nsi)
document this layout. GPUI checks the registration, Windows version resources of both
executables, the NSIS uninstaller header and the Start menu shortcut before offering to migrate.
A recognized GPUI installation plus legacy installation markers blocks operations sharing
the same files or data until the conflict is resolved.

The signed beta channel must offer Desktop \`0.1.0-beta.2\` or later for this path.
The historical NSIS version predates the beta numbering. GPUI receipts still enforce their
usual Desktop version and manifest serial checks. The beta.2 manifest requires the beta.2
bootstrapper for both updates and migrations.

Migration preserves the historical Desktop data paths, the Windows credential namespace,
provider CLI sessions and the Hub connection. GPUI checks the new installation and Windows
registration before retiring the old program files. Existing managed Desktop and startup
shortcuts and an exact legacy Windows Run command are retargeted. A foreign file or shortcut
in an optional location is kept and reported. The installer never runs the historical
uninstaller. If cancellation or an error occurs, it attempts to restore the previous program,
links and registration. A resource changed by another program is preserved and may leave an
incomplete restoration. Keep any reported files and the staging directory in that case.
The rollback is in-process and does not guarantee recovery after power loss or a forced exit.

For native migration tests, use the isolated qualification settings above with a freshly
signed synthetic beta.2 channel. Set `ZANRYO_NSIS_TEST_BINARIES` to an isolated directory
containing synthetic `app.exe` and `uninstall.exe`. Use the historical Tauri version resources
on the synthetic application and a real NSIS uninstaller produced by the historical
template. Redirect any legacy setup used to produce these files to a disposable profile
and disjoint registry keys. The tests construct their own temporary profiles, registry
keys, mutex and credential target. Never supply binaries from a live installation.

```powershell
cargo test --manifest-path installer/Cargo.toml --locked --features qualification windows::legacy_tests:: -- --ignored --test-threads=1
```

### Windows Settings regression test

Run this test in a disposable Windows x64 VM or account with WebView2 and the Windows build
tools. Use an absolute `ZANRYO_QUALIFY_ROOT` under that account's temporary directory with a space
and an accented character, and a separate `ZANRYO_QUALIFY_DIR` for local signed fixtures. Generate
a throwaway installer signing key with `bun run tauri signer generate -w <path>` in `app/`, then
set `ZANRYO_RELEASE_PUBKEY` to its `.pub` path before building:

```powershell
cargo build --manifest-path installer/Cargo.toml --locked --features qualification --target x86_64-pc-windows-msvc
```

1. Prepare two synthetic ZIPs named `Zanryo-0.1.0-beta.2-windows-x64.zip` and
   `Zanryo-0.1.0-beta.3-windows-x64.zip` in `ZANRYO_QUALIFY_DIR`. Each must contain exactly
   `app.exe`, `icon.ico`, `LICENSE`, `THIRD_PARTY_NOTICES.md`, `SOURCE.txt` and
   `DEPENDENCY_LICENSES.txt` at its root. For `app.exe`, compile a disposable `fn main() {}` with
   `rustc --target x86_64-pc-windows-msvc` and use distinct `SOURCE.txt` markers. Generate and sign
   the channel manifest for beta.2 using `installer/scripts/new-release-manifest.ps1 -Serial 1`
   and `installer/scripts/sign-release.ps1` with the test key and qualification executable.
2. Install beta.2 and put a marker outside `Programs\Zanryo` under the qualification app-data
   directory. Use **Windows Settings → Apps → Zanryo (qualification) → Modify → Reinstall**.
   Verify the receipt still reports beta.2, the installed `uninstall.exe` remains runnable, and the
   marker remains. Verify the maintenance window belongs to the temporary copy and that copy is
   removed after closing.
3. Generate and sign the manifest for beta.3 with `-Serial 2`, then use the same Settings entry
   and **Update to 0.1.0-beta.3**. Verify the Settings version, receipt, source marker and registered
   `ModifyPath` all refer to the updated installation. Repeat beta.3 reinstall from Settings, then
   verify the app-data marker again.
4. Add `notes.txt` under the qualification program directory. Hold it open exclusively with
   `$lock = [IO.File]::Open($notes, 'Open', 'Read', 'None')` using its absolute path. From Settings,
   choose the default **Uninstall** action and complete removal before releasing the
   lock. Confirm the result lists `notes.txt`, the Settings entry and managed files are removed,
   and both the foreign file and app-data marker remain. Release the lock with `$lock.Dispose()`.

For the two uninstall options, build two qualification variants with different
`ZANRYO_QUALIFY_ROOT` and `ZANRYO_QUALIFY_INSTANCE` values (for example `keep` and
`erase`). The instance name isolates the Settings entry, mutex and credential namespace.
Use `--release` to exercise the graphical-subsystem worker used for distribution.
For each instance, record the installed file hashes, the synthetic credential and the
temporary worker path. The default **Uninstall** action keeps the data. To test deletion,
open **Deletion options…**, acknowledge the permanent deletion, then select
**Uninstall and delete**. After closing each worker, verify its executable and folder
are gone. The keep instance must retain all data hashes and its credential, even after
the erase instance ran. The erase instance must retain foreign files and CLI sessions.

No automatic background updates, Authenticode signing or WebView2 bootstrapper is included.
Do not call the beta qualified until the disposable-machine lifecycle test is completed.

## License

Original code: **AGPL-3.0-only**, per [LICENSE](../LICENSE). Third-party code/resources retain
their rights; see [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md). Source links and notices
accompany the binaries. No proprietary provider CLI is bundled.
