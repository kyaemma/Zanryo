# Zanryo Desktop

Application autonome Tauri v2 + Svelte 5 + TypeScript + Rust. Collecte des quotas
d’abonnement Codex en lecture seule, JSON local et Hub Go facultatif.

Notifications Discord Webhook et Telegram : moteur Rust autonome pour les nouvelles
collectes locales, ou alertes gérées par le Hub, avec tests explicites et secrets dans
le coffre système. Voir le [contrat Notifications](../docs/desktop-notifications.md).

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
bun test tests
bun run build
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
bun run tauri build --debug --no-bundle
```

Fermer l’application (clic droit sur l’icône de la zone de notification, « Quitter Zanryo »)
avant de reconstruire l’exécutable Windows. Sous Windows, fermer la fenêtre la masque dans la
zone de notification et la collecte continue (information donnée une fois, réglable) ; réduire
la fenêtre ne l’arrête pas non plus, et seul « Quitter Zanryo » arrête la collecte. Sous
Linux, seul le menu de l’icône est fourni, sans mini-fenêtre, et fermer la fenêtre quitte par
défaut. Aucun serveur Hub n’est requis.
Ne pas confondre le JSON de configuration exporté sans secrets et le fichier
applicatif privé contenant les mesures. Voir le [contrat backend](../docs/app-backend-contract.md)
pour commandes, types, stockage sécurisé et limites actuelles.

## Recommended IDE Setup

[VS Code](https://code.visualstudio.com/) + [Svelte](https://marketplace.visualstudio.com/items?itemName=svelte.svelte-vscode) + [Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) + [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer).
