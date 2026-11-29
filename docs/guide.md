# Zanryo user guide

**English** · [Français](guide.fr.md) · [Back to the project page](../README.md)

The app’s interface is currently in French. In this guide, **bold French labels** are what you see on screen, followed by their meaning.

- [Choose your setup](#choose-your-setup)
- [Install Desktop](#install-desktop)
- [Add a local source](#add-a-local-source)
- [Install the Hub](#install-the-hub)
- [Connect Desktop to your Hub](#connect-desktop-to-your-hub)
- [Alerts](#alerts)
- [Settings](#settings)
- [Backups and updates](#backups-and-updates)
- [Security](#security)
- [Troubleshooting](#troubleshooting)

## Choose your setup

| Setup               | What you need           | When your computer is off                       |
| ------------------- | ----------------------- | ----------------------------------------------- |
| **Zanryo Lite**     | Desktop                 | Nothing is collected or sent                    |
| **Lite + sync**     | Desktop and a Hub       | The Hub keeps what it received, with no new local readings |
| **Zanryo Complete** | Desktop and a Hub       | The Hub keeps collecting and alerting           |

You can start with Lite and add a Hub later.

## Install Desktop

There are no prebuilt releases yet. You need [Bun](https://bun.sh/) 1.4 or newer, Rust 1.90 or newer, and the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) for your system.

```sh
cd app
bun install
bun run tauri dev
```

Windows is the tested platform. The Linux app has not been validated yet: its tray offers a menu only, and a saved Hub key may not survive a logout or reboot. macOS is not supported.

On first launch, choose **Zanryo Lite** or **Zanryo Complete**. **Passer pour l’instant** (skip for now) lets you decide later.

## Add a local source

1. Install the provider’s CLI and sign in **in your terminal**. Zanryo does not sign you in for local sources.

   | Provider    | Sign-in                                                             |
   | ----------- | ------------------------------------------------------------------- |
   | Codex       | `codex login`, with a ChatGPT account                               |
   | Claude Code | `claude auth login --claudeai`                                      |
   | Antigravity | Run `agy` and follow the Google sign-in (versions 1.1.11 to 1.5.19) |
   | Grok Build  | `grok login --device-auth`                                          |

2. In Zanryo, add a source: choose the provider, then **Cet ordinateur** (this computer).
3. Use **Vérifier la CLI** (check the CLI). If it is not found, set the path to the native executable. You can also set a dedicated profile folder, as an absolute path.
4. Name the source and add it. The first reading starts right away.

Your quotas appear in **Aperçu** (overview). **Statistiques** shows their history, and **Activité** lists alert thresholds and collection events.

See [provider support](../README.md#providers): some collectors are still experimental.

## Install the Hub

The Hub is a service without a web interface. After this first setup, you manage it from Desktop.

### With Docker

```sh
cd hub
docker compose up --build -d
docker compose exec hub zanryo-hub key create "my space"
```

### Without Docker

You need Go 1.26.8 or a compatible version.

```sh
cd hub
go build -o bin/zanryo-hub ./cmd/zanryo-hub
./bin/zanryo-hub key create "my space"
./bin/zanryo-hub
```

### Your access key

- It is **shown only once**. Store it somewhere safe. The Hub keeps only its SHA-256 hash.
- One key opens one private space. Devices using the same key see the same sources.
- `zanryo-hub key list` lists your keys without revealing them. `zanryo-hub key revoke <id>` blocks a key and keeps the data of its space. With Docker, prefix these commands with `docker compose exec hub`.

The Hub listens on `127.0.0.1:7007` by default. To reach it from another machine, set up HTTPS or a tunnel first: see [remote access](deployment/hub.md).

### Main variables

| Variable        | Default                  | Purpose                                      |
| --------------- | ------------------------ | -------------------------------------------- |
| `HUB_LISTEN`    | `127.0.0.1:7007`         | Listening address, without Docker            |
| `HUB_HOST_PORT` | `7007`                   | Published port, with Docker Compose          |
| `HUB_DB`        | `./zanryo.db`            | Database path (`/data/zanryo.db` in Docker)  |
| `HUB_INTERVAL`  | `15m`                    | Default collection interval, 5 min to 24 h   |
| `HUB_TIMEOUT`   | `20s`                    | Collection timeout, 1 to 60 s                |
| `HUB_RETENTION` | `2160h`                  | History retention (90 days)                  |

The [Hub guide](../hub/README.md) covers the other options.

## Connect Desktop to your Hub

1. Open **Hub → Connexion** (connection). Enter the Hub address, for example `http://127.0.0.1:7007`, enable the connection and click **Enregistrer** (save). Plain HTTP only works for localhost or a private address, after you accept the warning.
2. Paste your key and click **Enregistrer la clé** (save the key). You can keep it in the system vault, or only until you close Zanryo.
3. Click **Tester la connexion** (test the connection).

### Let the Hub collect (Complete)

1. Add a source, choose the provider, then **Mon Hub** (my Hub).
2. If its CLI is missing, let the Hub prepare it. This built-in installation covers Linux x86-64 and needs about 1.5 GiB of free space for all four CLIs. On other systems, provide a compatible CLI yourself.
3. Click **Ajouter et connecter le compte** (add and connect the account), then **Connecter le fournisseur** (connect the provider).
4. Finish the official sign-in in your browser. Depending on the provider, you either type a device code on its website, or paste a one-time browser code back into Zanryo. For Codex, your ChatGPT account must allow device code sign-in.
5. Click **Tester la connexion et les quotas** (test connection and quotas).

A successful sign-in does not guarantee that the provider exposes your quotas. Autonomous collection starts after the first valid reading.

To manage a source, open it from **Hub → Sources du Hub** (Hub sources). You can set its interval (5 to 1,440 minutes), reconnect the account, or pause it. Pausing stops its collection and alerts, and keeps its profile and history. Antigravity cannot be reconnected: pause the source and create a new one.

### Sync local readings

In **Hub → Connexion**, turn on synchronization (**Synchroniser vos relevés locaux**). Desktop then sends new local readings to the Hub. Earlier history is not sent. The Hub marks these readings as reported by a client and not verified.

If the Hub already collects the same account, link your local source to it when you add the source (**Même compte que…**, same account as). The Hub then handles the alerts, so you don't get them twice.

## Alerts

Zanryo sends alerts to a **Discord webhook** or a **Telegram bot**. Open **Notifications** and choose who sends them:

- **Cet ordinateur** (this computer): for local readings. It is off by default and works only while Zanryo is running, including from the tray.
- **Votre Hub** (your Hub): for the readings in your Hub space. It keeps working when your computer is off. The same settings are in **Hub → Alertes**.

Then:

1. Add a destination. For Discord, create a webhook in the channel settings, under Integrations. For Telegram, create a bot with BotFather and get the chat ID; the bot must be able to write there.
2. Choose the threshold. The default is 80% **used**.
3. For each source, keep the global threshold, set a custom one, or turn its alerts off.
4. On this computer, turn monitoring on.

**Tester la destination** (test the destination) sends one real test message. Saving settings never sends anything.

If the same destination is configured on both this computer and the Hub for synced readings, check that only one of them is in charge.

**Illustrated Discord cards** are optional and only available with a Hub that includes the renderer. Choose **Carte illustrée Accord** in the Hub alert settings. Telegram alerts, recovery messages and the destination test do not use these cards. See the [renderer guide](../hub/renderer/README.md) to install it.

## Settings

In **Réglages** (settings) you can:

- show quotas as **Barres** (bars) or **Anneaux** (rings);
- choose whether closing the window keeps Zanryo in the tray;
- set the local collection interval (5 to 1,440 minutes, 15 by default) and timeout (1 to 60 seconds, 20 by default);
- manage the Hub synchronization queue;
- export or import your configuration.

An export never contains keys, history or identities. An import replaces your configuration after a preview: it removes the Hub key, local readings, the queue and local alert destinations, and leaves sources and the Hub disabled.

## Backups and updates

- **Hub:** before an update, back up the database, the provider profiles and the alert key file (`<database>.alerts.key`). With Docker, they are all in the `/data` volume, along with the CLIs. For a consistent copy, stop the service first.
- `docker compose down` keeps the volume. `docker compose down -v` **deletes it**.
- The current Hub migrates databases from versions 3 to 9 to version 10. Older Hub versions cannot open it afterwards. Versions 1 and 2 are not supported.
- **Desktop:** back up `zanryo-v1.json` before going back to an older version. On Windows it is in `%APPDATA%\fr.kyaemma.zanryo\`, and on Linux in `~/.local/share/fr.kyaemma.zanryo/` by default.

## Security

- There is no Zanryo cloud. Your data stays on your computer and on the Hub you host.
- Provider session files are never copied from Desktop to the Hub. The one-time browser code for Claude or Antigravity is passed to the CLI waiting on the Hub and kept in memory only.
- Account identities are stored as fingerprints or aliases, not as email addresses.
- Desktop keeps your Hub key and local alert destinations in the Windows Credential Manager or the Linux kernel keyring, or in memory only if you choose.
- Every Hub data route requires your key, even on localhost. Only `/health` is open.
- Alert destinations saved on the Hub through the app or API are encrypted with AES-GCM. Keep database and key backups private and separate. Destinations set through environment variables are only as private as the host.
- The Hub has **no built-in TLS**. Never expose its plain HTTP port to the internet.

## Troubleshooting

| Problem                                      | What to check                                                                                          |
| -------------------------------------------- | ------------------------------------------------------------------------------------------------------ |
| The CLI is not found                         | Select the native executable. On Windows, `.cmd`, `.bat` and `.ps1` shims are refused.                 |
| A reading is stale                           | The last collection failed or the reading is too old. Open the source to see the error.                 |
| Sign-in works but no quota appears           | The provider may not expose it. This was observed with Claude Code and Grok Build.                     |
| The Hub refuses the key (401)                | Check that the key is complete (it starts with `zry_`) and not revoked.                                |
| HTTP is refused                              | Use HTTPS, or a localhost or private IP address with the warning accepted.                             |
| Alerts arrive twice                          | Link the local source to its Hub source, or keep a single sender.                                      |
| No alerts when the PC is off                 | Only the Hub can send them, for readings it collects itself.                                           |
