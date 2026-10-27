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

Pour Codex, installer une version compatible de la CLI officielle, configurer sa session volontairement avec les moyens officiels, puis lancer le Hub sous le même utilisateur avec `HUB_CODEX_ENABLED=true`. `HUB_CODEX_BINARY` choisit le binaire. Le Hub lance `codex app-server`, sans prompt, et ne lit pas lui-même les fichiers d'authentification. Le processus Codex utilise néanmoins sa configuration et peut gérer ou renouveler sa session : exécuter uniquement si cela est acceptable. Ne pas activer simultanément plusieurs Hub sur la même session/source. Le Hub ne détecte pas automatiquement un changement de compte : attribuer un nouveau `HUB_INSTANCE` avant de changer de session pour éviter de mélanger historiques et alertes. Les erreurs sont volontairement génériques pour éviter de divulguer des secrets. Le comportement authentifié n'a pas été validé en conditions réelles.

## Docker

Depuis `hub/`, copier `.env.example` vers `.env`, remplacer le jeton par un secret aléatoire d'au moins 24 caractères, puis :

```sh
docker compose up --build -d
curl http://127.0.0.1:8080/health
curl -H "Authorization: Bearer $HUB_TOKEN" http://127.0.0.1:8080/v1/providers
```

Exporter `HUB_TOKEN` dans le shell pour la commande curl ou utiliser un client adapté sans inscrire le jeton dans l'historique. Le port publié est limité à localhost ; le serveur écoute dans le réseau du conteneur et exige le jeton. L'image ne contient ni Codex ni session : l'activation seule ne suffit pas. Pour une collecte, préférer le mode natif. Un montage personnalisé doit fournir un binaire compatible Linux et seulement les fichiers de session nécessaires, en lecture seule si possible, sans monter tout le home ; certaines versions de Codex peuvent nécessiter des écritures ou renouveler des identifiants et échouer avec un montage en lecture seule. Ne pas exposer les fichiers d'authentification à un conteneur non fiable.

Le volume nommé `hub-data` conserve SQLite. Pour sauvegarder de façon cohérente, arrêter le Hub puis copier le volume complet (base et éventuels fichiers WAL/SHM) ; restaurer dans un volume vide avec les mêmes permissions. Ne pas inclure ces fichiers dans Git. `docker compose down` conserve le volume ; `down -v` le supprime.

## Configuration

Variables : `HUB_LISTEN` (défaut `127.0.0.1:8080`), `HUB_TOKEN`, `HUB_DB` (défaut `./zanryo.db`), `HUB_CODEX_ENABLED` (`false`), `HUB_INSTANCE` (`default`, identifiant local choisi par l’opérateur), `HUB_CODEX_BINARY` (`codex`), `HUB_INTERVAL` (`15m`, `5m`–`24h`), `HUB_TIMEOUT` (`20s`, 1–60s), `HUB_RETENTION` (`2160h`, 24h–87600h), `HUB_THRESHOLD` (pourcentage utilisé, `80`). Une écoute non locale exige un jeton d'au moins 24 caractères. Prévoir TLS via un proxy de confiance pour tout trafic réseau ; le jeton bearer n'est pas chiffré par le Hub. Le healthcheck public ne révèle aucun quota.

Notifications facultatives : `HUB_DISCORD_WEBHOOK`, ou les deux `HUB_TELEGRAM_TOKEN` et `HUB_TELEGRAM_CHAT`. Une configuration partielle/invalide empêche le démarrage ; une sortie injoignable ou refusée est journalisée sans URL ni jeton et réessayée lors d'une prochaine observation valide. Pour HTTP 429, `Retry-After` est respecté entre l’intervalle de collecte et 24 heures ; ce délai en mémoire est perdu au redémarrage. Une transition au-dessus du seuil et une récupération confirmée sous le seuil sont mémorisées par fenêtre et destination dans SQLite. Une panne pendant l'envoi peut toutefois entraîner un doublon ou une perte : les webhooks ne garantissent pas l'exactement-une-fois. Éviter les doubles notifications en désactivant l'alerte correspondante sur Desktop ou sur Hub si les deux surveillent la même source.

## API en lecture seule

`GET /health` vérifie SQLite. Les routes suivantes exigent `Authorization: Bearer <jeton>` si configuré :

- `GET /v1/providers` : source, activation et dernier diagnostic.
- `GET /v1/latest` : dernière mesure par bucket et fenêtre, avec `ok` ou `stale`, dernière tentative et erreur générique. Une fenêtre absente d'une réponse ultérieure devient périmée, sans être remplacée par zéro.
- `GET /v1/history?limit=100` : observations les plus récentes, maximum 500.

Les mesures indiquent abonnement, provenance, fenêtre, pourcentage **utilisé**, restant calculé et reset seulement s'il est fourni. La rétention est appliquée lors des collectes : 90 jours par défaut avec au moins la dernière mesure de chaque fenêtre. Les valeurs ne sont pas une preuve d'accès futur ni un budget API. Les échecs conservent la dernière valeur ; le diagnostic fournisseur indique l'erreur même sans mesure précédente. Une seule boucle séquentielle évite les collectes concurrentes ; les échecs, y compris une éventuelle limitation 429 transmise par la CLI, attendent au moins l'intervalle suivant avec jitter. Les réponses RPC ne fournissent pas de `Retry-After` exploitable par ce Hub. Aucun retry immédiat, aucune requête d'inférence.
