# Zanryo user guide

[Documentation](../README.md) · **English** · [Français](../fr/guide.md) · [Back to the project page](../../README.md)

The interface is available in English and French. It follows your system language; change it in **Settings → Language**. The labels in this guide are the English ones.

- [Choose your setup](#choose-your-setup)
- [Install Desktop](#install-desktop)
- [Add a source on this computer](#add-a-source-on-this-computer)
- [Install the Hub](#install-the-hub)
- [Connect Desktop to your Hub](#connect-desktop-to-your-hub)
- [Add a source to your Hub](#add-a-source-to-your-hub)
- [Remove a source](#remove-a-source)
- [Alerts](#alerts)
- [Settings](#settings)
- [Backups and updates](#backups-and-updates)
- [Security](#security)
- [Troubleshooting](#troubleshooting)

## Choose your setup

| Setup               | What you need     | When your computer is off                                  |
| ------------------- | ----------------- | ---------------------------------------------------------- |
| **Zanryo Lite**     | Desktop           | Nothing is collected or sent                               |
| **Lite + sync**     | Desktop and a Hub | The Hub keeps what it received, with no new local readings |
| **Zanryo Complete** | Desktop and a Hub | The Hub keeps collecting and alerting                      |

You can start with Lite and add a Hub later.

## Install Desktop

To build from source, you need [Bun](https://bun.sh/) 1.4 or newer, Rust 1.90 or newer, and the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) for your system.

```sh
cd app
bun install
bun run tauri dev
```

To build the Windows GPUI installer and Desktop package, follow the [installer build guide](../../installer/README.md#build).

Windows is the tested desktop platform. Linux implements a tray popover through StatusNotifierItem, with a menu-only fallback when no compatible host is available. This does not establish support for every desktop environment or Wayland configuration. Remembering credentials on Linux requires an unlocked Secret Service with a persistent default collection, such as GNOME Keyring or KWallet. macOS is not supported.

On first launch, choose **Zanryo Lite** or **Zanryo Complete**, or **Skip for now** to decide later.

## Add a source on this computer

1. Install the provider’s CLI and sign in **in your terminal**. Zanryo does not sign you in for local sources.

   | Provider    | Sign-in                                                             |
   | ----------- | ------------------------------------------------------------------- |
   | Codex       | `codex login`, with a ChatGPT account                               |
   | Claude Code | `claude auth login --claudeai`                                      |
   | Antigravity | Run `agy` and follow the Google sign-in (versions 1.1.11 to 1.5.19) |
   | Grok Build  | `grok login --device-auth`                                          |

2. Open **Sources → This computer**, then **Add a source**, and choose the provider. Zanryo looks for its CLI right away (**CLI found** or **CLI missing**).
3. If the CLI is not found, open **Advanced options** and set the path to the native executable. You can also set a dedicated profile folder, as an absolute path.
4. Click **Add and read my quotas**. The first reading starts right away.

Your quotas appear in **Overview**, together with the Hub’s: a small badge on each logo tells where a source is read (this PC or the Hub). **Statistics** shows their history, and **Activity** lists alert thresholds and collection events.

Only care about some windows (say, the 5-hour one)? The eye button on a card chooses which windows it shows, here and in the tray. Collection and alerts are not affected.

## Install the Hub

The Hub runs natively on Linux or in a Linux container. After this first setup, you manage it from Desktop.

### With Docker

```sh
cd hub
docker compose up --build -d
docker compose exec hub zanryo-hub key create "my space"
```

### Without Docker

On Linux, use Go 1.26.8 or a compatible version.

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

The Hub listens on `127.0.0.1:7007` by default. To reach it from another machine, set up HTTPS or a tunnel first: see [remote access](hub-deployment.md).

### Main variables

| Variable        | Default          | Purpose                                     |
| --------------- | ---------------- | ------------------------------------------- |
| `HUB_LISTEN`    | `127.0.0.1:7007` | Listening address, without Docker           |
| `HUB_HOST_PORT` | `7007`           | Published port, with Docker Compose         |
| `HUB_DB`        | `./zanryo.db`    | Database path (`/data/zanryo.db` in Docker) |
| `HUB_INTERVAL`  | `15m`            | Default collection interval, 5 min to 24 h  |
| `HUB_TIMEOUT`   | `20s`            | Collection timeout, 1 to 60 s               |
| `HUB_RETENTION` | `2160h`          | History retention (90 days)                 |

The [Hub guide](../../hub/README.md) covers the other options.

## Connect Desktop to your Hub

1. Open **Hub → Connection**. Enter the Hub address and save. A bare address is completed for you: `192.168.1.10:7007` becomes `http://192.168.1.10:7007`, and a public name gets `https://`. Plain HTTP only works for localhost or a private address, once you tick **I accept using HTTP on my local network**.
2. Paste your key and click **Save key**. You can keep it in the system vault, or only until you close Zanryo.
3. Click **Test the connection**.

Once the Hub answers, the **Hub** page opens on its alerts, and your Hub sources live in **Sources → My Hub**.

### Sync local readings

In **Hub → Connection**, turn on **Send my future local measurements to the Hub**. Desktop then sends new local readings to the Hub. Earlier history is not sent. The Hub marks these readings as reported by a client and not verified.

Readings this computer sends never show twice: its local cards are enough. Readings sent by **another** computer (another PC, or an old install) stay hidden until you turn on **Show readings from my other computers**, in the same place.

If the Hub already collects the same account, link your local source to it when you add the source (**Is this account already tracked by the Hub?**). The Hub then handles the alerts, so you don't get them twice.

## Add a source to your Hub

This is Zanryo Complete: the Hub keeps its own CLI and session for the account, and collects even when your computer is off.

1. Open **Sources → My Hub**, pick the provider and click **Add**. A card for the new source drops in at the top of the list and follows each step.
2. If the provider’s CLI is not on the Hub yet, the Hub installs the official version and checks it. This built-in installation covers Linux x86-64 and needs about 1.5 GiB of free space for all four CLIs. On other Linux architectures, provide a compatible CLI yourself.
3. Sign in to the account:
   - **Codex and Grok Build** show a code. Copy it, click **Open** to reach the provider’s page, and enter the code there. For Codex, your ChatGPT account must allow device code sign-in.
   - **Claude Code and Antigravity** open the provider’s page in your browser, then give you a one-time code: paste it into the card and click **Confirm**.
4. Once the account is authorized, the Hub attempts its first quota reading automatically. When that reading succeeds, the card fills its gauges and shows **Live**. The Hub then collects on its own, every 15 minutes by default.

A successful sign-in does not guarantee available quotas. If the provider gave no quota, the card says so and offers **Read quotas** to try again; autonomous collection needs a first valid reading.

For Antigravity, the Hub currently supports CLI versions 1.1.11 to 1.5.2 and provisions 1.5.2. Desktop supports local versions up to 1.5.19; these limits are different.

To manage a source later, click **Manage** next to it in **Sources → My Hub**. You can set its interval (5 to 1,440 minutes), reconnect the account, or pause it. Pausing stops its collection and alerts, and keeps its profile and history. Antigravity cannot be reconnected: pause the source and add a new one.

A source that already had measures keeps showing its last state while the Hub retries a failed reading every minute. It turns **Stale data** only if nothing comes back within five minutes.

## Remove a source

Every card in **Overview** and every row in **Sources** has a delete button, with a confirmation that says what goes:

- **A source on this computer** stops being read. Your provider session is not touched.
- **A Hub source**: the Hub stops collecting it and deletes its history and the provider session it kept. To follow it again, you sign in to the account again.
- **Readings from another computer** are deleted from the Hub. If that computer still sends them, they come back: stop sending from there first.

## Alerts

Zanryo sends alerts to a **Discord webhook** or a **Telegram bot**. Open **Notifications** and choose who sends them:

- **This computer**: for local readings. It is off by default and works only while Zanryo is running, including from the tray.
- **Your Hub**: for the readings in your Hub space. It keeps working when your computer is off. The same settings are in **Hub → Alerts**.

Then:

1. Add a destination. For Discord, create a webhook in the channel settings, under Integrations. For Telegram, create a bot with BotFather and get the chat ID; the bot must be able to write there.
2. Choose the threshold. The default is 80% **used**.
3. For each source, keep the global threshold, set a custom one, or turn its alerts off.
4. On this computer, turn standby on.

**Test destination** sends one real test message. Saving settings never sends anything.

If the same destination is configured on both this computer and the Hub for synced readings, check that only one of them is in charge.

**Illustrated Discord cards** are optional and only available with a Hub that includes the renderer. Choose **Illustrated Accord card** in the Hub alert settings. Telegram alerts, recovery messages and the destination test do not use these cards. See the [renderer guide](hub-deployment.md#illustrated-discord-cards) to install it.

## Settings

**Settings** fits on one screen:

- **Language**: Auto (follows the system), Français or English.
- **Gauges**: bars or rings, everywhere in Zanryo.
- Whether closing the window keeps Zanryo in the tray.
- **Read quotas every** 5 to 1,440 minutes (15 by default), and give up a reading after 1 to 60 seconds (20 by default), for sources on this computer.
- **Export** and **Import…** your configuration.

**Export** writes a `zanryo-config-<date>.json` file to your Downloads folder. A **Last export** block then shows the file and its folder, with **Show in folder** and a button to copy its path. An export never contains keys, history or identities.

**Import…** shows a summary before replacing anything. It removes the Hub key, local readings, the send queue and local alert destinations, and leaves sources and the Hub disabled.

When local readings are waiting to be sent to an unreachable Hub, a short notice appears at the top of Settings, with a button to drop them. They stay in this computer’s history.

## Backups and updates

- **Hub:** before an update, back up the database, the provider profiles and the alert key file (`<database>.alerts.key`). With Docker, they are all in the `/data` volume, along with the CLIs. For a consistent copy, stop the service first.
- `docker compose down` keeps the volume. `docker compose down -v` **deletes it**.
- The current Hub migrates databases from versions 3 to 9 to version 10. Older Hub versions cannot open it afterwards. Versions 1 and 2 are not supported.
- **Desktop:** back up `zanryo-v1.json` before going back to an older version. On Windows it is in `%APPDATA%\fr.kyaemma.zanryo\`, and on Linux in `~/.local/share/fr.kyaemma.zanryo/` by default.

## Security

- There is no Zanryo cloud. Your data stays on your computer and on the Hub you host.
- Provider session files are never copied from Desktop to the Hub. The one-time browser code for Claude or Antigravity is passed to the CLI waiting on the Hub and kept in memory only.
- Account identities are stored as fingerprints or aliases, not as email addresses.
- Desktop keeps your saved Hub key and local alert destinations in Windows Credential Manager or in the persistent default collection of the Linux desktop Secret Service. If the Linux vault is missing or locked, unlock or set up your desktop vault and retry, or turn off remembering to keep the value in memory until Desktop exits. Entries from older Linux builds can still be read while present in the kernel keyring. Save them again to move them to the persistent vault before a reboot clears the kernel keyring.
- Every Hub data route requires your key, even on localhost. Only `/health` is open.
- Alert destinations saved on the Hub through the app or API are encrypted with AES-GCM. Keep database and key backups private and separate. Destinations set through environment variables are only as private as the host.
- The Hub has **no built-in TLS**. Never expose its plain HTTP port to the internet.

## Troubleshooting

| Problem                            | What to check                                                                                              |
| ---------------------------------- | ---------------------------------------------------------------------------------------------------------- |
| The CLI is not found               | Select the native executable. On Windows, `.cmd`, `.bat` and `.ps1` shims are refused.                     |
| A source shows **Stale data**      | For a local source: a failed reading, a disabled source, an expired reset or a reading older than two collection intervals. Managed Hub sources retry failures for up to five minutes before becoming stale. Open the source to see the error. |
| Sign-in works but no quota appears | The provider may not expose it for this account. Click **Read quotas** on the card to try again.           |
| The Hub refuses the key (401)      | Check that the key is complete (it starts with `zry_`) and not revoked.                                    |
| HTTP is refused                    | Use HTTPS, or a localhost or private IP address with the warning accepted.                                 |
| Unknown sources appear             | They come from another computer that syncs to your Hub. Turn off **Show readings from my other computers**, or delete them. |
| Alerts arrive twice                | Link the local source to its Hub source, or keep a single sender.                                          |
| No alerts when the PC is off       | Only the Hub can send them, for readings it collects itself.                                               |
