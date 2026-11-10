# Provisionnement des CLI du Hub

Une installation neuve du Hub peut commencer avec les quatre CLI absentes. Depuis Desktop connecté au Hub, choisir le fournisseur puis demander son installation. Le Hub télécharge et vérifie son exécutable, et Desktop suit l’état de l’installation. La connexion au compte fournisseur vient ensuite et utilise un profil privé séparé.

## Docker et Linux natif

L’image par défaut et la variante avec moteur de rendu utilisent Debian Bookworm pour les CLI Linux liées à glibc. Le processus Hub conserve l’UID 100 et le GID 101 de l’image Alpine. Le volume `/data` contient les binaires gérés dans `/data/provider-tools`. Il conserve aussi la base et les racines des profils, dans des emplacements distincts. Recréer le conteneur en gardant ce volume conserve les installations publiées.

Sur Linux natif, la valeur par défaut est le chemin de la base suivi de `.tools`. L’opérateur peut définir `HUB_PROVIDER_TOOLS_DIR` lors du bootstrap. Le parent doit exister et le compte système du Hub doit pouvoir créer le répertoire privé. Le Hub a besoin de certificats de confiance, de glibc compatible et d’un accès HTTPS aux origines du manifeste. Le provisionnement intégré couvre Linux x86-64. Les autres cibles peuvent utiliser une CLI fournie par l’opérateur, selon sa compatibilité avec les collecteurs.

Une CLI existante configurée via `HUB_CODEX_BINARY`, `HUB_CLAUDE_BINARY`, `HUB_ANTIGRAVITY_BINARY` ou `HUB_GROK_BINARY` est prioritaire. Son numéro de version est omis dans l’inventaire. Le Hub ne lance pas les binaires configurés pour produire cet inventaire. Les chemins legacy, dont le socket d’isolation Codex et le collecteur Codex par configuration d’environnement, gardent leur configuration et leurs contrôles. Les profils Codex gérés utilisent la résolution commune pour le binaire.

## Versions et intégrité

| CLI | Pin x86-64 | Origine officielle |
| --- | --- | --- |
| Codex | 0.167.0 | Package Linux musl complet, avec auxiliaires, ressources et digest publié. [Release Codex](https://github.com/openai/codex/releases/tag/rust-v0.167.0) |
| Claude Code | 2.1.289 | Binaire natif et SHA-256 du manifeste. [Manifeste Claude](https://downloads.claude.ai/claude-code-releases/2.1.289/manifest.json) |
| Antigravity | 1.5.2 | Archive officielle, vérifiée lors de l’audit initial avec le SHA-512 de l’installateur, puis épinglée par SHA-256. [Archive Antigravity](https://storage.googleapis.com/antigravity-public/antigravity-cli/1.5.2-4951595792859136/linux-x64/cli_linux_x64.tar.gz) |
| Grok Build | 1.0.41 | Binaire GCS distribué par l’installateur xAI, SHA-256 calculé depuis cet artefact. [Installateur Grok](https://x.ai/cli/install.sh) |

Le manifeste Go fixe l’URL, la taille et le SHA-256 des téléchargements. Les requêtes API n’acceptent ni URL, ni commande, ni version. Un seul téléchargement tourne à la fois, avec un délai maximal de cinq minutes. Le Hub contrôle la taille et le hachage avant extraction, refuse les liens et les chemins d’archive hors périmètre, puis vérifie la version du binaire avec un profil temporaire vide. Il publie les fichiers validés par renommage atomique. La vérification du téléchargement n’implique pas une connexion fournisseur.

Le Hub vérifie également le SHA-256 de l’exécutable géré avant de le déclarer disponible ou de le choisir pour une opération. Le résultat reste en cache tant que l’inode, la taille et les horodatages du fichier restent identiques. Si l’exécutable est modifié, il devient indisponible et peut être réinstallé depuis Desktop. Les chemins fournis par l’opérateur restent sous sa responsabilité. Le contrôle cible les modifications du binaire géré et ne constitue pas une séparation de privilèges contre un programme qui contrôle déjà le compte système du Hub.

Le probe Antigravity passe `AGY_CLI_DISABLE_AUTO_UPDATE=true`. Google documente la valeur exacte `true`. Lors de la validation, une copie de développement exécutée sans ce réglage est passée de 1.5.2 à 1.5.4. Avec le réglage, une initialisation ACP en profil vierge a laissé le SHA-256 de la version 1.5.2 inchangé. [Réglage de la mise à jour Antigravity](https://antigravity.google/docs/cli/troubleshooting#resolve-self-updater-locks-and-failures)

Une tentative échouée est relançable après trente secondes. Un redémarrage annule le travail en mémoire et conserve les installations publiées. Une coupure brutale peut laisser un répertoire de téléchargement temporaire dans la racine des outils. Prévoir environ 1,5 Gio libres dans le volume pour les quatre CLI et le pic d’extraction. Mettre à jour les pins dans le code après vérification des protocoles d’authentification et de quota.

## API

Les routes utilisent l’authentification Bearer du Hub. L’inventaire et le travail d’installation sont communs au Hub. Les comptes, les profils et les quotas restent séparés par espace et par source.

- `GET /v1/provider-installations` renvoie les quatre entrées. Chaque entrée inclut `provider`, `status`, `installable`, et quand connus `version` et `error_code`.
- `POST /v1/provider-installations/{provider}` accepte un corps vide pour `codex`, `claude`, `antigravity` ou `grok`. Il renvoie `202` et l’état `installing` ou `ready`. Une installation d’un autre fournisseur en cours renvoie `409`. Une plateforme non prise en charge renvoie `422`.
- Les états sont `absent`, `installing`, `ready`, `failed` et `unsupported`. `ready` indique un exécutable disponible, pas l’état de connexion du compte.

## Vérification du provisionnement

Le 10 novembre 2026, les variantes Docker texte et image ont été construites depuis un répertoire isolé sur la VM de développement. La variante image a rendu un PNG via resvg sous l’UID 100. Dans le conteneur texte, un volume de test neuf a démarré avec les quatre CLI absentes. L’installateur Go a téléchargé les quatre artefacts officiels, vérifié les SHA-256 des téléchargements et des exécutables, puis exécuté `--version` avec des profils temporaires vides. Les quatre CLI étaient prêtes en 25 secondes environ. Après recréation du conteneur avec le même volume et le réseau désactivé, les quatre binaires étaient toujours disponibles et ont répondu à `--version`. Cet essai valide le provisionnement et sa persistance sans ouverture de session fournisseur.
