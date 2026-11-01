# Notifications Hub

Ce document décrit les réglages et l'envoi de notifications par le Hub. Les routes exigent la clé Bearer de l'espace ; une clé ne permet d'accéder qu'à son propre espace. La lecture et la modification des réglages sont déjà disponibles dans le contrat Desktop ; seule la route HTTP de test décrite ici n'est pas encore intégrée à une commande IPC.

Les notifications automatiques déjà configurées continuent d'être gérées par le Hub. Un appel explicite à l'endpoint de test déclenche un vrai envoi au fournisseur. Seule une action explicite de l'utilisateur doit le déclencher : ni l'affichage/lecture des réglages, ni un PATCH, un import, ni une interrogation périodique ne doit appeler cette route.

## Lire et modifier les réglages

`GET /v1/alert-settings` reste disponible et renvoie uniquement l'état non sensible, par exemple :

```json
{"source":"space","threshold":80,"discord_configured":true,"telegram_configured":false}
```

`source` vaut `none`, `environment` ou `space`. La réponse ne contient ni URL de webhook, ni token, ni identifiant de conversation.

`PATCH /v1/alert-settings` conserve le contrat existant et modifie seulement les champs fournis. Le corps doit être un objet JSON non vide, limité à 8 Kio. Exemple fictif :

```json
{
  "threshold": 85,
  "discord_webhook": "https://discord.com/api/webhooks/123456789012345678/EXAMPLE_TOKEN",
  "telegram": {"token":"123456789:EXAMPLE_TOKEN","chat_id":"-1001234567890"}
}
```

`threshold` doit être strictement supérieur à 0 et au plus égal à 100. `discord_webhook` accepte une URL HTTPS Discord de la forme décrite dans [Validation des destinations](#validation-des-destinations). `telegram` exige ensemble `token` et `chat_id`. Un champ absent reste inchangé ; `{"discord_webhook":null}` ou `{"telegram":null}` désactive cette destination ; pour remplacer Telegram, fournir les deux valeurs. Les champs inconnus et les doublons sont refusés. Un PATCH ne déclenche aucun envoi de test.

GET/PATCH renvoient `401 unauthorized` si la clé est absente, invalide ou révoquée. GET renvoie `500 alert settings unavailable` si les réglages chiffrés sont indisponibles. PATCH renvoie `400 invalid alert settings` pour un JSON, objet, champ ou valeur invalide, et `500 alert settings unavailable` si le stockage ou la clé de chiffrement est indisponible. Ces erreurs sont du texte brut générique.

La première modification API reprend les réglages d'environnement effectifs de l'espace, s'il y en a, puis crée une configuration propre à cet espace. Elle remplace ensuite la configuration d'environnement pour cet espace ; désactiver ses deux destinations ne réactive pas les réglages hérités. Les réglages d'espace restent chiffrés avec AES-GCM dans SQLite. La clé privée existante, son emplacement et son format sont conservés ; ne supprimez pas et ne remplacez pas `HUB_ALERT_KEY_FILE` lors d'une mise à jour. Si elle devient indisponible, le Hub ne peut pas lire les réglages chiffrés.

Une ancienne destination enregistrée qui ne respecte plus la validation renforcée bloque la lecture et les envois, sans repli vers l'environnement. Un PATCH peut la remplacer ou la désactiver si la configuration résultante est entièrement valide. Cette réparation exige toujours la clé de chiffrement existante.

## Tester une destination

`POST /v1/alert-settings/test` envoie un message fixe à la destination effective enregistrée dans l'espace :

```http
POST /v1/alert-settings/test
Authorization: Bearer <clé de l'espace>
Content-Type: application/json
```

Corps exact (un seul champ) :

```json
{"destination":"discord"}
```

ou :

```json
{"destination":"telegram"}
```

La valeur choisit une destination déjà configurée ; cet appel ne permet pas de fournir ou remplacer une URL, un token, un chat ID, un texte ou un autre paramètre. Les champs manquants, inconnus ou dupliqués, une valeur autre que `discord` ou `telegram`, un corps vide ou un JSON invalide répondent `400 Bad Request` (`invalid alert test`). La taille du corps est limitée à 1 Kio.

Le texte de test est fixe. Telegram reçoit en texte brut `Zanryo: notification test requested explicitly from your private Hub space.` ; Discord reçoit un embed « Test de notification Zanryo Hub » (barre latérale rose Zanryo, `#B06880` ; Discord impose cette barre sur tout embed), publié sous le nom `Zanryo - Hub`, avec la bannière Zanryo jointe au message (multipart) et sans mention. L'avatar n'est pas défini par le Hub : il reste celui du webhook. Les alertes automatiques restent en texte brut. Le message ne contient ni mesure, ni seuil, ni nom de source, ni secret. Une réponse `200 OK` signifie que le fournisseur a accepté la requête, pas que l'utilisateur final a vu le message :

```json
{"destination":"discord","status":"sent"}
```

Le test n'altère aucun état de transition d'alerte automatique et ne fait l'objet d'aucun nouvel essai automatique après échec. La limite de fréquence persistante est de 60 secondes par espace et par canal (`discord` ou `telegram`) ; un échec compte également. Les envois automatiques et les tests partagent le cooldown fournisseur `429`, indexé par espace et empreinte de destination. Une modification de destination dispose donc de son propre cooldown fournisseur.

## Réponses et erreurs de POST test

Les réponses sont `Cache-Control: no-store`. Les erreurs sont du texte brut générique, sans URL, identifiant de chat, token ni corps reçu du fournisseur.

| Statut | Corps exact | Signification |
| --- | --- | --- |
| `200` | `{"destination":"discord","status":"sent"}` (ou `telegram`) | Le fournisseur a accepté la requête de test. |
| `400` | `invalid alert test` | JSON, corps ou valeur `destination` invalide ; champs inconnus ou répétés refusés. |
| `401` | `unauthorized` | Clé absente, invalide ou révoquée. |
| `409` | `alert destination not configured` | La destination choisie n'est pas configurée effectivement pour cet espace. |
| `429` | `alert test rate limited` et en-tête `Retry-After` | Le cooldown de 60 secondes ou un cooldown fournisseur empêche l'envoi ; attendre la durée indiquée. `Retry-After` est en secondes. |
| `500` | `alert settings unavailable` | Réglages chiffrés ou stockage indisponibles. |
| `502` | `alert delivery not confirmed` | Refus du fournisseur, délai dépassé, réponse invalide ou acceptation non confirmée. En cas de délai dépassé, le fournisseur peut avoir reçu le message avant la coupure. Aucun retry automatique du test. |

Le client ne doit jamais réessayer automatiquement un POST de test, y compris après `502` ou un timeout de transport : le fournisseur peut avoir reçu le message. Après `429`, l'utilisateur peut relancer l'action après avoir attendu au moins la valeur `Retry-After`. Les erreurs ne reproduisent jamais le corps de réponse du fournisseur.

## Validation des destinations et transport

- **Discord** : URL de 1 à 2048 octets, strictement de la forme `https://discord.com/api/webhooks/<id>/<token>`. L'ID contient de 1 à 32 chiffres ASCII ; le token de 1 à 256 caractères parmi `[A-Za-z0-9_-]`. Pas de port, de paramètres de requête, de fragment, d'informations utilisateur ou de segments encodés. Le Hub n'accepte pas une URL fournie à l'endpoint de test ; cette validation concerne les réglages enregistrés.
- **Telegram** : token total d'au plus 256 caractères, de forme `<id>:<token>` ; l'ID contient de 1 à 32 chiffres ASCII et le token de 1 à 256 caractères parmi `[A-Za-z0-9_-]`. `chat_id` est soit un entier décimal signé non nul d'au plus 20 chiffres (signe `-` facultatif, non compté), soit `@username` dont le nom contient de 1 à 64 caractères ASCII parmi lettres, chiffres et `_`. Le Hub construit lui-même l'URL `https://api.telegram.org/bot<TOKEN>/sendMessage` ; elle n'est pas renvoyée au client.
- Les requêtes sortantes utilisent le timeout Hub (`HUB_TIMEOUT`, 20 secondes par défaut, réglable de 1 à 60 secondes) et refusent les redirections. Le corps de réponse fournisseur est limité à 64 Kio. Pour Discord, le Hub demande une réponse avec `wait=true`, transmet `allowed_mentions` avec `parse` vide et exige un JSON dont l'`id` est numérique ([Execute Webhook](https://docs.discord.com/developers/resources/webhook#execute-webhook)). Pour Telegram, le Hub exige un JSON valide avec `ok: true`; il lit `parameters.retry_after` lorsqu'une réponse indique un rate limit et applique le cooldown fournisseur ([Making requests](https://core.telegram.org/bots/api#making-requests), [ResponseParameters](https://core.telegram.org/bots/api#responseparameters)).

Le Hub ne journalise ni les secrets ni les réponses brutes des fournisseurs. Éviter aussi de journaliser les corps PATCH ou les variables d'environnement. Utiliser HTTPS entre client et Hub, et protéger les journaux de tout proxy.

## Stockage et migration

La limite des tests (60 secondes) est stockée de manière persistante par espace et canal (`discord` ou `telegram`). Le cooldown fournisseur après un `429` est partagé par les tests et les alertes automatiques, et stocké par espace et empreinte de destination. La migration vers le schéma V6 ajoute les données de limitation sans remplacer les réglages existants. Elle est additive et conserve les clés, l'historique, les états d'alerte et les réglages AES-GCM existants. Faire une sauvegarde cohérente de la base et sauvegarder séparément le fichier de clé d'alertes avant une mise à jour ; protéger les deux sauvegardes. Une ancienne version du Hub refuse d'ouvrir une base V6.

Les messages d'alertes automatiques distinguent l'origine (`hub` ou `client`) et incluent fournisseur, ID source, compartiment, fenêtre, pourcentage utilisé et seuil (pour l'alerte critique). Ils n'incluent pas le libellé de la source. Le message de test n'inclut aucune donnée d'observation.

Lorsqu'une intégration Desktop sera ajoutée, un Hub antérieur qui ne connaît pas cette route peut répondre `404` ou `405` ; afficher alors la fonctionnalité comme indisponible. Ne pas remplacer cet appel par `POST /v1/observations` ni par un déclenchement d'alerte réelle. Cette route de test n'ajoute pour l'instant aucune commande IPC.
