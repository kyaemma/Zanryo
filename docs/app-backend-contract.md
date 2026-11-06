# Zanryo Desktop — contrat backend V1

Extension multi-fournisseurs : voir [contrats, configuration, compatibilité et preuves](multi-providers.md). Les sources anciennes restent Codex ; les nouvelles peuvent être Claude, Antigravity ou Grok. Les durées de fenêtre peuvent être inconnues.

L’interface Svelte V1 consomme ce contrat et reste remplaçable. Le contrat public est `app/src/lib/backend.ts` ;
collecteur, persistance et planificateur résident dans `app/src-tauri/src/`.
Le Hub Go expose son propre contrat HTTP ; les fonctions et commandes Desktop disponibles sont précisées ci-dessous.

## Utilisation depuis Svelte

```ts
import { backend } from '$lib/backend';
let snapshot = await backend.snapshot();
const unlisten = await backend.onChange(async () => {
  snapshot = await backend.snapshot();
});
snapshot = await backend.refresh(snapshot.sources[0].source.id);
// Au démontage du composant : unlisten().
```

`zanryo:changed` ne porte aucun secret ni mesure : il invite à relire le snapshot.
Un rechargement UI toutes les 30 s actualise les âges, sans déclencher de collecte.
Garder les formulaires en cours séparés du snapshot. Aucun fetch fournisseur/Hub
depuis la WebView. Arguments IPC en camelCase (`sourceId`), objets en snake_case,
dates RFC3339 UTC. Les rejets sont des chaînes françaises assainies.

| Méthode TS | Commande Tauri | Effet |
| --- | --- | --- |
| `snapshot()` | `get_snapshot` | Réglages, sources, fraîcheur, compteurs et cache distant |
| `saveConfig(config)` | `save_config` | Valide/remplace les réglages ; conserve les mesures des sources retenues |
| `refresh(sourceId)` | `refresh_source` | Collecte immédiate ; erreur fournisseur dans `SourceView.error` |
| `renameSource(sourceId, label)` | `rename_source` | Renomme une source locale (libellé 1–120 octets, sans doublon insensible à la casse) ; identité, historique et réglages de collecte intacts |
| `setHubAlias(sourceId, label \| null)` | `set_hub_alias` | Alias d’affichage local d’une source du Hub ; `null` rétablit le libellé du Hub |
| `localHistory(sourceId)` | `get_local_history` | Lecture seule : mesures conservées de la source, rattachées par identité vérifiée (jamais par libellé), triées par date |
| `hubHistory(sourceId)` | `get_hub_history` | Lecture seule : `GET /v1/history?limit=500&source=…` avec la clé native ; 500 fenêtres au plus, sans pagination |
| `setCloseToTray(enabled)` | `set_close_to_tray` | Fermer la fenêtre masque l’application (`true`) ou la quitte (`false`) |
| `confirmCloseToTray()` | `confirm_close_to_tray` | Après l’information unique : la mémorise puis masque la fenêtre |
| `quitApp()` / `showMain()` | `quit_app` / `show_main` | Quitter pour de bon (collectes annulées) / ré-afficher la fenêtre principale |
| `hideTray()` / `trayReady()` / `trayResize(h)` | `hide_tray` / `tray_ready` / `tray_resize` | Réservées à la mini-fenêtre |
| `setHubKey(key, remember)` | `set_hub_key` | Remplace/retire la clé, jamais renvoyée |
| `testHub()` | `test_hub` | GET sources/latest authentifiés, puis sync autorisée des observations dues |
| `clearPending()` | `clear_pending` | Abandonne les envois, conserve l’historique |
| `exportConfig()` | `export_config` | JSON portable de configuration V1 uniquement |
| `previewImport(text)` | `preview_import` | Validation sans effet, configuration à confirmer |
| `importConfig(text, confirmed)` | `import_config` | Remplacement explicite, `confirmed: true` obligatoire |

Après rejet, relire le snapshot. `refresh` peut réussir comme commande tout en
signalant un échec de collecte sur la source. Les interfaces TS documentent tous
les champs ; les commandes mutantes renvoient un `Snapshot` cohérent.

## Noms d’affichage

Un renommage local ne modifie que `Source.label` : il ne marque pas la mesure comme à revérifier et
ne touche ni l’identité, ni l’historique, ni la file Hub (les observations déjà en file gardent leur
libellé). Le Hub n’expose aucune route de renommage : un **alias** est donc conservé dans le JSON de
l’App (`hub_aliases`) sous la clé `(destination Hub, identifiant de source Hub)`. La destination est
une empreinte HMAC (sel d’installation) de l’URL et de la clé du Hub, qui ne sont jamais persistées en
clair ; une autre URL ou une autre clé donne un autre espace, sans alias. `Snapshot.hub_aliases` ne
liste que les alias de la destination courante. Le libellé d’origine du Hub reste dans
`remote.sources[].label` ; l’import de configuration oublie les alias.

## Historique et statistiques

`History { points, limit, truncated, fetched_at }` : chaque point est une fenêtre à un instant
(`source`, `account?`, `provider`, `origin`, `kind`, `bucket`, `window`, `window_minutes`, `used` en %,
`resets_at?`, `collected_at`), du plus ancien au plus récent. L’App ne stocke rien de plus : l’historique
local est celui de `zanryo-v1.json` (30 jours, 1 000 observations) et n’est jamais réécrit par ces
lectures. Pour le Hub, `/v1/history` plafonne à 500 *fenêtres* par requête et sans pagination ; une
source à trois fenêtres couvre donc environ 167 collectes. `truncated` est vrai quand ce plafond est
atteint : l’interface n’annonce alors aucune période complète. Une valeur hors de 0–100 refuse toute la
réponse. Les trous de collecte, les échéances de réinitialisation et les mesures anciennes se déduisent
des horodatages réels côté interface ; rien n’est interpolé et les comptes (`account`) restent des
séries distinctes, sans cumul ni comparaison.

## Sources, collecte et identité

`Source.id` est un ID local stable créé par l’UI ; 32 sources maximum.
`binary: ""` active la découverte ; `codex_home: null` réutilise le profil machine.
Un profil personnalisé doit être absolu et déjà authentifié.

`identity` et `Observation.source_id` sont le HMAC compte + workspace avec un sel
d’installation aléatoire. Aucune adresse e-mail ou identité brute n’est persistée.
Deux sources du même compte/workspace sont refusées comme doublons. Un changement
de compte exige une nouvelle source, sans réattribuer l’ancienne mesure.

`freshness` : `missing`, `fresh`, `stale`. Échec, changement des réglages de source,
désactivation, reset passé depuis la mesure d’une fenêtre ou ancienneté de deux
intervalles rendent la dernière mesure périmée.
Son pourcentage reste conservé. Aucune valeur manquante n’est transformée en zéro ;
les fenêtres sans durée/pourcentage exploitable sont omises. Un reset absent reste
absent. Chaque nouvelle observation remplace toutes les fenêtres courantes.

Rust examine les échéances toutes les 5 s, collecte au démarrage si nécessaire,
puis toutes les 15 min par défaut (5–1440). Timeout 20 s (1–60). Verrou par source,
résultats tardifs ignorés après modification/import. Une seule instance Tauri écrit
les données. Réduire ou masquer la fenêtre conserve la collecte ; quitter annule les
requêtes et termine les enfants app-server. Fermer la fenêtre masque l’application dans la zone de
notification quand l’icône existe réellement, sinon elle quitte (voir « Zone de notification »).

RPC autorisés : `initialize` avec capacité expérimentale, `initialized`,
`account/read` (`refreshToken: false`), `account/rateLimits/read`, `account/read`.
Une lecture supplémentaire vérifie `accountId` si fourni avec les quotas.
Jamais de `thread/start`, `turn/start`, login ou lecture directe des tokens.
La CLI reste responsable de sa session et de son renouvellement éventuel.

`workspaceRouting.chatgptAccountId`, expérimental, est isolé dans `codex::identity`.
Son absence refuse l’attribution. `rateLimitsByLimitId` fait autorité même vide ;
fallback historique seulement pour le bucket Codex non ambigu. Réponses RPC et
stderr ne sont pas journalisés. Protocole constaté avec CLI `0.165.0-alpha.1.2`,
par génération locale des types.

Windows : découverte `codex.exe` dans PATH puis `%LOCALAPPDATA%/OpenAI/Codex/bin/*`.
Les shims `.cmd/.bat/.ps1` sont refusés avec instruction de choisir le vrai binaire.
Chemins avec espaces passés sans shell. Linux : PATH ou binaire personnalisé.

## Zone de notification et fermeture

Windows : icône de zone de notification (`tray-icon`), clic gauche = mini-fenêtre, clic droit = menu
« Ouvrir Zanryo » / « Quitter Zanryo ». Linux : seul le menu natif est créé (un clic ouvre le menu) ; les
événements de clic sur l’icône ne sont pas livrés de façon équivalente et aucune mini-fenêtre n’y est
promise. Aucun test Linux n’a été exécuté.

La mini-fenêtre (`tray`, route `/tray`, créée à la première ouverture puis réutilisée) est une seconde
WebView qui lit `get_snapshot` : pas de seconde boucle de collecte, pas de clé ni de secret. Sa capability
(`capabilities/tray.json`) n’accorde que l’écoute d’événements et six commandes (`get_snapshot`,
`tray_ready`, `tray_resize`, `hide_tray`, `show_main`, `quit_app`) ; `build.rs` déclare chaque commande,
ce qui les transforme en permissions `allow-…` (un test garde `build.rs`, `lib.rs` et les capabilities
alignés). Placement : rectangle de l’icône (pixels physiques) + zone de travail du moniteur sous l’icône ;
la fenêtre s’ouvre à l’opposé de la barre des tâches, centrée sur l’icône et bornée à la zone de travail
(DPI et multi-écrans gérés). Elle se masque à la perte du focus ou sur Échap ; le clic d’icône qui a
provoqué la perte de focus ne la rouvre pas.

Fermer la fenêtre principale : `HideWithNotice` la première fois (dialogue d’information, une seule
fois), puis `HideSilently` ; **jamais** de masquage sans icône opérationnelle (`tray_available` n’est vrai
qu’après création réussie de l’icône). Préférence `ui.close_to_tray` dans le JSON (défaut : Windows oui,
autres non), champs `ui` et `hub_aliases` omis tant qu’ils sont vides pour qu’un fichier qui ne les a
jamais utilisés reste lisible par une version antérieure. Quitter passe par la sortie gracieuse
existante (annulation des requêtes, fin des enfants app-server, écriture atomique achevée). Instance
unique : relancer l’application ré-affiche la fenêtre principale, même masquée.

## Persistance et secrets

Fichier versionné `app_data_dir()/zanryo-v1.json` : Windows
`%APPDATA%/fr.kyaemma.zanryo/`, Linux `$XDG_DATA_HOME/fr.kyaemma.zanryo/`
(défaut `~/.local/share/fr.kyaemma.zanryo/`). Configuration, dernières mesures,
historique 30 jours/1 000 observations et file Hub de 100 éléments maximum.
Écriture temporaire dans le même répertoire, fsync puis remplacement atomique.
JSON/version/taille invalides : original conservé et application en lecture seule ;
sauvegarder/réparer le fichier puis relancer. Un ancien quota reste lisible et périmé.

Clé Hub via `keyring` : Gestionnaire d’informations d’identification Windows ;
keyring noyau Linux, dont la durée dépend de la session (persistance après
logout/reboot non garantie). Le JSON ne contient qu’une référence aléatoire de
coffre. Une clé temporaire en mémoire est un choix explicite. Échec du coffre :
message visible et aucun repli en clair. Les chaînes natives de clé sont effacées
à leur libération ; le profil OS doit rester protégé.

URL/clé modifiée : file et cache de l’ancien espace retirés, historique local
conservé. Les slots aléatoires empêchent la réutilisation d’une ancienne clé après
crash. Un ancien slot dont la suppression échoue n’est plus référencé et produit
un avertissement. Aucun secret fournisseur n’est transmis au Hub.

Export : version, sources, libellés, intervalle, timeout, réglages/URL Hub uniquement.
Sans clé, alias d’identité, historique ou référence de coffre. JSON affichable et
téléchargeable manuellement. Import : validation stricte, aperçu et confirmation,
puis remplacement ; caches/historique/file retirés, clé oubliée, sources et Hub
désactivés. Les sources exigent une réactivation volontaire.
Adapter les chemins au nouveau système. Champs inconnus `key`/`token` rejetés.

## Hub facultatif et reprise

GET `/v1/sources`, GET `/v1/latest`, POST `/v1/observations` selon les types Go
locaux. `Observation` correspond exactement au POST : `id`, `source_id`, `label`,
`provider`, `observed_at`, `windows`. ID créé une fois, source pseudonyme stable,
libellé/corps immuables dans la file même après renommage. Le Hub marque l’origine
`client` et la provenance `client-reported; not verified by hub`.

Clé `zry_…`, HTTPS pour Internet et certificats vérifiés. HTTP exige un consentement
explicite et localhost/IP privée ou link-local ; autres noms LAN en HTTPS.
URL d’origine sans chemin, userinfo, query ou fragment. Aucun proxy d’environnement
ni redirection suivie. Le test de connexion lit les données authentifiées, pas health.

Cache distant distinct, non persisté ; le `stale` du Hub est conservé et un reset
passé depuis la collecte rend aussi la fenêtre périmée. Erreur de
lecture, désactivation ou ancienneté rendent aussi le cache périmé. Consultation
en arrière-plan au plus une fois/minute ; test manuel possible. Seules les futures
collectes avec connexion + sync + clé sont mises en file. Pas de replay de tout
l’historique ni de synchronisation des réglages/secrets.

Retries persistants : mêmes IDs/corps, attente 60/120/240/480/900 s, puis 900 s
entre les tentatives incertaines, dix observations dues par cycle. 401/409/autres
4xx (sauf 408 et 429 temporaires) et redirections bloquent l’élément. Échec temporaire de lecture : attente de
60 s sans consommer de tentative POST ; refus permanent bloqué. Conflit visible
sans boucle infinie ; abandon manuel de la file
possible. File pleine : nouvelle mesure conservée uniquement localement avec
erreur visible, anciens reçus incertains conservés.

## Expérience Desktop : historique, diagnostics et activité

La page Statistiques reste l'unique historique. Chaque série sépare source, compte pseudonyme, type, compartiment, fenêtre et durée. Le backend refuse un historique Hub qui renvoie une autre source que celle demandée. Clic ou Entrée/Espace sur un point choisit un relevé de départ ; la comparaison avec le dernier relevé visible donne un écart en **points de quota utilisé**, jamais une consommation cumulée. Les trous et les baisses/échéances sont signalés ; aucune aire ni connexion continue ne traverse ces ruptures. Les flèches, Début/Fin, filtres de période et tableau accessible restent disponibles. Une série historique ancienne ne reçoit pas le statut frais d'un autre compte actuel.

Les erreurs de collecte sont regroupées par source. Les codes connus deviennent des explications ciblées ; une erreur inconnue reste « collecte non aboutie », sans diagnostic inventé. Le détail propose un code sûr sélectionnable, jamais un texte distant arbitraire susceptible de contenir un secret. Un échec conserve la dernière mesure datée et marque les jauges anciennes. Le quota réellement épuisé exige une valeur fraîche exactement égale à 100 %. Hub inaccessible et collecte échouée restent deux états distincts.

Le tray réutilise les snapshots : fenêtres fraîches d'abord, puis pourcentage utilisé décroissant, puis durée. La fenêtre la plus contrainte peut être hebdomadaire ; son échéance est visible, ou explicitement inconnue. Les données anciennes ne deviennent pas des quotas actuels. Aucun nouveau collecteur, timer critique ou droit IPC dans la fenêtre tray ; comportement natif Windows et menu Linux conservés.

**Activité** (`Ctrl+7`, raccourcis précédents conservés) sépare Cet ordinateur et Votre Hub. Filtrage par source et catégorie ; une entrée montre date réelle, source, compte pseudonyme et fenêtre si pertinents. La vue expose suivi partiel, vide, ancien Hub ou erreur de lecture ; elle ne fabrique pas d'événements à partir du polling ni de l'historique.

| Méthode TypeScript | Commande Tauri | Résultat |
| --- | --- | --- |
| `localActivity()` | `get_local_activity` | Journal local borné |
| `hubActivity()` | `get_hub_activity` | Journal de l'espace Hub courant, capacité `activity_supported` requise |

`Activity` contient `started_at` (UTC ou null), `events` et côté Rust un verrou interne `failed`. `ActivityEvent` contient `id`, `source_id`, `account`, `at`, `kind`, `bucket`, `window`, `minutes`, `used`, `threshold`. Types d'événements : `threshold`, `exhausted`, `recovery`, `collection_failed`, `collection_restored`. Les champs de quota sont null pour la collecte. Voir le [contrat Hub](hub-notifications-api.md#règles-par-source-et-chronologie-schéma-v8).

Localement, `Data.activity` est un champ V1 optionnel omis avant le début du suivi. Le moteur Rust l'écrit dans le même JSON atomique que la collecte, indépendamment de la WebView et des destinations. Rétention 30 jours / 500 événements. Les échecs répétitifs sont regroupés jusqu'à la réussite suivante ; les comptes et durées ne sont pas comparés entre eux. Une source muette continue son journal. Les événements ne prouvent aucun envoi ; une première observation déjà haute peut annoncer un seuil/épuisement, sans prétendre dater un franchissement non observé. Pas de reconstitution des heures où le PC était arrêté.

L'import de configuration vide le journal et les préférences de notifications ; ces données ne sont pas exportées. Les anciens fichiers V1 restent lisibles, sans migration destructive. Un ancien binaire avec `deny_unknown_fields` ne peut pas relire les nouveaux champs une fois persistés : sauvegarde requise avant retour de version. Le changement d'URL/clé invalide les lectures Hub en cours, l'historique et la chronologie du contexte précédent.

Les nouveaux champs optionnels d'`HubAlertSettings` sont `discord_format: "text" | "image"`, `source_rules_supported` et `activity_supported`. `HubAlertPatch` accepte désormais `discord_format` lorsqu'il est supporté ; un PATCH sans ce champ conserve le format. Les règles par source et leur IPC sont détaillés dans [Notifications Desktop](desktop-notifications.md#format-discord-et-règles-par-source).

## Validation et limites d'environnement

Collecteur Codex uniquement ; notifications Discord/Telegram depuis le moteur Rust local ou le Hub, sans toasts système. Voir le [contrat Notifications Desktop](desktop-notifications.md). Le backend expose aussi les alertes Hub et le Device Code ci-dessous. UI : ajout, renommage et activation
des sources ; autres changements via `saveConfig` ou import confirmé. Aucun
multi-compte promis sans identités réellement vérifiables.

`cargo test --manifest-path app/src-tauri/Cargo.toml` : tests déterministes, mini
app-server synthétique compilé avec rustc dans un répertoire temporaire, serveur
HTTP factice et aucun accès au coffre utilisateur. Les exécutables de tests Windows
embarquent Common Controls v6 pour Wry. Smoke Codex réel opt-in :

```powershell
cargo test --manifest-path app/src-tauri/Cargo.toml --test backend codex::tests::live_read_only -- --ignored --exact --nocapture
```

PASS-APP-001 : lecture réelle Codex et démarrage Windows validés. Hub simulé local
uniquement ; aucun VPS réel ni Linux exécuté. Le rapport local détaille les contrôles.

Références : [Codex app-server](https://learn.chatgpt.com/docs/app-server),
[instance Tauri unique](https://v2.tauri.app/plugin/single-instance/),
[Common Controls Windows](https://learn.microsoft.com/en-us/windows/win32/controls/common-control-versions).

## Sources Codex et alertes gérées par le Hub

Les appels suivants exigent un Hub activé et sa clé déjà configurée. Ils utilisent le client Rust existant et renvoient une erreur française assainie si la requête échoue. La création n'ajoute aucune source locale : `origin: hub` apparaît dans `snapshot.remote` après `backend.testHub()`, qui rafraîchit aussi les quotas et peut synchroniser la file existante. Il n'existe pas de suppression distante.

| Méthode TypeScript (commande Tauri) | Résultat |
| --- | --- |
| `createHubCodexSource(id, label)` (`create_hub_codex_source`) | `HubCodexSource` : `id`, `label`, `provider: codex`, `origin: hub` |
| `getHubCodexSource(id)` (`get_hub_codex_source`) | même objet avec `login: HubLoginState` |
| `startHubCodexLogin(id)` (`start_hub_codex_login`) | `HubLoginState`, normalement `starting` ; POST sans corps |
| `getHubCodexLogin(id)` (`get_hub_codex_login`) | état courant |
| `cancelHubCodexLogin(id)` (`cancel_hub_codex_login`) | état après demande d'annulation ; 409 si impossible |
| `getHubAlertSettings()` (`get_hub_alert_settings`) | `HubAlertSettings` |
| `patchHubAlertSettings(patch)` (`patch_hub_alert_settings`) | réglages non sensibles après modification |
| `testHubAlert(channel)` (`test_hub_alert`) | `Delivery` : test explicite unique, sans retry ni fallback |

L'ID contient 1 à 64 caractères ASCII alphanumériques, point, tiret ou souligné ; `.` et `..` sont interdits. Libellé : 1 à 120 octets, sans caractères de contrôle ni espaces aux extrémités. Les états Device Code sont `idle`, `starting`, `pending`, `cancelling`, `cancelled`, `finalizing`, `succeeded`, `expired`, `failed`. `idle` après redémarrage signifie absence de tentative courante, pas déconnexion. En `pending`, `verification_url`, `user_code` et `expires_at` sont disponibles ; ils sont temporaires, à afficher sans journalisation ni persistance. L'utilisatrice approuve elle-même dans son navigateur. Sonder uniquement pendant l'écran d'autorisation, à cadence raisonnable, sans relancer automatiquement le démarrage ; un 429 impose d'attendre. Un 409 peut signaler une tentative active ou une finalisation déjà engagée. 401 indique une clé invalide ou révoquée, 404 une source absente ; délais, 429 et 5xx peuvent être temporaires.

`HubAlertSettings` contient `source` (`none`, `environment`, `space`), `threshold` et les booléens `discord_configured`, `telegram_configured`. Les secrets existants ne sont jamais renvoyés. `HubAlertPatch` accepte `threshold` (> 0 et ≤ 100), `discord_webhook?: string | null` et `telegram?: {token: string; chat_id: string} | null` : champ absent inchangé, `null` désactive, remplacement Telegram avec les deux champs. Le premier PATCH crée une configuration d'espace qui remplace les réglages d'environnement effectifs. Ne pas conserver les valeurs saisies ni les inclure dans les journaux ou exports.

`backend.testHubAlert(channel)` utilise `POST /v1/alert-settings/test` et envoie un message fixe à une seule destination configurée, uniquement sur clic explicite. Un `404`/`405` d'un ancien Hub devient « fonctionnalité indisponible », sans fallback vers des observations ou une alerte réelle. Aucun retry automatique ; `429` respecte `Retry-After`. Voir la [référence HTTP des notifications Hub](hub-notifications-api.md) pour les statuts, limites et règles exactes. Les cinq nouvelles commandes de notifications et `Snapshot.notifications` sont détaillés dans le [contrat Desktop](desktop-notifications.md#contrat-ipc).

Exemple minimal (gérer les erreurs et nettoyer les valeurs temporaires à la fermeture de l'écran) :

```ts
const source = await backend.createHubCodexSource('codex-bureau', 'Codex bureau');
await backend.startHubCodexLogin(source.id);
const login = await backend.getHubCodexLogin(source.id);
if (login.state === 'pending') {
  // Afficher login.verification_url, login.user_code et login.expires_at.
}
await backend.patchHubAlertSettings({ threshold: 85, discord_webhook: null });
const snapshot = await backend.testHub();
```
