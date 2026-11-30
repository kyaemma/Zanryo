# Zanryo documentation / Documentation Zanryo

[Project / Projet](../README.md) · [License / Licence](../LICENSE) · [Third-party notices / Droits tiers](../THIRD_PARTY_NOTICES.md)

## English

- [User guide](en/guide.md): Desktop, Lite, Complete, providers, alerts and backups.
- [Hub deployment](en/hub-deployment.md): remote access, HTTPS and optional illustrated Discord cards.
- [Contributing](en/contributing.md): repository layout, development and useful checks.

## Français

- [Guide utilisateur](fr/guide.md) : Desktop, Lite, Complete, fournisseurs, alertes et sauvegardes.
- [Déploiement du Hub](fr/hub-deployment.md) : accès distant, HTTPS et cartes Discord facultatives.
- [Contribuer](fr/contributing.md) : structure du dépôt, développement et vérifications utiles.

## Technical references / Références techniques

These references remain at their existing paths, mostly in French. They will move progressively to a single English reference. Some sections still describe earlier implementations; use the bilingual guides for current user workflows and check the code for exact contracts.

Ces références restent à leurs chemins actuels, principalement en français. Elles évolueront progressivement vers une référence anglaise unique. Certaines sections décrivent encore des implémentations antérieures ; les guides bilingues décrivent les parcours utilisateur actuels, et le code précise les contrats exacts.

- [Desktop development](../app/README.md) · [Hub](../hub/README.md) · [Renderer](../hub/renderer/README.md)
- [Lite and Complete](multi-providers.md) · [Provider authentication](complete-auth.md) · [CLI provisioning](complete-provisioning.md)
- [Desktop backend](app-backend-contract.md) · [Desktop notifications](desktop-notifications.md) · [Hub notification API](hub-notifications-api.md)
- Providers / Fournisseurs: [Claude Code](providers/claude.md) · [Antigravity](providers/antigravity.md) · [Grok Build](providers/grok.md). Codex is covered in the Desktop and Hub references / Codex est couvert par les références Desktop et Hub.

## Historical evidence / Preuves historiques

These documents retain their original language and location for this pass. A dated result describes its test environment, not a general guarantee of current support. In particular, the November 10 Claude and Grok results predate the successful readings recorded on November 30.

Ces documents conservent leur langue et leur emplacement pour cette passe. Un résultat daté décrit son environnement de test, sans garantir un support général actuel. Les résultats Claude et Grok du 10 novembre précèdent notamment les lectures réussies consignées le 30 novembre.

- [Provider evidence: November 10 and 30, 2026](complete-provider-proofs.md)
- [Complete validation: November 10, 2026](complete-validation.md)
- [Collection research: October 27, 2026](hub-collection-research.md)
- [Legacy Codex isolation proposal](codex-collector-isolation.md)
- [Source alerts UX: November 6, 2026](../app/docs/source-alerts-ux/README.md)
- [Visual inventory V0.2: October 30, 2026](../branding/concept/V0.2/README.md)

The [GPUI installer](../installer/README.md) is a simulated prototype, not a download or installation path.

L’[installeur GPUI](../installer/README.md) est un prototype simulé, pas un parcours de téléchargement ou d’installation.

## Documentation maintenance / Maintenance documentaire

Keep the English and French user and contributor guides aligned when behavior changes, with a link to the other language. Keep API fields, protocol details and version pins in one technical reference. Preserve dated evidence without presenting it as current functionality. Retain transition pages and existing public anchors when moving documents.

Lorsqu’un comportement change, mettre à jour les parcours utilisateur et contributeur anglais et français ensemble, avec un lien vers l’autre langue. Garder une seule référence pour les champs API, protocoles et versions épinglées. Conserver les preuves datées sans les présenter comme des fonctionnalités actuelles. Lors d’un déplacement, préserver les pages de transition et les ancres publiques existantes.
