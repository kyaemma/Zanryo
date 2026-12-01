# Zanryo installer on Linux

The Linux build of the GPUI installer: same window, same per-user rules as on Windows
([README.md](README.md)). It installs Zanryo Desktop for the current user only, without root
rights and without a package manager.

**There is no Linux release yet.** The installer does not contact GitHub and reads no manifest:
it installs a Zanryo Desktop **already built on this machine**, makes it executable and creates
its application menu entry. The signed release path is kept in the code for a future Linux
release (see [A future Linux release](#a-future-linux-release)).

## Requirements

| | |
| --- | --- |
| Architecture | x86_64 |
| Session | Wayland or X11 |
| Graphics | A working Vulkan driver, for the installer window (GPUI renders with Vulkan) |
| Web engine | WebKitGTK 4.1, for Zanryo Desktop itself |
| Tray icon | A StatusNotifierItem host (see [Tray icon](#tray-icon)) |
| Build tools | Rust, Bun and the build packages below, since both programs are built locally |

Build packages:

| Distribution | Command |
| --- | --- |
| Debian, Ubuntu | `sudo apt install pkg-config libxkbcommon-x11-dev libwayland-dev libfontconfig-dev libfreetype-dev libx11-xcb-dev libxcb1-dev libvulkan-dev libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev librsvg2-dev libssl-dev` |
| Fedora | `sudo dnf install pkgconf libxkbcommon-x11-devel wayland-devel fontconfig-devel freetype-devel libxcb-devel vulkan-loader-devel webkit2gtk4.1-devel gtk3-devel libsoup3-devel librsvg2-devel openssl-devel` |
| Arch | `sudo pacman -S --needed base-devel libxkbcommon-x11 wayland fontconfig freetype2 libxcb vulkan-icd-loader webkit2gtk-4.1 gtk3 libsoup3 librsvg openssl` |

Before installing, the installer checks that WebKitGTK 4.1 loads (in a separate short-lived
process, with all its dependencies, exactly as Zanryo will). When it is missing, it stops and
shows the command for your distribution (`apt`, `dnf`, `pacman`, `zypper`).

## Installing

1. Build Zanryo Desktop, from the repository root:

   ```sh
   cd app
   bun install
   bun run tauri build --no-bundle
   cd ..
   ```

   The binary is `app/src-tauri/target/release/app`.

2. Build and run the installer:

   ```sh
   cd installer
   cargo run --release
   ```

   The installer finds `../app/src-tauri/target/release/app` by itself (the repository it was
   built from). Another binary: `cargo run --release -- --app /path/to/app`. The welcome screen
   shows the version (from `app/src-tauri/tauri.conf.json`) and the size of the build it found,
   or what is missing.

3. Click **Install**. Options: start Zanryo when you log in (off by default), open Zanryo when the
   installation finishes (on by default).

The installer copies the binary into a staging folder, checks it is a regular ELF executable (not a
link, not a script), sets it executable (`755`), adds its icon, license, notices and `SOURCE.txt`,
then swaps it in and writes the menu entry, all in one transaction (see below).

The language follows `LC_ALL`, `LC_MESSAGES` or `LANG` (French when it starts with `fr`, English
otherwise). `--lang en|fr` forces one.

### Updating

Rebuild `app/`, then run the installer again: the maintenance screen offers **Update to
<version>** when `tauri.conf.json` has a newer version than the installed one, **Reinstall**
otherwise (same version, new binary). Going back to an older version is refused, as on Windows.

## What the installer does

| Item | Location |
| --- | --- |
| Program files | `~/.local/share/zanryo/program/` (`app`, `icon.png`, `uninstall`, `install.json`, `LICENSE`, `THIRD_PARTY_NOTICES.md`, `SOURCE.txt`) |
| Application menu entry | `~/.local/share/applications/fr.kyaemma.zanryo.desktop` |
| Start at login (opt-in) | `~/.config/autostart/fr.kyaemma.zanryo.desktop` |

`~/.local/share` and `~/.config` follow `XDG_DATA_HOME` and `XDG_CONFIG_HOME` when they are set to
absolute paths. `~/.local/share/zanryo/program/app` is a copy: rebuilding `app/` does not change the
installed Zanryo until you run the installer again.

- `uninstall` is a copy of the installer. The menu entry has a **Manage Zanryo** action
  (right-click Zanryo in the application menu) that runs `uninstall --maintenance`: this is the
  Linux side of Windows Settings → Apps → Modify.
- The menu entries carry an `X-Zanryo-Root` line naming the program folder. An entry without it,
  or for another folder, belongs to someone else: the installer never overwrites it, and
  uninstallation leaves it in place and lists it.
- Replacement is transactional, as on Windows: the new version is staged next to the program
  folder (`~/.local/share/zanryo/.zanryo-stage-*`), the old folder is kept until the menu entries
  are written, and any failure restores the previous folder and entries.
- Links are never followed. The base folders are resolved once (so a `/home` that is itself a link,
  as on Fedora Silverblue, is fine), then any link inside the program folder, the menu entries or
  the data folder is refused or left in place.
- Linux lets a running program be replaced, so the installer checks it instead: it refuses to
  install, reset or uninstall while Zanryo runs (its D-Bus name `fr.kyaemma.zanryo.SingleInstance`
  on the session bus, or any process started from the program folder). Quit Zanryo from its tray
  menu (“Quitter Zanryo”), then click **Check again**. Nothing is ever killed.
- Nothing is written outside your home folder and nothing asks for `sudo`.

## Maintenance, reset and uninstallation

Run the installer again, or use **Manage Zanryo** in the application menu. The maintenance screen
offers **Update** or **Reinstall** (see [Updating](#updating)), **Reset Zanryo** and **Uninstall
Zanryo**. Without a desktop environment:

```sh
~/.local/share/zanryo/program/uninstall --maintenance   # maintenance screen
~/.local/share/zanryo/program/uninstall --uninstall     # straight to the uninstall confirmation
```

From the menu action, update and reinstall look for the build in the repository the installer was
built from, so they only work while that repository is still there.

Unlike Windows, no temporary copy is needed: on Linux a running program can delete its own file.
Uninstallation removes the menu entries first, then the program files, then `uninstall` and
`install.json`, and finally `~/.local/share/zanryo` if it is empty. An interrupted uninstallation
can be run again: it picks up where it stopped.

### Local data

Deleted by **Reset**, or by **Also delete my local data** when uninstalling (unchecked by
default). Nothing else is touched.

| Data | Location |
| --- | --- |
| Sources, settings, local history, send queue | `~/.local/share/fr.kyaemma.zanryo/zanryo-v1.json` (+ `.tmp*` from an interrupted atomic write) |
| Interface preferences (language, gauges, hidden windows…) | WebKitGTK data in the same folder: `localstorage`, `WebKitCache`, `CacheStorage`, `storage`, `mediakeys`, `cookies`, `hsts-storage.sqlite` and the other WebKit folders listed in `src/data.rs` |
| Hub key, saved alert destinations | Kernel keyring (keyutils), keys `keyring-rs:<32 hex>@fr.kyaemma.zanryo` only |

Never touched: provider CLI sessions (`~/.codex`, `~/.claude`…), the remote Hub's data, other
keys of the keyring, and any file or folder Zanryo did not create. Unknown entries and links are
left in place and listed on the result screen.

Note on the keyring: Zanryo Desktop stores its keys in the kernel keyring (session keyring, also
linked to the user's persistent keyring). The kernel does not keep it across reboots, so the Hub
key has to be entered again after a restart. This is a property of the Desktop app, not of the
installer.

## Troubleshooting

### “Zanryo Desktop is not built”

The installer found no binary at `app/src-tauri/target/release/app`. Build it (see
[Installing](#installing)), or pass it with `--app <path>` (for example when `CARGO_TARGET_DIR` is
set), then click **Check again**.

### “WebKitGTK 4.1 is required”

Install the package shown in the message, then click **Try again**.

### The installer window does not open

GPUI needs Vulkan. Run the installer from a terminal to see the error. Install your distribution's
Vulkan driver, for example `mesa-vulkan-drivers` (Debian, Ubuntu, Fedora), `vulkan-radeon`,
`vulkan-intel` or `nvidia-utils` (Arch). Virtual machines need 3D acceleration or Mesa's software
driver (lavapipe, included in the Mesa Vulkan packages above).

### Tray icon

Zanryo's tray icon uses the StatusNotifierItem protocol. KDE Plasma, Cinnamon, XFCE, MATE, Budgie
and most panels show it out of the box. GNOME needs the “AppIndicator and KStatusNotifierItem
Support” extension (preinstalled on Ubuntu). Without a visible tray, quit Zanryo with
`pkill -f zanryo/program/app`.

### “Zanryo is running” although it seems closed

Zanryo keeps running in the tray when its window is closed. Quit it from the tray menu. If it
crashed and the message stays, check `ps -ef | grep zanryo/program/app`.

### The menu entry does not appear

Most desktops pick up `~/.local/share/applications` immediately. Some need a new login. Check that
`XDG_DATA_HOME` (if set) is part of `XDG_DATA_DIRS` for your session.

## For maintainers

### Code

- `src/linux.rs`: paths, menu and autostart entries, transaction, running check, uninstallation.
- `src/local.rs`: finds and stages the local build. The icon, `LICENSE`, `THIRD_PARTY_NOTICES.md`
  and the Desktop version are embedded at compile time from the repository.
- `src/data.rs`: local data, keyring and D-Bus, for both platforms.
- `release.rs` and the download half of `package.rs` are compiled but not called under Linux
  (only the `--check-release` and `--verify-release` commands use them).

### Dependency pins

`installer/Cargo.lock` pins `libc` to 0.2.189 and `mio` to 1.2.4. gpui 0.2.2 pulls `xattr` 0.2.3
(through `zed-async-tar`), which reads `libc::ENOATTR`, removed for Linux from libc 0.2.190.
`mio` 1.2.5 requires libc 0.2.190, hence its pin too. Do not run a plain `cargo update` on the
installer: update other crates with `cargo update -p <crate>`, and lift these pins only once gpui
no longer depends on `xattr` 0.2.

### Tests

```sh
cd installer
dbus-run-session -- cargo test --locked
```

`dbus-run-session` gives the tests a throwaway session bus: the “Zanryo is running” tests own a
test D-Bus name there. Keyring tests write keys with a unique test service into the session
keyring and remove them. Install tests use temporary folders for the program, the menu entry and
the autostart entry; one of them runs a copy of `sleep` from the program folder to check that a
running program blocks replacement and removal. Nothing touches a real installation.

`cargo test -- --ignored real_vault_read_only` only counts the real Zanryo keys of the keyring.

CI (`installer-linux` job, Ubuntu 22.04) runs these tests and a release build of the installer.

### Real lifecycle in an isolated profile

`--features qualification` builds a variant that is never distributed. On Linux it uses
`ZANRYO_QUALIFY_ROOT/data` and `ZANRYO_QUALIFY_ROOT/config` in place of `XDG_DATA_HOME` and
`XDG_CONFIG_HOME`, and its own identity `fr.kyaemma.zanryo.qualification` (menu entry, autostart
entry, data folder, keyring service, D-Bus name). Its menu entry is written inside the fake
profile, so it does not show in the real menu:

```sh
cd installer
ZANRYO_QUALIFY_ROOT=/tmp/zanryo-qualify ZANRYO_QUALIFY_DIR=/tmp/zanryo-qualify \
  ZANRYO_RELEASE_PUBKEY=none cargo run --features qualification
```

(`ZANRYO_QUALIFY_DIR` and the key are only read by the signed path, unused under Linux for now.)

Before calling the Linux installer ready, test on disposable machines or VMs (at least one Debian
or Ubuntu, one Fedora, one Arch, GNOME on Wayland and KDE or X11): missing WebKitGTK, missing
build, installation, launch and tray, menu entry and **Manage Zanryo** action, start at login on
and off, reinstall while closed, refusal while running, update, reset, uninstall with and without
data, paths with spaces and non-ASCII characters.

### A future Linux release

The signed path is ready for when Linux gets a release, and only needs switching back on in
`main.rs` (`check_release` and `install` use `local.rs` under Linux):

- manifest `zanryo-release-linux-x64.json` (+ `.sig`) on `channel-beta`, same format and key as
  Windows; package `Zanryo-<version>-linux-x64.zip` with `app`, `icon.png`, the licenses,
  `DEPENDENCY_LICENSES.txt` and `SOURCE.txt`; installer `Zanryo-Installer-linux-x64`;
- `pwsh ./installer/scripts/build-distribution.ps1` on Linux builds all three (`-Platform linux`
  by default there), on Ubuntu 22.04 for glibc compatibility; output files that would clash with
  Windows ones in a shared release are suffixed (`SOURCE-linux-x64.txt`,
  `DEPENDENCY_LICENSES-linux-x64.txt`, `SHA256SUMS-linux-x64.txt`);
- `new-release-manifest.ps1 -Platform linux` writes and renews the manifest;
- `sign-release.ps1` signs it; on the Windows signing VM it cannot verify a Linux manifest and
  prints the `--verify-release` command to run with the Linux installer (Linux or WSL);
- `write-notices.ps1 -Platform linux` may need pinned notices in `notices/upstream.json` for
  Linux-only crates without license files;
- `release-desktop.yml` would need a Linux job (Ubuntu 22.04) and a final job that creates one
  draft with both platforms.
