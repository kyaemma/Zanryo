<p align="center">
  <img src="branding/banner/Zanryo_Transparent_2048x682.png#gh-dark-mode-only" alt="Zanryo" width="720">
  <img src="branding/banner/Zanryo_Transparent_Light_2048x682.png#gh-light-mode-only" alt="Zanryo" width="720">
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
  <a href="docs/en/guide.md"><strong>User guide</strong></a> ·
  <a href="docs/fr/guide.md"><strong>Guide d’utilisation</strong></a>
</p>

---

Zanryo answers one question: **how much of your AI subscription is left, and when does it reset?**

It follows your quota windows (5 hours, 7 days, and so on), keeps their history and can alert you on Discord or Telegram before you run out. An old reading is marked as stale, and a missing one is never turned into a zero.

Created and maintained by [kyaemma](https://github.com/kyaemma).

<p align="center">
  <img src="docs/images/overview.webp" alt="Zanryo Desktop overview: Codex and Claude read on this computer, Claude, Antigravity and Grok Build collected by a Hub" width="900">
  <br>
  <sub>Example sources. The interface is available in English and French.</sub>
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

- Remaining quota and reset countdown for each window, as bars or rings, local and Hub sources side by side.
- Add a source to your Hub in a few clicks from Desktop: the Hub installs the CLI, you sign in once, and it reads the quotas on its own from then on.
- Statistics and an activity timeline built from real readings.
- Discord and Telegram alerts, with a threshold for each source.
- A self-hosted Hub with private spaces by access key: no accounts, no Zanryo cloud.
- An interface in English and French, and optional illustrated alert cards for Discord.

## Providers

| Provider        | Status (as of November 30, 2026)                               |
| --------------- | -------------------------------------------------------------- |
| **Codex**       | ✅ Working, on Desktop and through the Hub                     |
| **Claude Code** | ✅ Working, on Desktop and through the Hub                     |
| **Antigravity** | ✅ Working through the Hub; Desktop supports agy 1.1.11–1.5.19 |
| **Grok Build**  | ✅ Working through the Hub (included weekly quota)             |

These collectors rely on CLI interfaces that can change. The Hub supports Antigravity 1.1.11–1.5.2 and provisions 1.5.2; its range differs from Desktop. [User guide](docs/en/guide.md#add-a-source-to-your-hub) · [Dated proofs and limits](docs/complete-provider-proofs.md).

## Privacy

Your data stays on your computer and on the Hub you host. Provider session files are never copied from Desktop to the Hub. The Hub has **no built-in TLS**, so never expose its plain HTTP port to the internet. [Security details](docs/en/guide.md#security).

## Status

Zanryo is in **early development**. Build Desktop from source with the user guide. For the Windows distribution and signed installer manifest, follow the [GPUI installer build](installer/README.md#build). Windows is the tested desktop platform. Linux implements a StatusNotifierItem tray popover with a menu fallback; compatibility depends on the desktop environment. Remembering credentials on Linux requires an unlocked desktop Secret Service. macOS is not supported. Interfaces and storage formats may still change.

## Documentation

- **[Documentation index / Index documentaire](docs/README.md)**
- **Using Zanryo:** [English](docs/en/guide.md) · [Français](docs/fr/guide.md)
- **Hub deployment:** [English](docs/en/hub-deployment.md) · [Français](docs/fr/hub-deployment.md)
- **Contributing:** [English](docs/en/contributing.md) · [Français](docs/fr/contributing.md)
- **Technical references** (mostly in French, migration pending): [Hub](hub/README.md) · [Lite and Complete](docs/multi-providers.md) · [Desktop backend](docs/app-backend-contract.md) · [Notification API](docs/hub-notifications-api.md)
- **Dated evidence:** [Provider checks](docs/complete-provider-proofs.md) · [November 10 validation log](docs/complete-validation.md). Historical results describe their test environment, not the current feature list.

Zanryo is an independent project, not affiliated with or endorsed by OpenAI, Anthropic, Google or xAI. Their names and logos belong to their respective owners.

## License

Original Zanryo code is licensed under the **GNU Affero General Public License version 3 only (`AGPL-3.0-only`)**. This includes Desktop, the Hub, the GPUI Windows installer, the renderer and original tools and scripts. See [LICENSE](LICENSE) for the complete terms.

Personal and commercial use, forks, modifications and redistribution are permitted under those terms. Redistribution must respect the license's copyleft obligations. If you modify the Hub and let users interact with it over a network, section 13 requires offering those users access to the Corresponding Source of that modified version. There is no requirement to share profits with Zanryo.

Third-party dependencies, fonts and provider logos retain their own licenses and rights; they are not relicensed as AGPL. Original Zanryo artwork can be reused and adapted under the same AGPLv3 terms, without implying that a fork is the official project. See [third-party notices and artwork policy](THIRD_PARTY_NOTICES.md).
