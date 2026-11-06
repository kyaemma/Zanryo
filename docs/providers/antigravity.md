# Google Antigravity

Zanryo lit les quotas de modèles déclarés par la CLI officielle `agy`. Le format JSON de la commande `agy -p /usage --output-format json` est disponible à partir de la version 1.1.11. Quand les commandes slash sont actives, Google indique que cette lecture ne déclenche aucun tour de modèle. Zanryo accepte les versions stables 1.1.11 à 1.5.2. Les versions suivantes nécessitent une vérification du routage de la commande. [Notes de version 1.1.11](https://github.com/google-antigravity/antigravity-cli/blob/main/CHANGELOG.md#1111)

## Installation et session

- **Desktop.** Installez la CLI native depuis le guide Google. Sous Windows, l’installeur place généralement `agy.exe` dans `%LOCALAPPDATA%\agy\bin`. Sous Linux, le chemin par défaut est `~/.local/bin/agy`. Exécutez `agy` dans votre terminal, suivez la connexion Google, puis testez la source dans Zanryo. Desktop utilise le profil de la CLI de l’utilisateur, ou le profil renseigné dans la source. [Installation](https://antigravity.google/docs/getting-started?tab=cli)
- **Hub.** La CLI doit être accessible au processus Hub, par exemple par un chemin absolu. Utilisez le compte système du Hub pour authentifier `agy` avec le même répertoire `HOME` que celui de la source. Ce répertoire contient `.gemini`. Dans un terminal SSH, lancez `agy`, ouvrez l’URL fournie dans votre navigateur, puis collez le code d’autorisation dans le terminal. La collecte suivante réutilise cette session Linux. Sur `agy` 1.5.0 et versions ultérieures, Google documente également `agy acp --login`. [Authentification](https://antigravity.google/docs/cli/install) · [Mode ACP](https://antigravity.google/docs/cli/acp)

## Quotas et limites

La mesure utilise la fraction restante déclarée par chaque fenêtre du pool. La durée est connue pour les fenêtres `5h` et `weekly`. Les autres durées et les dates de réinitialisation absentes restent inconnues. Une fenêtre sans fraction est écartée. Les quotas du même groupe sont partagés par ses modèles et une seule mesure est conservée par fenêtre. Les crédits d’appoint et la facturation API Gemini sont distincts. [Quotas de modèles](https://antigravity.google/docs/cli/commands/usage) · [Forfaits](https://antigravity.google/docs/plans)

L’enveloppe quota n’inclut pas d’identifiant de compte. L’identité utilisée dans Zanryo correspond au chemin canonique du profil, pseudonymisé. Utilisez un profil distinct par compte Google pour séparer les historiques.

Avant chaque lecture, Zanryo valide la version et les réglages CLI du profil, lance `agy` dans un répertoire temporaire vide et refuse un profil configuré pour transmettre les commandes slash au modèle ou utiliser un fournisseur API. L’absence de fichier correspond aux réglages par défaut du CLI. Évitez de modifier les réglages Antigravity pendant une collecte. Le CLI relit ses préférences à son démarrage et la vérification préalable ne verrouille pas les écritures d’autres programmes. La réponse doit confirmer la commande `usage` et zéro tour avant tout enregistrement. [Réglages CLI](https://antigravity.google/docs/settings?tab=cli)

## Vérification

- **CLI réellement détectée.** Linux VM de développement, `agy` 1.4.0 sous `~/.local/bin`, confirmé avec `--version` et `--help`. La machine Windows de test disposait de l’application Antigravity 2.9.1. Aucun binaire `agy` n’a été trouvé dans son `PATH` ou dans le dossier d’installation par défaut.
- **Version officielle actuelle auditée.** Les binaires x64 Windows et Linux 1.5.2 ont été téléchargés en dossier temporaire et vérifiés avec les sommes SHA-512 des manifestes de l’installateur Google. Le contrôle statique retrouve le même routage vers le gestionnaire de commandes sur les deux plateformes. `--version` a été vérifié avec un profil vide. [Installateur Windows](https://antigravity.google/cli/install.ps1) · [Installateur Linux](https://antigravity.google/cli/install.sh)
- **Format testé.** Les tests Zanryo utilisent des fixtures synthétiques basées sur un [exemple capturé sur agy 1.2.12](https://github.com/lefos13/paseo-plugin-antigravity-cli/blob/main/server/testing/fake-agy.mjs). Le format de l’enveloppe quota n’est pas un schéma public versionné.
- **Collecte authentifiée sur Linux.** Le 6 novembre 2026, le collecteur Go de Zanryo lancé dans un dossier isolé a reçu quatre fenêtres de la CLI 1.4.0, avec la session existante et l’accord de l’utilisatrice. Les pools Gemini et Claude/GPT présentaient chacun des fenêtres de 5 heures et de 7 jours, avec 100 % restants et des dates de reset UTC. L’enveloppe confirmait zéro tour de modèle.
- **Vérification restante.** La collecte authentifiée sous Windows et le parcours d’authentification d’un nouveau profil Hub restent à vérifier.
