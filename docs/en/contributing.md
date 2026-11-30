# Contributing to Zanryo

[Documentation](../README.md) · **English** · [Français](../fr/contributing.md) · [Project](../../README.md)

Keep changes focused and describe the problem, resulting behavior and checks you ran. Desktop and the Hub are independent components: run the checks relevant to your change. Never include provider sessions, keys, tokens, private databases or personal screenshots in a patch or issue.

## Repository layout

- `app/`: Tauri 2, Svelte 5, TypeScript and Rust Desktop app.
- `hub/`: standalone Go service, SQLite and Docker configuration.
- `hub/renderer/`: optional Node/TypeScript renderer for illustrated Discord cards.
- `docs/`: bilingual user and contributor guides, technical references and dated evidence.
- `installer/`: per-user GPUI Windows installer; see [its build and validation guide](../../installer/README.md).

## Desktop

Install Bun 1.4 or newer, Rust 1.90 or newer and the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) for your system. From `app/`:

```sh
bun install --frozen-lockfile
bun run tauri dev
```

The native backend is required. A browser preview has no mock quota data. Local collection requires a provider CLI already signed in through its terminal flow; a Hub is optional. Use a dedicated profile for manual experiments with another account.

Checks from `app/`:

```sh
bun run check
bun test tests/
bun run build
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo test --manifest-path src-tauri/Cargo.toml --lib --test backend
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
bun run tauri build --debug --no-bundle
```

On Windows, quit Zanryo from its tray menu before rebuilding the executable. Closing its window may only hide it. Linux tray behavior and system key storage have environment-dependent limits: see the [user guide](guide.md#install-desktop). Deterministic tests use fixtures; ignored live tests require explicit opt-in and an appropriate authenticated test profile.

## Hub

Use Go matching [hub/go.mod](../../hub/go.mod), currently 1.26.8. From `hub/`, on Linux for the provider process collectors:

```sh
go test ./...
go vet ./...
go build -o bin/zanryo-hub ./cmd/zanryo-hub
```

For manual operation, follow [Hub setup](guide.md#install-the-hub) and [deployment](hub-deployment.md). Use an isolated database and provider profiles for tests; keep existing user volumes intact. Real provider sign-in and notification delivery are separate from deterministic tests.

## Optional renderer

With Node 24, from `hub/renderer/`:

```sh
npm ci
npm run check
npm test
npm run test:runtime
```

See the [renderer reference](../../hub/renderer/README.md) for fixtures and rendering limits, and [deployment](hub-deployment.md#illustrated-discord-cards) for installation. Keep the asset notices and licenses with the renderer.

## Documentation and review

Update the English and French guides together when user behavior changes. Keep CLI commands, API identifiers and provider names unchanged across languages. Link to the existing technical reference instead of duplicating its detailed contract. Historical screenshots and test logs describe their dated environment; they are not proof of current support.

Check relative links, heading anchors and images after a move. Keep transition pages for old public paths and used anchors. A documentation-only change needs navigation and content checks; build checks are useful if commands or packaging change.

The repository's [CI workflow](../../.github/workflows/ci.yml) currently runs manually with `workflow_dispatch`; it does not automatically run on every push or pull request. Report what you actually checked and any remaining limits. The [documentation index](../README.md#technical-references--références-techniques) links to contracts still mostly in French.
