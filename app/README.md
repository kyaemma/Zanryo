# Zanryo Desktop

Application autonome Tauri v2 + Svelte 5 + TypeScript + Rust. Collecte des quotas
d’abonnement Codex en lecture seule, JSON local et Hub Go facultatif.

```powershell
bun install
bun run tauri dev
```

Le premier démarrage ne contient aucune source ni donnée fictive. Ajoutez une
source Codex ; le binaire natif est découvert automatiquement ou choisi par chemin.
Une session ChatGPT CLI déjà authentifiée est requise ; Zanryo ne lance aucun login.

La fenêtre est sans décoration native (`decorations: false`) : la barre de titre, ses
trois contrôles et la zone de déplacement sont dessinés par l’interface Svelte. Les
permissions `core:window:allow-{minimize,toggle-maximize,close,start-dragging}` de
`capabilities/default.json` suffisent. Ouvert dans un simple navigateur, l’aperçu Vite
n’affiche aucune donnée fictive : le backend natif est requis.

```powershell
bun run check
bun run build
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
bun run tauri build --debug --no-bundle
```

Fermer l’application avant de reconstruire l’exécutable Windows. Fermer la fenêtre
arrête la collecte ; la réduire la conserve. Aucun serveur Hub n’est requis.
Ne pas confondre le JSON de configuration exporté sans secrets et le fichier
applicatif privé contenant les mesures. Voir le [contrat backend](../docs/app-backend-contract.md)
pour commandes, types, stockage sécurisé et limites actuelles.

## Recommended IDE Setup

[VS Code](https://code.visualstudio.com/) + [Svelte](https://marketplace.visualstudio.com/items?itemName=svelte.svelte-vscode) + [Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) + [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer).
