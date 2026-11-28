<p align="center">
  <img src="branding/banner/Zanryo_2048x682.png" alt="Zanryo" width="720">
</p>

<p align="center">
  <strong>残量 · Know what remains.</strong>
</p>

<p align="center">
  AI subscription quota monitoring for Codex, Claude Code, Antigravity and Grok Build,<br>
  on your desktop and, if you want, on your own server.
</p>

<p align="center">
  <img alt="Status: early development" src="https://img.shields.io/badge/status-early%20development-B06880?style=flat-square&labelColor=0B0C10">
  <a href="https://tauri.app/"><img alt="Tauri 2" src="https://img.shields.io/badge/Tauri-2-24C8DB?style=flat-square&logo=tauri&logoColor=white&labelColor=0B0C10"></a>
  <a href="https://svelte.dev/"><img alt="Svelte 5" src="https://img.shields.io/badge/Svelte-5-FF3E00?style=flat-square&logo=svelte&logoColor=white&labelColor=0B0C10"></a>
  <a href="https://www.rust-lang.org/"><img alt="Rust 2024 edition" src="https://img.shields.io/badge/Rust-2024-DEA584?style=flat-square&logo=rust&logoColor=white&labelColor=0B0C10"></a>
  <a href="https://go.dev/"><img alt="Go 1.26" src="https://img.shields.io/badge/Go-1.26-00ADD8?style=flat-square&logo=go&logoColor=white&labelColor=0B0C10"></a>
  <a href="https://sqlite.org/"><img alt="SQLite" src="https://img.shields.io/badge/SQLite-storage-4A90C2?style=flat-square&logo=sqlite&logoColor=white&labelColor=0B0C10"></a>
</p>

---

Zanryo answers one question: **how much of your AI subscription is left, and when does it reset?**

It reads your quota windows (5 hours, 7 days, and so on), keeps a history, and tells you how fresh each number is. An old measurement is marked as stale, and a missing one is never turned into a zero.

It comes in two parts:

- **Zanryo Desktop**, an app that works entirely on its own.
- **Zanryo Hub**, an optional self-hosted server that collects quotas while your computer is off, keeps their history and sends alerts.

<p align="center">
  <img src="docs/validation/complete-20261110/overview-real-quotas.png" alt="Zanryo Desktop overview showing quotas collected by a Hub for several providers, including one failed and one disabled source" width="900">
  <br>
  <sub>Desktop showing sources collected by a test Hub. The interface is currently in French.</sub>
</p>

## Desktop and Hub

**Desktop is where you look. The Hub is what keeps watch.**

|                          | Zanryo Desktop                                  | Zanryo Hub                                             |
| ------------------------ | ----------------------------------------------- | ------------------------------------------------------ |
| **Required?**            | Works standalone                                | Optional                                               |
| **What it is**           | A windowed app with a tray icon                 | A headless HTTP service, managed from Desktop          |
| **Runs on**              | Your computer                                   | A machine or server you control                        |
| **Collects**             | With the provider CLIs on your computer         | With its own CLIs and private provider sessions        |
| **Stores**               | A local file: 30 days, up to 1,000 readings     | SQLite: 90 days by default                             |
| **While your PC is off** | Nothing is collected or sent                    | Collection and alerts continue                         |
| **Alerts**               | Discord and Telegram, for local readings        | Discord and Telegram, for the readings in your space   |

That gives you two ways to use Zanryo, which you can combine:

- **Zanryo Lite** is Desktop on its own. It reads quotas through the CLIs on your computer, stores them locally and can send its own alerts. No server needed.
- **Zanryo Complete** adds a Hub that Desktop controls. From the app, you prepare each provider CLI on the Hub, connect your account through the provider's official sign-in, and manage collection and alerts. Once a source has its first valid reading, the Hub keeps collecting after Desktop is closed.

Desktop can also **sync** its local readings to a Hub. Collection then still depends on your computer being on.

## How it works

```mermaid
flowchart TB
    PROVIDERS(["AI providers"])

    subgraph PC["Your computer"]
        LCLI["Local provider CLIs<br/>your sessions"]
        APP["Zanryo Desktop<br/>Tauri · Svelte · Rust"]
        LOCAL[("Local history")]
        LCLI -- "quota read" --> APP
        APP --> LOCAL
    end

    subgraph SERVER["Your server · optional"]
        HCLI["Hub provider CLIs<br/>private profiles"]
        HUB["Zanryo Hub<br/>Go HTTP API"]
        DB[("SQLite")]
        HCLI -- "scheduled collection" --> HUB
        HUB <--> DB
    end

    ALERTS(["Discord · Telegram"])

    PROVIDERS <--> LCLI
    PROVIDERS <--> HCLI
    APP -- "manage sources · opt-in sync" --> HUB
    HUB -- "sources · latest · history" --> APP
    APP -- "local alerts" --> ALERTS
    HUB -- "Hub alerts" --> ALERTS
```

1. **Collect.** Zanryo asks each provider's CLI for your subscription limits. It does so without running a model turn: no prompt, no conversation. Wherever the CLI exposes it, the account identity is checked too.
2. **Store.** Each reading keeps its timestamp, its origin, and its reset time when the provider gives one. The default interval is 15 minutes. Unknown window lengths and resets stay unknown.
3. **Sync (optional).** When you enable it, Desktop sends new observations to your Hub. Earlier local history is not replayed.
4. **Alert (optional).** When a fresh reading crosses your threshold (80% used by default), runs out, or recovers, Desktop or the Hub notifies your destinations. Repeats are deduplicated.

If a collection fails, the last reading is kept and marked as stale. The Hub also labels readings pushed by a client as **client-reported and not verified by the Hub**.

When both Desktop and the Hub follow the same account, link the local source to its Hub source: the Hub then handles the alerts, so you don't get them twice.

## Features

### Desktop

- Remaining quota and reset countdown for each window, shown as bars or rings.
- Up to 32 local sources, each with its own name and, if needed, its own CLI path and profile.
- **Statistics** from your real local and Hub history, and an **Activity** timeline of threshold, exhaustion, recovery and collection events.
- Its own Discord and Telegram alerts, disabled by default. They work while Zanryo is running, including from the tray.
- Per-source alert rules: follow the global threshold, set a custom one, or mute the source.
- Clear freshness and error states, plus a tray icon with a mini window on Windows.
- Configuration import and export, without any secrets.

<p align="center">
  <img src="app/docs/source-alerts-ux/02-apres-desktop.png" alt="Per-source alert rules with a global threshold, a custom threshold or no alerts" width="760">
</p>

### Hub

- A single Go service with SQLite. The default Docker image does not need Node.
- **Private spaces by access key.** Devices using the same key see the same sources. Each new key creates a separate space. There are no accounts or passwords.
- On Linux x86-64, installs pinned and checksum-verified provider CLIs on request from Desktop.
- A separate private profile for each managed source, signed in through the provider's official flow.
- Per-source collection interval (5 minutes to 24 hours), with pause and resume.
- Discord and Telegram alerts, with settings for each space and rules for each source.
- Optional illustrated Discord alert cards (the **Accord** renderer, based on Node). Text alerts remain the default.

## Providers

Desktop and the Hub both have a collector for each provider below, but they have **not all been proven with a real subscription**.

| Provider        | Status          | What has been verified (November 10, 2026)                                                                  |
| --------------- | --------------- | ----------------------------------------------------------------------------------------------------------- |
| **Codex**       | ✅ Working      | Real quotas, including autonomous Hub collection with Desktop closed.                                       |
| **Antigravity** | ✅ Working on Hub | Real quotas through a Linux Hub. Signed-in local collection on Windows is not verified yet.               |
| **Claude Code** | 🧪 Experimental | Sign-in works, but the tested account returned no usable quota.                                              |
| **Grok Build**  | 🧪 Experimental | Sign-in works on the Hub, but the response contained no quota percentage.                                   |

These collectors depend on CLI interfaces that can change, some of them internal or experimental. Antigravity is limited to the audited stable versions 1.1.11 to 1.5.2. When a quota can't be read, Zanryo reports an error instead of inventing a value. See the [provider proofs and limits](docs/complete-provider-proofs.md).

## Quick start

There are no prebuilt releases yet, so you build Zanryo from source.

### Desktop

You need [Bun](https://bun.sh/) 1.4 or newer, Rust 1.90 or newer, and the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) for your system.

```sh
cd app
bun install
bun run tauri dev
```

For local sources, install the provider's CLI and **sign in with it first**. Then, in Zanryo, verify the CLI and add the source.

**Platforms:** Windows is the tested desktop platform. The code also targets Linux, but the Linux app has not been validated yet: its tray offers a menu only, and a saved Hub key may not survive a logout or reboot. macOS is not supported yet.

### Hub with Docker

```sh
cd hub
docker compose up --build -d
docker compose exec hub zanryo-hub key create "my space"
```

The key is **shown only once**, so store it somewhere safe. The Hub keeps only its SHA-256 hash. The published port is bound to `127.0.0.1:7007`. Keep the `/data` volume when you recreate the container: it holds the database, the CLIs, the provider sessions and the alert key.

### Hub without Docker

You need Go 1.26.8 or a compatible version.

```sh
cd hub
go build -o bin/zanryo-hub ./cmd/zanryo-hub
./bin/zanryo-hub key create "my space"
./bin/zanryo-hub
```

The Hub listens on `127.0.0.1:7007`.

### Connect Desktop to your Hub (Complete)

1. Open **Hub → Connexion**, enter the Hub address and your key, enable the connection and test it. Plain HTTP only works for local and private addresses, after you explicitly allow it.
2. In **Sources**, choose **Mon Hub** (my Hub), a provider and a name. If its CLI is missing, let the Hub prepare it.
3. Add the source, connect the provider, and finish the official sign-in in your browser.
4. Test the connection and quotas. After the first valid reading, the Hub can collect on its own.

The built-in CLI installation covers Linux x86-64. On other systems, you can provide a compatible CLI yourself. See the [Complete setup guide](docs/multi-providers.md).

## Security and privacy

- **No Zanryo cloud.** Your data stays on your computer and on the Hub you host.
- **Provider sessions stay where the CLI runs.** Session tokens and credential files are never copied from Desktop to the Hub. When Claude or Antigravity needs a one-time browser code, Desktop passes it to the CLI waiting on the Hub, where it is kept in memory only.
- **Pseudonymous identities.** Zanryo stores fingerprints or aliases of account identities, not email addresses.
- **Protected secrets.** For your Hub key and local alert destinations, Desktop uses in the Windows Credential Manager or the Linux kernel keyring, or keeps them in memory only if you choose.
- **Authenticated data routes.** Every Hub data route requires `Authorization: Bearer <key>`, even on localhost. Only `/health` is open.
- **Encrypted alert destinations.** Destinations saved through the API are encrypted with AES-GCM. Back up the database and its key file, and keep them separate and private. Destinations set through environment variables are only as private as the host.

> [!WARNING]
> The Hub has **no built-in TLS**. Never expose its plain HTTP port to the internet. Keep it on loopback and put an HTTPS reverse proxy or a tunnel in front of it. See [remote access](docs/deployment/hub.md).

## Repository map

```text
app/            Zanryo Desktop: Svelte interface and Rust backend (src-tauri/)
hub/            Zanryo Hub: Go service, Dockerfile and Compose files
hub/renderer/   Optional TypeScript renderer for illustrated alerts
docs/           Provider notes, contracts, deployment and validation reports
branding/       Logo, banner and interface captures
```

## Development

Desktop checks, from `app/`:

```sh
bun run check
bun test tests
bun run build
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
```

Hub checks, from `hub/`:

```sh
go test ./...
go vet ./...
```

## Documentation

Most of the detailed documentation is currently written in French.

- [Lite and Complete](docs/multi-providers.md): setup, source management and compatibility.
- [Hub guide](hub/README.md): keys, Docker, advanced collectors, HTTP API and alerts.
- [Remote access](docs/deployment/hub.md): LAN, Nginx, Caddy and GoProxify.
- Providers: [authentication](docs/complete-auth.md), [CLI provisioning](docs/complete-provisioning.md), [Claude](docs/providers/claude.md), [Antigravity](docs/providers/antigravity.md) and [Grok](docs/providers/grok.md).
- Alerts: [Desktop notifications](docs/desktop-notifications.md), [Hub notification API](docs/hub-notifications-api.md) and the [Accord renderer](hub/renderer/README.md).
- [Desktop backend contract](docs/app-backend-contract.md): commands, storage and limits.
- [Codex collector isolation](docs/codex-collector-isolation.md): a separate-user setup for native Linux.
- [Validation log](docs/complete-validation.md): what was tested, and what remains.

## Status

Zanryo is in **early development**. Interfaces, the HTTP API and storage formats may still change. Back up your Hub data before updating.

Zanryo is an independent project, not affiliated with or endorsed by OpenAI, Anthropic, Google or xAI. Their names and logos belong to their respective owners.
