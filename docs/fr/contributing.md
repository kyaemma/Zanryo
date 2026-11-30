# Contribuer à Zanryo

[Documentation](../README.md) · [English](../en/contributing.md) · **Français** · [Projet](../../README.md)

Garder les changements ciblés et décrire le problème, le comportement obtenu et les vérifications exécutées. Desktop et le Hub sont indépendants : exécuter les contrôles pertinents pour la modification. Ne jamais joindre de session fournisseur, clé, jeton, base privée ou capture personnelle à un patch ou une issue.

## Structure du dépôt

- `app/` : application Desktop Tauri 2, Svelte 5, TypeScript et Rust.
- `hub/` : service Go autonome, SQLite et configuration Docker.
- `hub/renderer/` : moteur de rendu Node/TypeScript facultatif pour les cartes Discord.
- `docs/` : guides utilisateur et contributeur bilingues, références techniques et preuves datées.
- `installer/` : installeur Windows GPUI par utilisateur ; voir [le guide de build et de validation](../../installer/README.md).

## Desktop

Installer Bun 1.4 ou plus récent, Rust 1.90 ou plus récent et les [prérequis Tauri 2](https://v2.tauri.app/start/prerequisites/) du système. Depuis `app/` :

```sh
bun install --frozen-lockfile
bun run tauri dev
```

Le backend natif est nécessaire. L’aperçu navigateur ne contient pas de quotas fictifs. La collecte locale exige une CLI fournisseur déjà connectée depuis son terminal ; le Hub est facultatif. Pour des essais manuels avec un autre compte, utiliser un profil dédié.

Vérifications depuis `app/` :

```sh
bun run check
bun test tests/
bun run build
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo test --manifest-path src-tauri/Cargo.toml --lib --test backend
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
bun run tauri build --debug --no-bundle
```

Sous Windows, quitter Zanryo depuis le menu de la zone de notification avant de reconstruire l’exécutable. Fermer sa fenêtre peut seulement la masquer. Le comportement du tray Linux et le coffre système ont des limites dépendant de l’environnement : voir le [guide utilisateur](guide.md#installer-desktop). Les tests déterministes utilisent des fixtures ; les tests réels ignorés exigent une activation explicite et un profil de test authentifié adapté.

## Hub

Utiliser la version Go de [hub/go.mod](../../hub/go.mod), actuellement 1.26.8. Depuis `hub/`, sous Linux pour les collecteurs qui lancent les processus fournisseurs :

```sh
go test ./...
go vet ./...
go build -o bin/zanryo-hub ./cmd/zanryo-hub
```

Pour une utilisation manuelle, suivre l’[installation du Hub](guide.md#installer-le-hub) et le [déploiement](hub-deployment.md). Employer une base et des profils fournisseurs isolés pour les essais ; préserver les volumes utilisateur existants. La connexion réelle à un fournisseur et la livraison de notifications sont distinctes des tests déterministes.

## Renderer facultatif

Avec Node 24, depuis `hub/renderer/` :

```sh
npm ci
npm run check
npm test
npm run test:runtime
```

La [référence du renderer](../../hub/renderer/README.md) décrit les fixtures et les limites de rendu ; le [déploiement](hub-deployment.md#cartes-illustrées-discord) explique son installation. Conserver les notices et licences des assets avec le renderer.

## Documentation et revue

Mettre à jour les guides anglais et français ensemble lorsqu’un comportement utilisateur change. Garder les commandes CLI, identifiants API et noms de fournisseurs identiques dans les deux langues. Renvoyer à la référence technique existante plutôt que dupliquer son contrat détaillé. Les captures et journaux historiques décrivent leur environnement daté ; ils ne prouvent pas le support actuel.

Après un déplacement, vérifier les liens relatifs, ancres et images. Garder des pages de transition pour les anciens chemins publics et leurs ancres utilisées. Une modification documentaire seule demande une vérification de navigation et de contenu ; les builds sont utiles si les commandes ou le packaging changent.

Le [workflow CI](../../.github/workflows/ci.yml) se lance actuellement manuellement avec `workflow_dispatch` ; il ne s’exécute pas automatiquement à chaque push ou pull request. Indiquer ce qui a réellement été vérifié et les limites restantes. L’[index documentaire](../README.md#technical-references--références-techniques) mène aux contrats encore principalement en français.
