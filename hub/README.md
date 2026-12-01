# Zanryo Hub

A standalone Go + SQLite service for Linux, with no web UI. Each Zanryo access key opens a private space; it is separate from provider credentials. Desktop can manage the Hub's provider CLIs, sign-in, collection and alerts.

- Setup and use: [English](../docs/en/guide.md#install-the-hub) · [Français](../docs/fr/guide.md#installer-le-hub)
- Remote access and optional Accord cards: [English](../docs/en/hub-deployment.md) · [Français](../docs/fr/hub-deployment.md)
- Contributing and checks: [English](../docs/en/contributing.md#hub) · [Français](../docs/fr/contributing.md#hub)
- [Documentation index](../docs/README.md)

## Quick start

From `hub/`, with Docker Compose:

```sh
docker compose up --build -d
docker compose exec hub zanryo-hub key create "my space"
```

The key is shown once: store it safely and enter it in Desktop under **Hub → Connection**. The default published address is `127.0.0.1:7007`. Set up HTTPS or a tunnel before remote access; the Hub has no built-in TLS. Preserve the data volume when recreating the service. See the bilingual guides for native Go setup, backups and provider sign-in.

## Référence technique existante

Les sections suivantes conservent leurs chemins et ancres pendant la migration progressive vers une référence anglaise unique. Pour les parcours utilisateur actuels, suivre les guides bilingues ci-dessus. Les résultats de validation datés ne sont pas une matrice de support actuelle.

Hub Go + SQLite autonome. Une clé Zanryo ouvre **un espace privé de quotas** : plusieurs appareils avec la même clé voient les mêmes sources ; chaque nouvelle clé crée un autre espace. Une clé Zanryo n'est pas un identifiant OpenAI ou Claude. Les routes de données exigent toujours `Authorization: Bearer <clé>`, même sur localhost ou derrière un proxy. `/health` révèle seulement la santé de SQLite. Aucune clé n'est créée automatiquement et un Hub vide reste sain.

## Démarrer et créer une clé

Sous Linux, utilisez Go 1.26.8 ou une version compatible :

```sh
cd hub
go build -o bin/zanryo-hub ./cmd/zanryo-hub
./bin/zanryo-hub key create "mon espace"
./bin/zanryo-hub key list
./bin/zanryo-hub
```

`key create` affiche une seule fois un JSON avec `id` et `key` (256 bits aléatoires). Conservez la clé dans un gestionnaire sûr et saisissez-la dans **Hub → Connexion** dans Zanryo Desktop. Le Hub en conserve une empreinte SHA-256. `key list` affiche l’ID, le libellé, la date de création et la révocation. `zanryo-hub key revoke <id>` révoque immédiatement la clé pour les nouvelles requêtes et conserve les données de l’espace. Ces commandes exigent un accès local au fichier SQLite.

Par défaut, le serveur écoute `127.0.0.1:7007` :

```sh
read -rs ZANRYO_KEY  # coller la clé, puis Entrée
curl -H "Authorization: Bearer $ZANRYO_KEY" http://127.0.0.1:7007/v1/sources
unset ZANRYO_KEY
```

Ne mettez pas les clés dans les URL, journaux, scripts partagés ou l'historique du shell. Un argument de commande peut être visible brièvement aux autres processus du même hôte ; utiliser un client qui protège les en-têtes en production. Gardez la clé et la sauvegarde SQLite privées. Un proxy accessible publiquement ne rend pas localhost privé : activez HTTPS et protégez aussi les chemins et journaux du proxy.

## Docker

Depuis `hub/` :

```sh
docker compose up --build -d
docker compose exec hub zanryo-hub key create "mon espace"
docker compose exec hub zanryo-hub key list
# docker compose exec hub zanryo-hub key revoke <id>
```

Le port publié par défaut est `127.0.0.1:7007`. `HUB_HOST_PORT` et `HUB_CONTAINER_PORT` règlent les ports hôte et conteneur. Le healthcheck suit le port interne effectif. Les images utilisent Debian Bookworm et le service tourne sans privilèges root. Le volume `hub-data`, monté sur `/data`, conserve la base, les profils fournisseurs, les CLI préparées depuis Desktop et la clé de chiffrement des alertes. Conservez ce volume lors des recréations et protégez sa sauvegarde.

Le Hub accepte les bases v3 à v10 et migre les bases v3 à v9 vers v10 par migrations additives transactionnelles. Les bases v1/v2 restent incompatibles. Sauvegardez la base, les profils et le fichier de clé d’alertes avant une mise à jour. Un ancien binaire Hub ne peut pas ouvrir une base v10.

### Diagnostiquer la collecte

La base ne garde l’erreur d’une source que jusqu’à sa prochaine lecture réussie. Les journaux du conteneur gardent l’historique des lectures faites par le Hub :

```sh
docker compose logs --timestamps hub | grep 'collection:'
```

Une ligne quand une source commence à échouer ou change d’erreur, un rappel par heure tant qu’elle échoue, une ligne quand elle est relue, et une ligne quand le fournisseur ajoute ou retire une fenêtre de quota. Chaque ligne nomme le fournisseur, le libellé et le début de l’ID de la source, jamais la clé d’espace.

## Zanryo Complete depuis Desktop

Après le démarrage et la création de la clé, connectez Desktop dans **Hub → Connexion**. Dans **Sources → Mon Hub**, choisissez Codex, Claude Code, Antigravity ou Grok Build et cliquez sur **Ajouter**. Si la CLI est absente, le Hub la prépare d’abord : sur Linux x86-64, il télécharge une version épinglée, vérifie l’artefact et conserve le binaire dans son stockage. Une CLI compatible configurée par l’opérateur est prioritaire.

Autorisez ensuite le compte via le parcours officiel ouvert depuis Desktop. Le Hub lit les quotas dès l’autorisation, sans attendre d’action dans Desktop ; cette première mesure valide active la collecte autonome. **Gérer** permet de régler la fréquence de 5 à 1 440 minutes et de mettre la collecte et les alertes en pause en conservant le profil et l’historique. Les règles et destinations se règlent dans **Hub → Alertes**. [Parcours Complete](../docs/fr/guide.md#ajouter-une-source-au-hub) · [Contrats Complete](../docs/multi-providers.md) · [Provisionnement](../docs/complete-provisioning.md) · [Journal de validation](../docs/complete-validation.md)

## Configurations Codex avancées

### Sources gérées par le Hub (Linux)

Depuis l'hôte, avec le même `HUB_DB` et le même `HUB_CODEX_DATA_DIR` que le serveur :

```sh
./bin/zanryo-hub key list
./bin/zanryo-hub source create <id-espace> <id-source> "Mon Codex"
```

La commande locale crée une source vide et affiche son `codex_home` privé pour l'opérateur. Les ID source sont uniques dans leur espace et peuvent être identiques dans deux espaces. Chaque répertoire est distinct et créé en mode 0700 sous `HUB_CODEX_DATA_DIR` (par défaut `HUB_DB` suivi de `.codex`). Le parent doit déjà exister et être un emplacement de confiance, accessible uniquement à l'utilisateur du Hub ; le répertoire de données et les répertoires de session doivent lui appartenir, sans accès groupe ou autres, et ne peuvent pas être des liens symboliques. Conserver ce répertoire privé avec la base et conserver le même chemin de données après redémarrage. Sa perte ou son changement rend les sessions indisponibles ; aucune session n'est importée automatiquement.

Une source Codex gérée peut aussi être créée et authentifiée par l’API décrite ci-dessous. Le serveur lance un `app-server` éphémère pour chaque source active à sa cadence. Il utilise la CLI configurée avec `HUB_CODEX_BINARY` si elle est disponible, ou la CLI préparée par le Hub. Chaque processus géré utilise son propre `HOME` et `CODEX_HOME`. La révocation d’une clé suspend les collectes de son espace et conserve les fichiers et l’historique. Après un redémarrage, les mesures restent périmées jusqu’à une collecte réussie. Si l’identité vérifiée change, créez une autre source pour le nouveau compte.

La collecte historique `HUB_CODEX_ENABLED` décrite ci-dessous reste indépendante. Ne lui attribuez pas l'ID d'une source gérée dans le même espace ; en cas de conflit, les deux collectes sont suspendues pour cette source. Ne pointez pas le `CODEX_HOME` hérité vers un répertoire géré. Le processus historique reçoit uniquement les variables nécessaires à ses chemins, sa session, sa locale, son proxy et ses certificats. Les variables de configuration et d’alerte du Hub restent dans le Hub. Les alertes héritées restent limitées à `HUB_ALERT_SPACE` et peuvent notifier ses sources gérées.

### Collecteur historique

Pour rattacher une session locale à **un seul espace**, choisir son ID non secret dans `key list`, puis définir `HUB_CODEX_ENABLED=true` et `HUB_CODEX_SPACE=<id>`. `HUB_CODEX_SOURCE` (défaut `local-codex`) et `HUB_CODEX_LABEL` identifient la source ; `HUB_CODEX_BINARY` choisit la CLI. Le processus Codex doit être installé et authentifié pour l'utilisateur du Hub ; le Hub n'ouvre pas directement les fichiers de jetons et ne lance aucun prompt. Codex peut gérer et renouveler sa session. Le collecteur vérifie compte et workspace avant et après la lecture ; le champ workspace est expérimental, et une identité insuffisante est refusée. Les empreintes d'identité sont pseudonymisées par espace. Une modification d'identité crée un autre alias ; elle ne fusionne pas les historiques.

Pour le collecteur historique en Docker, le fichier facultatif `compose.codex.yaml` monte un binaire Codex Linux compatible avec l’architecture et les bibliothèques de l’image Debian, en lecture seule, et un répertoire `CODEX_HOME` **dédié** en lecture-écriture. Configurez `HUB_CODEX_BINARY_PATH`, `HUB_CODEX_SESSION_DIR` et `HUB_CODEX_SPACE`, attribuez au répertoire les droits de l’utilisateur non privilégié de l’image, puis authentifiez cette session avec le mécanisme officiel avant de lancer `docker compose -f compose.yaml -f compose.codex.yaml up -d`.

## API et ingestion

Toutes les requêtes de données utilisent la clé Bearer ; aucun identifiant d'espace fourni par le client n'est accepté comme autorité. Les données suivantes sont limitées à l'espace de cette clé :

- `GET /v1/sources` (ou `/v1/providers`) : sources, libellés, provenance, dernier essai et erreur. Une réponse authentifiée annonce avec `Zanryo-Observation-Unknown-Duration: 1` que les observations Claude, Antigravity et Grok peuvent omettre la durée d’une fenêtre.
- `GET /v1/latest?source=<id>` : dernières mesures et statut `ok`/`stale`. Le filtre `source` est facultatif et ne peut accéder qu'à cet espace. Une fenêtre absente d'une observation ultérieure, une erreur de collecte ou une valeur trop ancienne deviennent périmées. Pour une source gérée par le Hub qui a déjà fourni des mesures, une lecture planifiée en échec est relancée chaque minute et la dernière mesure reste affichée : la source n'est déclarée périmée, avec son erreur, qu'après cinq minutes sans retour. Une fenêtre dont la réinitialisation est passée est relue dans la minute.
- `GET /v1/history?source=<id>&limit=100` : historique, maximum 500 ; le filtre est facultatif.
- `DELETE /v1/sources/<id>` : supprime une source de l’espace, son historique, ses réglages et ses reçus d’événements ; pour une source gérée par le Hub, aussi son profil privé (la session fournisseur). Répond `409` pendant une connexion, une lecture ou pour une source configurée par l’opérateur. Une source encore synchronisée par un Desktop réapparaît à son prochain envoi.
- `POST /v1/observations` : observation normalisée d'un client. Taille maximale 64 Kio, une à 32 fenêtres. Identifiants `id`, `source_id`, `provider`, `bucket`, `window` : 1–64 caractères ASCII parmi lettres, chiffres, `.`, `_`, `-`. Libellé : 1–120 octets sans caractères de contrôle. Dates RFC 3339 ; l'observation ne peut pas dépasser deux minutes dans le futur ni dater de plus d'un an. Pour chaque fenêtre, `kind` vaut `subscription`, `api` ou `estimate` et `used_percent` va de 0 à 100. `window_minutes` est positif quand la durée est connue. Le Hub v10 accepte une durée omise pour Claude, Antigravity et Grok. `resets_at` est facultatif.

Exemple de corps synthétique :

```json
{"id":"observation-1","source_id":"codex-pc","label":"Codex PC","provider":"codex","observed_at":"2026-10-27T10:00:00Z","windows":[{"bucket":"codex","window":"primary","kind":"subscription","window_minutes":300,"used_percent":25}]}
```

Le client doit utiliser une date actuelle et un ID d'observation stable : répéter un ID avec le même contenu renvoie `duplicate: true`, le réutiliser avec un contenu différent renvoie 409. Une source a un ID stable propre à un compte/installation ; créer deux IDs pour deux comptes du même fournisseur. Un ID déjà lié à un fournisseur ou à une origine différente ne peut pas être repris. Les mesures envoyées par un client sont toujours étiquetées `origin: client`, `client-reported; not verified by hub` ; le Hub ne vérifie pas leur authenticité. Les mesures du collecteur local portent `origin: hub`. Ne jamais envoyer de cookies, de tokens fournisseur ou d'identifiants sensibles. Le client doit créer un nouvel ID de source lorsqu'il change de compte : l'API ne peut pas vérifier elle-même l'identité fournisseur rapportée. Les reçus d'ID sont conservés pour l'idempotence même après la rétention de l'historique.

### Device Code pour une source gérée

Ces routes utilisent la même clé Bearer que les autres routes. Leurs réponses portent `Cache-Control: no-store` ; ne journalisez ni les réponses de connexion ni les codes. Les valeurs ci-dessous sont fictives.

- `POST /v1/codex-sources` avec `{"id":"codex-bureau","label":"Codex bureau"}` crée la source pour l'espace de la clé et répond 201 avec `{"id":"codex-bureau","label":"Codex bureau","provider":"codex","origin":"hub"}`. Les ID et libellés suivent les règles de l'ingestion, sauf que `.` et `..` sont interdits comme ID ; aucun autre champ n'est accepté. La liste existante `GET /v1/sources` inclut cette source.
- `GET /v1/codex-sources/codex-bureau` renvoie son ID, son libellé, son fournisseur, son origine et un objet `login` correspondant à l'état ci-dessous.
- `POST /v1/codex-sources/codex-bureau/login`, sans corps, démarre la tentative et répond 202 `{"state":"starting"}`. La requête ne reste pas ouverte pour attendre l'approbation.
- `GET /v1/codex-sources/codex-bureau/login` permet de suivre la tentative. En attente, exemple : `{"state":"pending","verification_url":"https://auth.openai.com/codex/device","user_code":"ABCD-EFGH","expires_at":"2026-10-28T12:15:00.000000000Z"}`. L'utilisatrice ouvre elle-même l'URL officielle et saisit le code ; le Hub n'approuve rien automatiquement. `expires_at` est la limite de durée imposée par le Hub, calculée dès le démarrage de la tentative, et ne garantit pas que le fournisseur acceptera encore le code à cet instant.
- `DELETE /v1/codex-sources/codex-bureau/login` demande l'annulation ; l'état passe par `cancelling`, puis `cancelled` après arrêt du processus. Une tentative en cours de finalisation ne peut plus être annulée.

Les états sont `idle`, `starting`, `pending`, `cancelling`, `cancelled`, `finalizing`, `succeeded`, `expired` et `failed`. L'objet peut contenir un `error` générique en cas d'échec. Les instructions disparaissent dès que la tentative n'est plus en attente. `succeeded` signifie que la CLI a réussi et que le Hub a vérifié l'identité et lu les quotas dans la nouvelle session ; une collecte est alors déclenchée. Si la vérification échoue, notamment faute d'identité workspace ou de quotas, l'état est `failed`. Un changement de compte ou de workspace est refusé ; créer une nouvelle source. La tentative utilise un répertoire temporaire isolé afin qu'un échec ou une annulation ne remplace pas la session précédente.

Une seule tentative par source est autorisée, avec au maximum trois tentatives simultanées et dix démarrages par espace sur dix minutes ; le plafond est de 128 sources gérées par espace. Une tentative dure au plus 15 minutes, et le format du message Codex attendu est strict : un format inconnu ou une URL non officielle produit un échec. Ces limites de démarrage sont en mémoire. Un redémarrage interrompt les tentatives et remet leur état à `idle`, sans effacer les sessions déjà établies ; redémarrer une tentative si nécessaire. En cas d'arrêt brutal, un répertoire temporaire privé peut subsister ; il n'est pas réutilisé. Les quotas existants restent consultables et périmés jusqu'à la prochaine collecte réussie.

Erreurs : 400 pour des données invalides, 401 pour une clé absente ou révoquée, 404 pour une source inexistante dans l'espace, 409 pour un conflit ou une tentative déjà active, 429 pour une limite et 5xx pour une erreur de service. Les routes de connexion ne renvoient jamais de fichier d'authentification ou jeton fournisseur. Le format CLI et les méthodes Codex utilisées peuvent évoluer ; le parcours réel depuis Tauri et la reprise après recréation ont été validés sur l'instance isolée décrite dans le [journal Complete](../docs/complete-validation.md).

## Alertes et configuration

Les sorties globales facultatives sont **obligatoirement rattachées à un seul espace** par `HUB_ALERT_SPACE=<id>` : `HUB_DISCORD_WEBHOOK`, ou `HUB_TELEGRAM_TOKEN` et `HUB_TELEGRAM_CHAT`. Les autres espaces ne déclenchent aucune notification sur ces destinations. `HUB_THRESHOLD` règle le seuil par défaut de pourcentage utilisé (80 par défaut).

Chaque espace peut aussi configurer ses propres destinations par API, avec sa clé Bearer :

- `GET /v1/alert-settings` renvoie par exemple `{"source":"space","threshold":80,"discord_configured":true,"telegram_configured":false,"discord_format":"text"}`. `source` vaut `none`, `environment` ou `space`. La réponse ne contient ni URL, ni token, ni identifiant de conversation.
- `PATCH /v1/alert-settings` modifie seulement les champs fournis. Exemple avec des valeurs **fictives** : `{"threshold":85,"discord_webhook":"https://discord.com/api/webhooks/123456789012345678/EXAMPLE_TOKEN","telegram":{"token":"123456:EXAMPLE_TOKEN","chat_id":"-100123456"}}`. Le seuil doit être strictement supérieur à 0 et au plus égal à 100. Le webhook doit être HTTPS sur `discord.com` sous `/api/webhooks/` ; Telegram exige un token de bot et un chat ID ou nom `@canal`. `{"discord_webhook":null}` ou `{"telegram":null}` désactive la destination correspondante. Pour remplacer Telegram, fournir à nouveau les deux champs. Une réponse réussie a le même format non sensible que le GET.

Les routes limitent le corps à 8 Kio, répondent 400 aux champs invalides, 401 à une clé absente ou révoquée et 500 si le stockage chiffré est indisponible. Les réponses portent `Cache-Control: no-store`. Utiliser HTTPS pour le transport et ne pas journaliser les corps de requête au niveau du client ou du proxy.

La première modification API reprend les réglages d'environnement effectifs de cet espace, s'il en a, puis crée une configuration propre à l'espace. Dès lors, celle-ci remplace **toute** la configuration d'environnement pour cet espace ; désactiver les deux destinations ne réactive pas les destinations héritées. Les autres espaces sont indépendants. Cela évite d'envoyer à la fois via l'environnement et via l'API. Modifier une destination crée un état de déduplication distinct ; réactiver la même destination conserve son état antérieur. Les changements sont appliqués aux prochaines observations et aux prochains réessais sur des mesures fraîches.

Les destinations API sont chiffrées avec AES-GCM dans SQLite, liées à l'espace, avec une clé aléatoire distincte dans `HUB_ALERT_KEY_FILE` (par défaut `HUB_DB` suivi de `.alerts.key`). Le fichier est créé à la première modification, en mode 0600 ; son répertoire parent doit appartenir à l'utilisateur du Hub, ne pas être un lien symbolique et ne pas être accessible en écriture au groupe ou aux autres. Le fichier de clé ne peut pas être un lien symbolique ou multiple. Sauvegarder séparément la base et cette clé dans des emplacements protégés : une exportation de la base seule ne contient pas les destinations en clair. Si la clé est absente, modifiée ou inaccessible, les réglages chiffrés ne sont pas lus et les alertes concernées ne sont pas envoyées ; le Hub ne recrée pas silencieusement une clé. La protection suppose que la clé et les variables d'environnement restent privées sur l'hôte.

Le Hub propose aussi `POST /v1/alert-settings/test` pour envoyer un message fixe à une seule destination effectivement configurée. Ce test est accessible depuis les réglages d’alertes Hub dans Desktop. Ce test ne contient aucune mesure ni secret, ne change pas l'état des alertes automatiques et n'est pas réessayé automatiquement. Sa limite persistante de 60 secondes est par espace et canal (`discord` ou `telegram`) ; les échecs comptent aussi. Les cooldowns fournisseur après `429` sont partagés avec les envois automatiques, par espace et empreinte de destination. Les règles de requête, validations, statuts et messages d'erreur figurent dans la [référence HTTP des notifications](../docs/hub-notifications-api.md).

Les alertes client indiquent leur origine rapportée ; le Hub ne vérifie pas qu'une source client et une source Hub représentent le même compte. Les événements seuil et épuisement sont distincts, y compris en texte et sur Telegram. Une première mesure à 100 % produit seulement un épuisement. Une récupération exige une mesure fraîche sous le seuil ; le réarmement de période exige une échéance antérieure dépassée à la date de mesure et un avancement significatif du reset, pas son simple arrondi. Voir le contrat détaillé ci-dessous. L'identité de destination utilisée pour la déduplication est un HMAC.

Les 429 utilisent `Retry-After` et un backoff exponentiel borné, avec un cooldown persistant. En mode texte, le Hub réessaie tant que la mesure est fraîche. Un résultat incertain impose six heures d’attente, avec trois tentatives au maximum par transition. En mode image, le Hub dépose une pièce jointe puis convertit ce même message en Components V2. Une édition incomplète préserve la pièce jointe déjà acceptée. Une création incertaine épuise le budget de la transition, tandis qu’un 429 de création confirmé autorise un nouvel essai. Les webhooks ne garantissent pas une livraison exactement une fois. Ne surveillez pas la même source avec des alertes actives sur plusieurs appareils si les doublons sont indésirables.

Autres variables : `HUB_LISTEN`, `HUB_DB`, `HUB_INTERVAL` (15m, entre 5m et 24h), `HUB_TIMEOUT` (20s, 1–60s), `HUB_RETENTION` (2160h, 24h–87600h). `HUB_TOKEN` de l'ancien prototype est refusé. Pas de TLS intégré : voir [déploiement](../docs/fr/hub-deployment.md) pour LAN, Nginx, Caddy et GoProxify. Pour tester avec une session Codex réelle déjà authentifiée, `HUB_LIVE_TEST=1 go test -run '^TestLiveCodexToPrivateAPI$' -count=1 -v ./internal/hub` ; ce test utilise une base temporaire et un transport d'alerte factice.

## Expérience Claude Linux

Cette section décrit l’ancien collecteur interactif configuré par l’opérateur et ses validations historiques. Les nouvelles sources gérées utilisent la collecte structurée et le [parcours Complete actuel](../docs/fr/guide.md#ajouter-une-source-au-hub) ; les [preuves du 30 novembre](../docs/complete-provider-proofs.md#vérification-du-30-novembre-2026) consignent des quotas Claude reçus sur le Hub.

Le collecteur Claude expérimental utilise un profil Claude Code dédié et un processus interactif éphémère ; il ne lit pas les credentials. Il est limité à un espace et une source par instance. Sa configuration, ses limites (notamment Max non validé), la preuve de collecte et le contrat HTTP figurent dans le rapport d'expérience (rapport interne, hors dépôt public).

Chaque collecte Claude Linux s’exécute dans une réexécution privée du Hub, marquée `PR_SET_CHILD_SUBREAPER` avant de lancer la CLI ou tmux. Les descendants détachés restent ainsi récupérables après la sortie de leur parent. Le Hub principal garde son comportement de gestion des processus Codex. La collecte ne publie ses mesures qu’après la récolte de tous les enfants du superviseur ; une erreur, un arrêt ambigu ou un nettoyage non confirmé rend la collecte échouée.

Cette supervision nécessite Linux et l’accès à `/proc/self/task/*/children`, sans root, systemd ou cgroup délégué. Le canal de contrôle ferme la collecte à l’annulation et à la disparition du Hub. Le nettoyage dispose de deux secondes supplémentaires ; le Hub attend au maximum environ 3,2 secondes après annulation avant de signaler un échec. Un processus bloqué de façon non interruptible dans le noyau ou un superviseur tué extérieurement ne permettent pas de garantir une récolte complète ; aucune mesure n’est alors validée. Aucun support Docker Claude n’est validé par cette expérience.

## Alertes illustrées Accord (optionnelles)

Le binaire Go et l'image Docker par défaut restent autonomes, sans Node. `discord_format` vaut `text` par défaut pour chaque espace. Pour activer Accord, déployer le renderer puis envoyer **à son propre Hub** `PATCH /v1/alert-settings` avec la clé Bearer de l'espace et le corps `{"discord_format":"image"}`. Revenir à `{"discord_format":"text"}` désactive les images. Le PATCH ne déclenche aucun message. Le Desktop actuel propose ce choix dans **Hub → Alertes** après détection de la capacité ; l’ancien Desktop ignore le champ supplémentaire du GET et ses PATCH partiels le préservent.

Le [contrat notifications](../docs/hub-notifications-api.md) détaille transitions, anti-doublons, repli et limites. La [documentation renderer](renderer/README.md) fournit installation native, CLI et tests. En natif : Node 24, `npm ci && npm run build && npm prune --omit=dev` dans `hub/renderer/`, puis `HUB_ALERT_RENDERER=/chemin/absolu/renderer/dist/runtime.js` (et éventuellement `HUB_ALERT_NODE=/chemin/absolu/node`). Conserver `package.json`, `node_modules`, `dist`, les notices et licences ensemble. Ne pas copier les modules natifs d'une autre architecture/libc.

```sh
# Depuis la racine du dépôt ; aucun déploiement implicite
# Texte autonome (également cible finale par défaut)
docker build --target text -t zanryo-hub:text hub/
# Node + renderer + assets + modules natifs + licences
docker build --target image -t zanryo-hub:accord hub/
```

La cible `image` configure les chemins runtime. Chaque espace choisit son format d’alerte. Les modules natifs sont installés pour la plateforme cible. Le rendu resvg de l’image Debian amd64 a été vérifié sous le compte non privilégié du Hub. Arm64 reste à qualifier. [Journal de validation](../docs/complete-validation.md)

## License

Original code: **AGPL-3.0-only**, under the repository [LICENSE](../LICENSE). Third-party dependencies and assets retain their own terms; see [third-party notices and artwork policy](../THIRD_PARTY_NOTICES.md).
