# Zanryo Lite et Zanryo Complete

**Lite** suit les quotas sur l’ordinateur avec les CLI locales. **Complete** confie au Hub l’installation des CLI, leurs sessions, les lectures et les alertes. Desktop pilote le Hub depuis la même interface. Une source Complete continue à être collectée après la fermeture de Desktop lorsque le Hub et la session fournisseur restent disponibles.

## Démarrer avec un Hub neuf

1. Lancez le Hub Docker ou Linux et créez une clé d’espace Zanryo avec `zanryo-hub key create "mon espace"`. Avec Docker Compose, lancez cette commande dans le service `hub` avec `docker compose exec hub`. Gardez le volume de données et utilisez une adresse HTTPS pour le Hub accessible à distance. [Démarrage du Hub](../hub/README.md#démarrer-et-créer-une-clé)
2. Dans Desktop, ouvrez **Hub → Connexion**, enregistrez l’adresse et la clé Zanryo, activez la connexion puis testez-la. Cette clé donne accès à l’espace Zanryo. Chaque compte fournisseur sera connecté séparément sur le Hub.
3. Dans **Sources → Mon Hub**, choisissez le fournisseur et cliquez sur **Ajouter**. Une carte apparaît en haut de la liste et suit chaque étape sur place, sans fenêtre à part. Si la CLI est absente du Hub, il installe d’abord la version officielle vérifiée et conserve son binaire.
4. La carte lance la connexion du compte sur le Hub. Selon le fournisseur, copiez le code d’appareil et saisissez-le sur le site officiel (**Ouvrir**), ou autorisez la CLI dans le navigateur puis collez dans la carte le code à usage unique (**Valider**). Le consentement se fait sur le site du fournisseur.
5. Dès l’autorisation, le Hub lit lui-même les quotas, avant de déclarer la connexion terminée : la carte remplit ses jauges et passe **En direct**. Cette première mesure active la collecte autonome. Si le fournisseur ne renvoie aucun quota, la carte le dit et propose **Lire les quotas** pour réessayer.

| Fournisseur | Parcours Complete |
| --- | --- |
| Codex | `codex login --device-auth` sur le Hub. Desktop affiche le code, à saisir sur la page officielle OpenAI. Le compte ChatGPT doit autoriser la connexion par code d’appareil. |
| Claude Code | `claude auth login --claudeai` sur le Hub. Autorisez la CLI sur le site Claude. Quand le navigateur fournit un code à usage unique, saisissez-le dans Desktop pour le transmettre au processus CLI en attente. |
| Antigravity | `agy acp --login` sur le Hub. Autorisez la CLI dans le navigateur Google, puis saisissez le code à usage unique dans Desktop quand il est demandé. |
| Grok Build | `grok login --device-auth` sur le Hub. Ouvrez le site officiel xAI et saisissez ou confirmez le code d’appareil dans le navigateur. |

La CLI officielle écrit sa session dans le profil du Hub. Les codes à usage unique transmis à Claude ou Antigravity restent en mémoire pendant l’autorisation. Les jetons de session et fichiers d’identifiants restent sur le Hub. Desktop ne transfère aucun cookie ni aucune session locale. Les tentatives sont limitées dans le temps et annulables. Le compte à rebours affiche l’échéance de la tentative côté Hub, qui est de dix minutes pour Antigravity. Le fournisseur peut invalider l’autorisation plus tôt. La réussite d’une autorisation et l’obtention d’une mesure sont affichées séparément. [Détails des parcours d’authentification](complete-auth.md)

Pour **Sources → Cet ordinateur**, connectez le compte dans la CLI locale, vérifiez que Zanryo trouve la CLI, puis ajoutez la source. Les options avancées acceptent le chemin d’un exécutable natif et un profil absolu. Les lectures et alertes locales s’exécutent dans le moteur Rust, y compris lorsque la fenêtre est masquée dans la zone de notification.

## Gérer une source Complete

- **Sources → Mon Hub → Gérer** affiche le dernier essai, la dernière mesure, l’état de connexion et les erreurs. L’aperçu et l’historique exposent les fenêtres, pools et resets effectivement reçus.
- L’intervalle se règle par source, de **5 à 1 440 minutes**. Sans réglage individuel, la source utilise `HUB_INTERVAL` (15 minutes par défaut). Le Hub vérifie les échéances par cycles d’environ 30 secondes, auxquels peut s’ajouter la durée des collectes en cours. Une lecture manuelle est limitée à une par minute et par source.
- **Mettre en pause** demande confirmation. Cette action suspend les lectures automatiques et les alertes de la source, tout en conservant le profil et l’historique. La reprise exige une première mesure enregistrée. Le parcours de gestion prend en charge la pause et la reprise.
- **Reconnecter le fournisseur** convient au même compte. Pour Claude et Grok, la CLI peut remplacer la session du profil avant la vérification d’identité. Le Hub refuse un autre compte et conserve les anciennes mesures. Une source Antigravity déjà identifiée par son profil doit être mise en pause et remplacée par une nouvelle source si elle nécessite une reconnexion. [Limites de la reconnexion](complete-auth.md)
- **Hub → Alertes** permet de gérer les seuils, les règles par source et les destinations Discord ou Telegram. Une règle s’applique à chaque fenêtre de quota séparément. [Contrat des notifications Hub](hub-notifications-api.md)

## Installation et stockage

Le provisionnement intégré couvre **Linux x86-64**. Il télécharge uniquement les artefacts connus du manifeste, contrôle leur taille et leur empreinte, puis vérifie leur version dans un profil vide. Les images Docker utilisent Debian Bookworm et un compte Hub sans privilèges root. Sous Docker, gardez le volume `/data` lors des recréations. En Linux natif, utilisez le même compte système et les mêmes chemins de données. Une CLI fournie par l’opérateur reste possible sur les autres architectures selon sa compatibilité. [Provisionnement et versions épinglées](complete-provisioning.md)

| Données | Répertoire ou fichier par défaut |
| --- | --- |
| CLI gérées | `/data/provider-tools` dans Docker. En Linux natif, `HUB_DB` suivi de `.tools`, modifiable avec `HUB_PROVIDER_TOOLS_DIR`. |
| Profils Codex | `HUB_DB` suivi de `.codex`, modifiable avec `HUB_CODEX_DATA_DIR`. |
| Profils Claude, Antigravity et Grok | `HUB_DB` suivi de `.providers`, modifiable avec `HUB_PROVIDER_DATA_DIR`. |
| Mesures, réglages, alertes | SQLite à l’emplacement `HUB_DB`. Les destinations d’alerte chiffrées nécessitent aussi le fichier `HUB_ALERT_KEY_FILE`. |

Les profils sont privés et distincts par espace et source. Une installation réussie est publiée dans la racine des outils du Hub. Un redémarrage peut interrompre une installation ou une autorisation en cours. Les profils déjà établis et l’historique reposent sur le stockage persistant.

SQLite passe en **version 10**. La table `managed_source_settings` ajoute la pause et la fréquence par source aux données et profils déjà enregistrés. Sauvegardez la base, les profils et la clé de chiffrement des alertes avant une mise à niveau. Un ancien binaire ne peut pas ouvrir une base v10. Les anciens collecteurs Codex et Claude configurés par environnement restent distincts des sources gérées.

## Contrats et compatibilité

- Les fournisseurs sont `codex`, `claude`, `antigravity` et `grok`. Une source locale ancienne sans fournisseur est lue comme Codex. Le fichier Desktop reste en version 1 avec des champs facultatifs.
- Les mesures séparent quota d’abonnement, API et crédits supplémentaires. La durée, le reset et les fenêtres non fournis restent inconnus. Les pools partagés ne sont pas dupliqués par modèle. Un échec conserve l’historique et signale la dernière mesure comme périmée.
- Claude identifie le compte et l’organisation avant et après la lecture. Grok vérifie l’identité de session exposée par la CLI et le quota de l’abonnement. Antigravity identifie le profil, car son enveloppe de quota ne fournit pas d’identifiant de compte. Utilisez un profil différent pour un autre compte Google.
- Les anciens Hubs gardent le parcours Codex par code. Desktop signale l’absence des routes Complete et réserve la préparation intégrée à un Hub compatible. L’ingestion Desktop conserve le contrat historique. Une observation locale avec une durée inconnue reste locale, avec ses alertes, sauf si une source Hub liée en a déjà la responsabilité.
- Pour le même compte suivi par les deux moteurs, liez explicitement la source locale à la source Hub correspondante. Cette liaison réserve les alertes au Hub et suspend les envois en double. Elle persiste pendant une indisponibilité temporaire. Un changement d’URL ou de clé effective et un import la réinitialisent.

Les routes Complete utilisent la clé Bearer du Hub. L’inventaire et l’installation de binaires sont communs au serveur. Les profils, mesures et réglages de sources sont limités à l’espace de la clé.

| Route | Fonction |
| --- | --- |
| `GET /v1/provider-installations` | Inventaire des quatre CLI et états de préparation. |
| `POST /v1/provider-installations/{provider}` | Prépare une CLI connue, sans commande, URL ni version fournies par le client. |
| `POST /v1/provider-sources` | Prépare une source privée Claude, Antigravity ou Grok. Codex conserve `POST /v1/codex-sources`. |
| `GET`, `POST`, `DELETE /v1/provider-sources/{id}/login` | Consulte, démarre ou annule une autorisation. Codex conserve ses routes équivalentes sous `/v1/codex-sources/{id}/login`. |
| `POST /v1/provider-sources/{id}/login/complete` | Transmet un code navigateur à la CLI Claude ou Antigravity en attente. |
| `GET`, `PATCH /v1/managed-sources/{id}` | Lit l’état de collecte et règle `enabled` ou `interval_minutes`. |
| `POST /v1/managed-sources/{id}/test` | Exécute une lecture ponctuelle du fournisseur et renvoie l’état de la source. |

## Versions et preuves

Vérifications au 10 novembre 2026. Une instance Docker de test avec volume neuf a installé les quatre CLI. Les quatre binaires ont répondu à `--version` après recréation avec le même volume et le réseau coupé. Cette preuve porte sur la persistance des **binaires**. [Essai de provisionnement Docker](complete-provisioning.md#vérification-du-provisionnement)

| Fournisseur | CLI Linux x86-64 | Connexion sur nouveau profil | Mesure sur abonnement | Collecte après redémarrage |
| --- | --- | --- | --- | --- |
| Codex | 0.167.0 | Préparation depuis Tauri et consentement dans le navigateur officiel réussis. | Une fenêtre de 7 jours, à 34 % utilisés, a été enregistrée avec sa date de reset. | Vérifiée avec Desktop fermé, puis après recréation du conteneur sur le même volume. |
| Claude Code | 2.1.289 | Préparation depuis Tauri et consentement dans le navigateur officiel réussis. | Le profil connecté renvoie `rate_limits: null`. Aucune fenêtre exploitable. | Session retrouvée après recréation du conteneur. Collecte inactive en attente d’une première mesure. |
| Antigravity | 1.5.2 | Préparation depuis Tauri et consentement Google réussis après relance d’une tentative expirée. | Quatre fenêtres réelles sur les pools Gemini et Claude/GPT, à 100 % restants, avec leurs resets. | Vérifiée avec Desktop fermé, puis après recréation du conteneur sur le même volume. |
| Grok Build | 1.0.41 | Préparation depuis Tauri et autorisation par code d’appareil sur le site xAI réussies. | La réponse de facturation indique une période unifiée sans pourcentage de quota inclus. | Session retrouvée après recréation du conteneur. Collecte inactive en attente d’une première mesure. |

La fenêtre Tauri a également servi à modifier la cadence Codex, mettre en pause et reprendre cette source, consulter l’historique Antigravity et tester une destination Discord factice. La règle Codex à 30 % a été enregistrée et confirmée par l’API. Avec Desktop fermé, le Hub a envoyé une alerte sur franchissement de seuil pour une source synthétique isolée, puis ignoré la répétition. [Journal et captures de validation](complete-validation.md)

Les parseurs, les processus bornés, l’absence de session et le refus de valeurs inconnues ont été vérifiés par les suites ciblées et les essais de CLI officielles. Les protocoles Claude et Grok restent expérimentaux et peuvent fournir une réponse sans quota même après autorisation. Antigravity est limité aux versions stables auditées de 1.1.11 à 1.5.2. [Détail des preuves et limites](complete-provider-proofs.md) · [Journal de validation](complete-validation.md)
