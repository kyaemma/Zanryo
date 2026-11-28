<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="branding/banner/Zanryo_Transparent_2048x682.png">
    <source media="(prefers-color-scheme: light)" srcset="branding/banner/Zanryo_Transparent_Light_2048x682.png">
    <img src="branding/banner/Zanryo_Transparent_Light_2048x682.png" alt="Zanryo" width="720">
  </picture>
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

<p align="center">
  <a href="docs/guide.md"><strong>User guide</strong></a> ·
  <a href="docs/guide.fr.md"><strong>Guide d’utilisation</strong></a>
</p>

---

Zanryo answers one question: **how much of your AI subscription is left, and when does it reset?**

It follows your quota windows (5 hours, 7 days, and so on), keeps their history and can alert you on Discord or Telegram before you run out. An old reading is marked as stale, and a missing one is never turned into a zero.

<p align="center">
  <img src="docs/validation/complete-20261110/overview-real-quotas.png" alt="Zanryo Desktop overview showing quotas collected by a Hub for several providers" width="900">
  <br>
  <sub>Sources collected by a test Hub. The interface is currently in French.</sub>
</p>

## Desktop and Hub

**Desktop is where you look. The Hub is what keeps watch.**

|                          | Zanryo Desktop                          | Zanryo Hub                                      |
| ------------------------ | --------------------------------------- | ----------------------------------------------- |
| **What it is**           | An app with a tray icon                 | An optional self-hosted service, with no web UI |
| **Collects**             | With the provider CLIs on your computer | With its own CLIs and private provider sessions |
| **Stores**               | A local file, 30 days of history        | SQLite, 90 days by default                      |
| **While your PC is off** | Nothing is collected or sent            | Collection and alerts continue                  |

- **Zanryo Lite** is Desktop on its own. No server needed.
- **Zanryo Complete** adds a Hub that you set up once, then manage from Desktop: provider CLIs, account sign-in, collection and alerts.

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

Zanryo asks each provider’s CLI for your subscription limits, without running a model turn. Desktop and the Hub can each send their own alerts. Desktop can also sync its local readings to your Hub.

## Highlights

- Remaining quota and reset countdown for each window, as bars or rings.
- Statistics and an activity timeline built from real readings.
- Discord and Telegram alerts, with a threshold for each source.
- A self-hosted Hub with private spaces by access key: no accounts, no Zanryo cloud.
- Optional illustrated alert cards for Discord.

## Providers

| Provider        | Status (as of November 10, 2026)                                    |
| --------------- | ------------------------------------------------------------------- |
| **Codex**       | ✅ Working                                                          |
| **Antigravity** | ✅ Working through the Hub; local Windows collection not verified   |
| **Claude Code** | 🧪 Experimental: no usable quota on the tested account              |
| **Grok Build**  | 🧪 Experimental: no quota percentage in the Hub response            |

These collectors rely on CLI interfaces that can change. [Proofs and limits](docs/complete-provider-proofs.md).

## Privacy

Your data stays on your computer and on the Hub you host. Provider session files are never copied from Desktop to the Hub. The Hub has **no built-in TLS**, so never expose its plain HTTP port to the internet. [Security details](docs/guide.md#security).

## Status

Zanryo is in **early development**. There are no prebuilt releases yet, so you build it from source. Windows is the tested desktop platform, the Linux app is not validated yet, and macOS is not supported. Interfaces and storage formats may still change.

## Documentation

- **Using Zanryo:** [English](docs/guide.md) · [Français](docs/guide.fr.md)
- **Technical references** (mostly in French): [Hub](hub/README.md) · [Lite and Complete](docs/multi-providers.md) · [Desktop backend](docs/app-backend-contract.md) · [Notification API](docs/hub-notifications-api.md) · [Validation log](docs/complete-validation.md)

Zanryo is an independent project, not affiliated with or endorsed by OpenAI, Anthropic, Google or xAI. Their names and logos belong to their respective owners.
