# Zanryo Desktop

Standalone Tauri 2 + Svelte 5 + TypeScript + Rust app. Desktop reads subscription quotas through the Codex, Claude Code, Antigravity and Grok Build CLIs. It keeps local history and can connect to an optional Go Hub. Discord and Telegram alerts can be sent by the local Rust engine or by the Hub.

- User guide: [English](../docs/en/guide.md) · [Français](../docs/fr/guide.md)
- Development and checks: [English](../docs/en/contributing.md#desktop) · [Français](../docs/fr/contributing.md#desktop)
- [Documentation index](../docs/README.md) · [Backend contract](../docs/app-backend-contract.md) · [Notification contract](../docs/desktop-notifications.md) (technical references still mostly in French)

## Run from source

From this directory, with Bun, Rust and the system prerequisites listed in the contributor guide:

```sh
bun install --frozen-lockfile
bun run tauri dev
```

The first launch contains no sources or mock data. Local sources need a provider CLI already signed in through its terminal flow; Zanryo discovers the native executable or accepts an explicit path. Hub sources use their own sign-in flow from Desktop. A plain Vite browser preview needs the native backend to display data.

The main window uses a custom title bar (`decorations: false`). Its minimize, maximize, close and drag actions use the existing window capabilities. See the backend contract for IPC, storage and security details.

Quit Zanryo from its tray menu before rebuilding the Windows executable. Closing the window can hide it while collection continues. Linux uses a StatusNotifierItem popover where available and otherwise falls back to the native menu; closing the window quits by default. See the user guide for platform limits.

A portable configuration export excludes secrets and history; it is different from the private application data file. Back up that data before returning to an older version.

## Recommended IDE Setup

[VS Code](https://code.visualstudio.com/) + [Svelte](https://marketplace.visualstudio.com/items?itemName=svelte.svelte-vscode) + [Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) + [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer).

## License

Original code: **AGPL-3.0-only**, under the repository [LICENSE](../LICENSE). Third-party dependencies and assets retain their own terms; see [third-party notices and artwork policy](../THIRD_PARTY_NOTICES.md).
