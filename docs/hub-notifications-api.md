# Notifications Hub

Ce document décrit les réglages et l'envoi de notifications par le Hub. Les routes exigent la clé Bearer de l'espace ; une clé ne permet d'accéder qu'à son propre espace. Desktop expose la lecture, la modification et le test explicite des destinations ; voir le [contrat des notifications Desktop](desktop-notifications.md).

Les notifications automatiques déjà configurées continuent d'être gérées par le Hub. Un appel explicite à l'endpoint de test déclenche un vrai envoi au fournisseur. Seule une action explicite de l'utilisateur doit le déclencher : ni l'affichage/lecture des réglages, ni un PATCH, un import, ni une interrogation périodique ne doit appeler cette route.

## Lire et modifier les réglages

`GET /v1/alert-settings` reste disponible et renvoie uniquement l'état non sensible, par exemple :

```json
{"source":"space","threshold":80,"discord_configured":true,"telegram_configured":false,"discord_format":"text"}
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

`threshold` doit être strictement supérieur à 0 et au plus égal à 100. `discord_webhook` accepte une URL HTTPS Discord de la forme décrite dans [Validation des destinations](#validation-des-destinations-et-transport). `telegram` exige ensemble `token` et `chat_id`. Un champ absent reste inchangé ; `{"discord_webhook":null}` ou `{"telegram":null}` désactive cette destination ; pour remplacer Telegram, fournir les deux valeurs. Les champs inconnus et les doublons sont refusés. Un PATCH ne déclenche aucun envoi de test.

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

Le texte de test est fixe. Telegram reçoit en texte brut `Zanryo: notification test requested explicitly from your private Hub space.` ; Discord reçoit un embed « Test de notification Zanryo Hub » (barre latérale rose Zanryo, `#B06880` ; Discord impose cette barre sur tout embed), publié sous le nom `Zanryo`, avec la bannière Zanryo jointe au message (multipart) et sans mention. Comme les alertes automatiques (texte ou image) et celles de Desktop, il porte le nom `Zanryo` et le logo Zanryo (`avatar_url` vers `branding/discord/zanryo-avatar.png` sur GitHub, récupéré par Discord, jamais par le Hub), quel que soit le nom donné au webhook. Le format des alertes automatiques Discord peut être `text` ou `image` ; il ne modifie jamais ce test fixe. Le message ne contient ni mesure, ni seuil, ni nom de source, ni secret. Une réponse `200 OK` signifie que le fournisseur a accepté la requête, pas que l'utilisateur final a vu le message :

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

La limite des tests (60 secondes) est stockée de manière persistante par espace et canal (`discord` ou `telegram`). Le cooldown fournisseur après un `429` est partagé par les tests et les alertes automatiques, et stocké par espace et empreinte de destination. La migration vers le schéma V6 ajoute les données de limitation sans remplacer les réglages existants. Elle est additive et conserve les clés, l'historique, les états d'alerte et les réglages AES-GCM existants. Faire une sauvegarde cohérente de la base et sauvegarder séparément le fichier de clé d'alertes avant une mise à jour ; protéger les deux sauvegardes. La migration V7 ajoute le verrou d’épuisement décrit ci-dessous. Une ancienne version du Hub refuse d’ouvrir une base V7.

Les messages d'alertes automatiques distinguent l'origine (`hub` ou `client`) et incluent fournisseur, ID source, compartiment, fenêtre, pourcentage utilisé et seuil (pour l'alerte critique). Ils incluent aussi le libellé validé de la source s'il est disponible, le restant et le reset connu (sinon son absence). Le message de test n'inclut aucune donnée d'observation.

Un Hub antérieur qui ne connaît pas cette route peut répondre `404` ou `405` ; Desktop affiche alors le test comme indisponible. Il ne remplace jamais cet appel par `POST /v1/observations` ni par un déclenchement d'alerte réelle. La commande IPC `test_hub_alert`, exposée par `backend.testHubAlert(channel)`, n'est appelée que par une action explicite de test et ne fait aucun nouvel essai automatique.

## Format automatique Discord et événements de quota

`discord_format` est un champ GET/PATCH par espace : `text` (défaut rétrocompatible) ou `image` (Accord 1200 × 640). Il est stocké avec les autres réglages AES-GCM. Une absence de champ PATCH conserve le choix ; `null`, une chaîne vide ou une autre valeur sont refusés. Exemple d'activation sans modifier Desktop : `PATCH /v1/alert-settings`, authentification Bearer habituelle, corps `{"discord_format":"image"}`. Aucun envoi n'est déclenché par cette modification. Un ancien Hub peut répondre `400` à ce champ : ne pas réessayer en boucle.

L'ancien Desktop lit `AlertSettings` via Serde sans `deny_unknown_fields` : il ignore `discord_format` dans le GET. Ses PATCH sont partiels et ne l'effacent pas. Le Desktop actuel propose ce choix après détection du champ dans le GET ; les PATCH des autres réglages restent partiels.

Le moteur décide l'événement avant sa présentation, pour **Discord et Telegram** :

- Passage vers `used >= threshold` : seuil atteint/franchi.
- `used == 100` à la précision réelle validée : événement distinct d'épuisement, même si le seuil a été envoyé auparavant. `99.99` n'est pas un épuisement. Premier relevé à 100 %, ou seuil réglé à 100 % : un seul événement d'épuisement.
- Retour frais sous le seuil : message de récupération en texte, réarme seuil et épuisement. Une baisse de 100 à 91 avec seuil 80 ne réarme pas l'épuisement.
- Une nouvelle période haute exige une mesure fraîche dont la date a dépassé l'ancien reset, un nouveau reset futur et un avancement d'au moins la moitié de la fenêtre connue, supérieur à la tolérance d'arrondi (2 minutes pour les fenêtres habituelles). L'ancre reste fixe entre seuil et épuisement. Sans durée/reset connus, seul un retour sous le seuil réarme. Cette règle conservatrice peut retarder la réannonce si le fournisseur modifie fortement la durée de sa fenêtre sans baisse observée ; un timestamp légèrement glissant ne suffit pas.
- Une observation dépassée, périmée, en échec ou dont le reset est expiré n'annonce ni événement ni nouvelle période. Les identités métrique/espace/destination, cooldowns et verrou d'envoi existants restent en place ; un changement de format ne réarme rien.

SQLite V7 ajoute uniquement `alerts.exhausted`. Pour un ancien état haut, la migration consulte la dernière mesure : à 100 % (ou sans historique disponible), elle considère l'épuisement déjà couvert pour éviter une annonce rétroactive. Un ancien état haut à 91 % pourra annoncer un futur 100 %. Les réservations, tentatives, tests de destination et réglages chiffrés sont conservés. Sauvegarder base **et** clé d'alertes avant migration ; pas de rétrogradation automatique.

## Règles par source et chronologie (schéma V8)

Le GET `/v1/alert-settings` ajoute deux booléens de capacité : `source_rules_supported: true` et `activity_supported: true`. Les anciens clients ignorent ces champs ; un nouveau Desktop n'utilise pas ces fonctions en leur absence. Ces capacités ne sont pas des champs PATCH.

Toutes les routes suivantes utilisent l'authentification Bearer de l'espace existante et les réponses `no-store` :

| Route | Corps / résultat |
| --- | --- |
| `GET /v1/source-alert-rules` | Tableau de `{source_id, enabled, threshold}` |
| `PUT /v1/source-alert-rules/{source}` | Objet exact avec ces trois champs ; renvoie le tableau confirmé |
| `DELETE /v1/source-alert-rules/{source}` | Supprime la surcharge, rétablit le seuil global ; renvoie le tableau |
| `GET /v1/activity` | `{started_at: timestamp UTC ou null, events: [...]}` |

Les règles exigent une source existante dans l'espace actif (`404` sinon, y compris source d'un autre espace). Le seuil doit être > 0 et ≤ 100 ; `enabled` est un booléen non nul ; l'ID du corps doit correspondre au chemin. PUT est borné à 1 Kio, rejette JSON invalide, doublons et champs inconnus (`400`). Une erreur de stockage répond `500` sans détail sensible. Sans règle : comportement global identique. `enabled: false` coupe les envois automatiques de cette source. Tous ses comptes/compartiments/fenêtres gardent leurs états distincts existants.

Un changement effectif de seuil, d'héritage ou d'activation recale la base connue dans la même transaction que la règle, sans envoi. Le PATCH du seuil global ne concerne que les sources sans règle explicite. Exemple : 90 % connus, seuil 80 → 95 : le prochain relevé stable à 90 % n'annonce aucune récupération ; une hausse réelle à 96 % franchit le nouveau seuil. Le passage inverse ne fabrique pas non plus un franchissement. Une réactivation prend en compte les mesures connues pendant la période muette, y compris lorsqu'aucun état d'envoi n'existait.

Les réservations, événements en attente, tentatives, cooldowns et ancres de reset ne sont pas effacés. Un envoi incertain encore applicable conserve son retry, même si le seuil change sans déplacer la mesure de part et d'autre du seuil. Une réservation devenue sans objet reste conservée jusqu'à sa réévaluation habituelle après l'attente. Le verrou d'épuisement reste actif tant que la base est haute ; une base connue sous le nouveau seuil réarme une future hausse réelle. À 100 %, un changement de règle ne déverrouille donc pas l'épuisement. Lors d'une activation/désactivation, une ancre sans envoi en attente peut avancer vers un reset déjà observé et confirmé par les critères habituels ; un arrondi ne suffit pas. Cela évite de rejouer un cycle constaté pendant la période muette. Une sauvegarde sans changement effectif et un changement de format ne recalent pas les états. Les destinations nouvellement ajoutées conservent leur comportement de premier relevé.

La base utilise la dernière valeur enregistrée de chaque métrique, même devenue ancienne ou appartenant à un compte actuellement absent. Cela ne la rend pas fraîche : aucun envoi ne repose sur une mesure dépassée, une erreur de collecte ou un reset expiré. Une valeur absente/invalide est ignorée, jamais remplacée par zéro. Sans valeur connue, le premier relevé valide conserve le comportement initial. Ce recalage concerne les modifications via l'API ; un changement de `HUB_THRESHOLD` au redémarrage ne passe pas par cette transaction.

V8 ajoute `source_alert_rules` (clé espace/source, suppression en cascade avec la source), `activity_spaces`, `activity_events` (index espace/date/id), `activity_failures` (verrou espace/source). Migration transactionnelle depuis V3–V7, sans toucher aux réglages chiffrés ni aux mesures/alertes. Une ancienne version refuse une base V8 : sauvegarder base et clé avant mise à jour, aucun downgrade automatique. Un renommage conserve la règle. Une source supprimée puis recréée n'hérite pas de la surcharge supprimée.

Chaque événement contient `id`, `source_id`, `account` pseudonyme ou null, `at`, `kind`, `bucket`, `window`, `minutes`, `used`, `threshold` (champs de quota null pour la collecte). `kind` vaut `threshold`, `exhausted`, `recovery`, `collection_failed` ou `collection_restored`. Aucun diagnostic brut, libellé personnel, jeton ou destination n'est stocké dans ces événements. Ils décrivent des observations, jamais une preuve d'envoi.

La collecte/ingestion enregistre la chronologie dans la transaction qui conserve la mesure ; l'échec de collecte est également transactionnel. Les observations dupliquées, historiques ou non fraîches n'ajoutent pas d'événement. L'état précédent correspond au dernier événement de la source et à la même métrique/identité/durée. Les échecs successifs sont regroupés jusqu'à une réussite fraîche. Les sources muettes restent observées. Rétention : 30 jours et 500 événements maximum par espace, purgés lors des écritures ; la lecture masque aussi les éléments expirés. `started_at` indique le début du suivi, pas une promesse d'exhaustivité. Aucun rattrapage de l'historique antérieur à la migration. Seul le Hub peut enregistrer des événements quand Desktop est arrêté.

## Rendu, envoi et repli

En mode image, le Hub prépare Accord avec le provider, le libellé fiable (sinon ID source), la durée de fenêtre, l'utilisé, le seuil, le reset connu et l'événement. Le grand chiffre est le **restant**, jamais l'utilisé. Reset transmis en UTC à la milliseconde (`.dddZ`), précision sous-milliseconde tronquée ; la carte affiche minute/UTC sans inventer une échéance. La description accessible de la galerie inclut l’ID source, sous réserve de la limite de 1 024 unités UTF-16 de Discord.

Un processus Node à la demande lit un JSON stdin ≤ 8 Kio et écrit un PNG stdout ≤ 2 Mio, exactement 1200 × 640 pixels, entièrement décodé par Go. Pas de shell, de chemin ni d'option issu des observations. Délai de rendu 5 secondes, annulation avec le contexte, heap JS 96 Mio (+ jeune génération 8 Mio), assets/polices locaux fixes, environnement enfant sans secrets Hub ni `NODE_OPTIONS`, stderr fournisseur/runtime non journalisé. Le canvas et les entrées sont bornés ; le heap JS n'est pas une limite RSS du code natif resvg. Pour une limite mémoire dure, utiliser la limite du conteneur/service (smoke testé à 384 Mio).

Le renderer runtime n'importe pas Sharp et n'effectue aucune requête réseau. Une demande de glyphe supplémentaire par Satori est refusée, même pour une lettre latine rare absente de la police ; aucun téléchargement de police n'est tenté. Il accepte Claude/Codex, les libellés Latin/ponctuation couverts par les polices embarquées, une décimale au plus comme R2. Une précision supérieure, un provider inconnu, des glyphes hors du jeu pris en charge, une donnée invalide, Node/asset/police absent, une sortie invalide ou un timeout de rendu entraîne **le texte normal avant toute requête webhook**. L'événement métier conserve la précision de mesure et ne dépend pas de ces limites graphiques. Une annulation de la notification elle-même n'envoie rien.

Le Hub crée un message Discord contenant la carte en pièce jointe avec un POST multipart (`wait=true`). Après une création acceptée avec ID de message valide, un PATCH de ce même message active Components V2 et référence la pièce jointe dans une galerie. Les mentions sont désactivées. Un échec du PATCH conserve le message image déjà accepté. Telegram reste en texte.

Le repli texte intervient avant le POST Discord si le rendu échoue. En mode image, le budget de tentative est réservé avant la création. Une création au résultat incertain ne sera pas rejouée. Un 429 confirmé à la création conserve la possibilité de retenter après le cooldown, tandis qu’un 429 à l’édition conserve l’acceptation initiale et le cooldown de destination. En mode texte, la réservation reste de six heures après un résultat incertain, avec trois tentatives au maximum par transition. Les resets arrondis ne remettent pas les compteurs à zéro. Les webhooks ne garantissent pas une livraison exactement une fois.
