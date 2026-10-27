# Zanryo Hub

Service Go autonome ; aucune dépendance à Desktop. Le seul collecteur actuellement implémenté lit les limites d'abonnement ChatGPT signalées par `codex app-server`. Il est désactivé par défaut. Sans source, `/v1/providers` indique `disabled`, et les mesures sont des tableaux vides. Pas de collecte Claude ni de consommation API ; voir [recherche](../docs/hub-collection-research.md).

## Démarrage natif

Avec Go 1.26.8 ou une version compatible et SQLite embarqué :

```sh
cd hub
go run ./cmd/zanryo-hub
curl http://127.0.0.1:8080/health
curl http://127.0.0.1:8080/v1/providers
```

Pour Codex, installer une version compatible de la CLI officielle, configurer sa session volontairement avec les moyens officiels, puis lancer le Hub sous le même utilisateur avec `HUB_CODEX_ENABLED=true`. `HUB_CODEX_BINARY` choisit le binaire. Le Hub lance `codex app-server`, sans prompt, et ne lit pas lui-même les fichiers d'authentification. Le processus Codex utilise néanmoins sa configuration et peut gérer ou renouveler sa session : exécuter uniquement si cela est acceptable. Ne pas activer simultanément plusieurs Hub sur la même session/source. Le collecteur vérifie `account/read` avant et après les limites, sans demander de renouvellement forcé. Il exige le type ChatGPT, un e-mail et `workspaceRouting.chatgptAccountId` (champ expérimental de la CLI). Si un champ manque ou change, la collecte échoue et les anciennes valeurs restent périmées. Aucun e-mail ni identifiant de workspace brut n'est enregistré : SQLite conserve une empreinte HMAC et un alias aléatoire par compte/workspace, avec une clé locale dans la même base. Cette pseudonymisation ne rend pas la base anonyme ; protégez et sauvegardez-la. Ce mécanisme dépend de la stabilité des champs de Codex et ne prouve pas une identité universelle : une version de CLI différente ou un compte sans e-mail peut être refusé. Avec la CLI 0.164.0, une lecture réelle native a été validée sur la VM. Les erreurs sont génériques.

## Docker

Depuis `hub/`, copier `.env.example` vers `.env`, remplacer le jeton par un secret aléatoire d'au moins 24 caractères, puis :

```sh
docker compose up --build -d
curl http://127.0.0.1:8080/health
curl -H "Authorization: Bearer $HUB_TOKEN" http://127.0.0.1:8080/v1/providers
```

Exporter `HUB_TOKEN` dans le shell pour la commande curl ou utiliser un client adapté sans inscrire le jeton dans l'historique. Le port publié est limité à localhost ; le serveur écoute dans le réseau du conteneur et exige le jeton. Les valeurs fictives sont refusées. `HUB_HOST_PORT` et `HUB_CONTAINER_PORT` permettent de changer les ports ; le healthcheck utilise le port de `HUB_LISTEN`. L'image ne contient ni CLI ni session : l'activation seule ne suffit pas.

### Codex dans Docker (facultatif)

Préparer **une session distincte**, jamais le home ou les identifiants personnels existants. Fournir un exécutable Codex Linux statique ou compatible Alpine, fiable et compatible avec l'architecture du conteneur ; le wrapper Node de certaines installations n'est pas un tel exécutable. Préparer un répertoire vide privé destiné uniquement à cette session. Le fichier `compose.codex.yaml` monte le binaire en lecture seule et ce seul répertoire en lecture-écriture sous `CODEX_HOME` : Codex peut y écrire et renouveler sa session. Le répertoire doit être accessible à l'utilisateur non privilégié de l'image. Par exemple, après `docker compose build`, obtenir son UID/GID avec `docker compose run --rm --no-deps --entrypoint id hub` et attribuer les permissions nécessaires au répertoire dédié. Ne pas rendre les identifiants lisibles par d'autres utilisateurs.

```sh
export HUB_CODEX_BINARY_PATH=/chemin/absolu/vers/codex-compatible
export HUB_CODEX_SESSION_DIR=/chemin/absolu/vers/session-dediee
# L'opérateur peut authentifier cette session séparée par le mécanisme officiel.
docker compose -f compose.yaml -f compose.codex.yaml run --rm --no-deps --entrypoint /opt/codex hub login --device-auth
docker compose -f compose.yaml -f compose.codex.yaml up --build -d
```

Vérifier les permissions et la compatibilité de la CLI choisie ; ne pas copier la session personnelle dans l'image ou monter le home complet. Cette voie a été testée avec une CLI factice, pas avec une session Codex authentifiée dans Docker. Le mode natif est validé et reste la voie recommandée.
Le volume nommé `hub-data` conserve SQLite. Pour sauvegarder de façon cohérente, arrêter le Hub puis copier le volume complet (base et éventuels fichiers WAL/SHM) ; restaurer dans un volume vide avec les mêmes permissions. Ne pas inclure ces fichiers dans Git. `docker compose down` conserve le volume ; `down -v` le supprime.

## Configuration

Variables : `HUB_LISTEN` (défaut `127.0.0.1:8080`), `HUB_TOKEN`, `HUB_DB` (défaut `./zanryo.db`), `HUB_CODEX_ENABLED` (`false`), `HUB_INSTANCE` (`default`, identifiant local choisi par l’opérateur), `HUB_CODEX_BINARY` (`codex`), `HUB_INTERVAL` (`15m`, `5m`–`24h`), `HUB_TIMEOUT` (`20s`, 1–60s), `HUB_RETENTION` (`2160h`, 24h–87600h), `HUB_THRESHOLD` (pourcentage utilisé, `80`). Une écoute non locale exige un jeton non fictif d'au moins 24 caractères. Prévoir TLS via un proxy de confiance pour tout trafic réseau ; le jeton bearer n'est pas chiffré par le Hub. Le healthcheck public ne révèle aucun quota.

Notifications facultatives : `HUB_DISCORD_WEBHOOK`, ou les deux `HUB_TELEGRAM_TOKEN` et `HUB_TELEGRAM_CHAT`. Une configuration partielle/invalide empêche le démarrage. L'état des transitions est conservé par compte, fenêtre et destination. Si un reset connu est passé et qu'un reset ultérieur est observé, une nouvelle période critique peut déclencher une nouvelle alerte ; sans preuve de période, aucune nouvelle période n'est supposée. Une récupération exige une mesure valide sous le seuil.

Avant chaque envoi, la tentative est enregistrée : un timeout ou un arrêt peut avoir livré le message sans confirmation. Le Hub attend six heures avant une nouvelle tentative incertaine et en limite le nombre à trois par transition. Pour HTTP 429, le délai `Retry-After` est respecté entre l'intervalle de collecte et 24 heures et conservé en base par destination. Un changement d'état peut abandonner une tentative non confirmée. Ces règles limitent les doublons et peuvent perdre une notification ; les webhooks ne garantissent pas l'exactement-une-fois. Éviter les notifications doubles en désactivant la même alerte sur Desktop ou sur Hub.
## API en lecture seule

`GET /health` vérifie SQLite. Les routes suivantes exigent `Authorization: Bearer <jeton>` si configuré :

- `GET /v1/providers` : source, activation et dernier diagnostic.
- `GET /v1/latest` : dernière mesure par compte local, bucket et fenêtre, avec `ok` ou `stale`, dernière tentative et erreur générique. Le nouveau champ `account` est un alias aléatoire local, stable tant que la base est conservée. Une fenêtre absente d'une réponse ultérieure devient périmée, sans être remplacée par zéro.
- `GET /v1/history?limit=100` : observations les plus récentes, maximum 500.

Les mesures indiquent abonnement, provenance, fenêtre, pourcentage **utilisé**, restant calculé et reset seulement s'il est fourni. La rétention est appliquée lors des collectes : 90 jours par défaut avec au moins la dernière mesure de chaque fenêtre. Les valeurs ne sont pas une preuve d'accès futur ni un budget API. Les échecs conservent la dernière valeur ; le diagnostic fournisseur indique l'erreur même sans mesure précédente. Une seule boucle séquentielle évite les collectes concurrentes ; les échecs, y compris une éventuelle limitation 429 transmise par la CLI, attendent au moins l'intervalle suivant avec jitter. Les réponses RPC ne fournissent pas de `Retry-After` exploitable par ce Hub. Aucun retry immédiat, aucune requête d'inférence.


La migration automatique du schéma V1 vers V2 conserve les historiques et alertes existants. Les observations V1, sans identité vérifiable, restent visibles mais toujours `stale` ; elles ne sont pas fusionnées avec les nouvelles. Après un redémarrage, les valeurs sont périmées jusqu'à une nouvelle collecte valide. La conservation de la base complète préserve la clé locale et les alias ; une nouvelle base crée de nouveaux alias.
