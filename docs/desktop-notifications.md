# Notifications Desktop

La vue **Notifications** permet de choisir l’émetteur : **Cet ordinateur** ou **Votre Hub**. Le même panneau Hub est disponible dans Hub › Alertes. Discord Webhook et Telegram sont les deux destinations prises en charge. Aucun plugin de notification, bibliothèque UI ou service supplémentaire n’est requis.

## Cet ordinateur

La veille est désactivée par défaut. Ajouter une destination ne l’active pas et n’envoie rien. Après activation, Rust examine les **nouvelles collectes locales réussies**, sans dépendre de la WebView. La veille continue si la fenêtre est réduite ou masquée dans le tray ; quitter Zanryo, suspendre ou éteindre le PC interrompt la collecte et les envois. Il ne s’agit pas d’un service Windows ni de toasts système.

- Seuil de consommation strictement supérieur à 0 et inférieur ou égal à 100, 80 % par défaut. Les jauges d’aperçu continuent d’afficher le quota restant selon leurs préférences propres.
- Premier relevé au-dessus du seuil : une alerte. Les relevés suivants au-dessus ne répètent pas l’alerte. Le retour sous le seuil produit un message si l’option correspondante est activée, puis réarme l’alerte.
- L’état est distinct par canal, identité vérifiée, compartiment, fenêtre et durée. Un renommage ne réarme rien. Un nouveau cycle au-dessus du seuil réarme uniquement si une échéance connue a été franchie et qu’une échéance ultérieure est observée ; un simple décalage ou la disparition du reset ne suffit pas.
- Les données manquantes, anciennes, en erreur, dépassées par une nouvelle collecte ou issues d’une source désactivée ne produisent rien. Le cache distant du Hub n’entre jamais dans ce moteur.
- Les transitions d’une collecte sont regroupées en un message par destination, sous la limite Discord. Si nécessaire, le message annonce les transitions supplémentaires à consulter dans l’aperçu. Il contient l’origine `desktop`, le fournisseur, l’identité pseudonyme de la source, les fenêtres et les pourcentages ; aucun libellé personnel.

Les états sont réservés dans le JSON atomique **avant** l’appel réseau. Un redémarrage ne rejoue donc pas une transition tentée, même si son résultat était incertain. Il n’y a ni file de notifications, ni nouvel essai automatique après refus, timeout ou réponse invalide. Ce choix évite les doublons en cas d’acceptation suivie d’une coupure ; une alerte peut par conséquent être perdue. Le prochain changement de seuil franchi ou cycle confirmé sera évalué normalement. Modifier un réglage ne rejoue pas l’historique. Une destination différente efface les transitions du canal et sera évaluée à la prochaine collecte fraîche. Réenregistrer le même secret ou changer seulement sa mémorisation conserve les transitions et le cooldown.

Les `429` suspendent le canal pour le délai fournisseur, partagé entre tests et alertes. Le plus long délai de l’en-tête et du JSON fournisseur est conservé, arrondi vers le haut et jamais raccourci à 24 h. Pendant ce délai, aucune ancienne notification n’est mise en attente : la prochaine collecte fraîche après expiration est évaluée. Les tests ont en plus une limite persistante de 60 secondes par canal, échec compris, et ne changent pas les transitions automatiques.

## Secrets et transport

Le formulaire propose le coffre système ou une destination temporaire en mémoire. Sous Windows, le coffre est le Gestionnaire d’informations d’identification. Sous Linux, la collection par défaut de Secret Service doit être disponible, persistante et déverrouillée. Les anciennes références keyutils restent lisibles tant que leurs entrées existent dans le trousseau du noyau. L’échec du coffre reste visible, sans repli en clair. Chaque remplacement utilise un nouveau slot aléatoire ; le précédent est supprimé après l’écriture atomique. Une suppression de coffre échouée produit un avertissement et le slot n’est plus référencé.

L’adresse du webhook, le jeton Telegram et le chat ne sont jamais renvoyés au frontend. Les champs de saisie sont vidés à la soumission, à l’annulation, au changement d’écran et d’espace Hub. Les secrets Rust sont enveloppés dans `Zeroizing` ou effacés à la libération de l’entrée IPC. Aucun secret ni réponse fournisseur brute n’est journalisé, inclus dans un toast, le snapshot ou l’export de configuration. Les préférences locales de notifications sont privées au fichier applicatif et exclues de l’export V1. Un import confirmé retire les destinations locales et désactive la veille.

Le transport réutilise `reqwest` : HTTPS, certificats vérifiés, aucun proxy d’environnement, aucune redirection et aucun retry HTTP automatique. Timeout selon les réglages de collecte (1–60 s). Réponses limitées à 64 Kio, acceptation vérifiée (`id` numérique Discord ; `ok: true` sans erreur Telegram). Discord utilise `wait=true` et `allowed_mentions: {parse: []}`. Aucun mode de test réseau ou endpoint arbitraire n’est exposé dans le binaire normal : l’injection loopback est compilée uniquement avec `cfg(test)`.

La validation des destinations suit exactement les formats du [contrat Hub](hub-notifications-api.md#validation-des-destinations-et-transport). Les réglages natifs `Data.notifications` sont optionnels et omis tant qu’ils sont à leur valeur par défaut ; les anciens fichiers V1 restent lisibles. Après utilisation des notifications, une ancienne version qui refuse les champs inconnus ne pourra plus ouvrir ce fichier. Conserver une sauvegarde avant un retour de version.

## Votre Hub

Les destinations de l’espace restent gérées et chiffrées par le Hub Go existant. Le Desktop utilise GET/PATCH `/v1/alert-settings` et le POST explicite `/v1/alert-settings/test`. Les paramètres d’environnement hérités sont signalés. Aucun secret enregistré sur le Hub n’est lu ou copié vers le moteur local.

Un clic **Tester la destination** émet exactement un POST avec `{"destination":"discord"}` ou `{"destination":"telegram"}`. Le test n’a aucun fallback vers des observations réelles. `404`/`405` rend le test indisponible, `409` signale l’absence de destination, `429` respecte `Retry-After`, `401` signale la clé invalide et les erreurs restent assainies. L’acceptation fournisseur ne garantit pas la lecture par le destinataire. Le Hub conserve lui-même ses limites entre redémarrages ; le bouton affiche également une attente locale après chaque tentative.

Le Hub est l’émetteur des alertes pour les mesures éligibles à la synchronisation lorsque celle-ci est activée et qu’une clé est disponible. Si la file est pleine, le nouveau relevé reste dans l’historique local sans alerte de secours du Desktop. Un relevé du même cycle déjà en attente peut encore déclencher l’alerte lors de la reprise. Une alerte peut être perdue si aucun relevé en attente ne représente le franchissement. Les mesures d’une source liée à une collecte autonome restent sous la responsabilité du Hub.

Une mesure de durée inconnue peut entrer dans la file avant la première réponse du Hub. Son envoi attend que le Hub annonce la prise en charge. Après une lecture confirmant que le Hub ne prend pas en charge ces durées, les nouveaux relevés concernés restent locaux. Desktop peut alors alerter dès qu’aucun relevé de la même source ne reste en attente d’envoi au Hub. Les destinations et seuils des deux émetteurs se configurent séparément.

## Contrat IPC

Types publics dans `app/src/lib/backend.ts` ; arguments IPC camelCase, objets snake_case.

| Méthode TypeScript | Commande Tauri | Résultat |
| --- | --- | --- |
| `saveNotifications(enabled, threshold, recovery)` | `save_notifications` | Snapshot avec réglages locaux enregistrés, sans envoi |
| `setNotificationDestination(input)` | `set_notification_destination` | Snapshot ; `channel`, `remember`, et soit `webhook`, soit `token` + `chat_id` |
| `removeNotificationDestination(channel)` | `remove_notification_destination` | Snapshot sans cette destination locale |
| `testNotification(channel)` | `test_notification` | `Delivery`, un seul test local explicite |
| `testHubAlert(channel)` | `test_hub_alert` | `Delivery`, un seul test Hub explicite |

`Snapshot.notifications` expose `enabled`, `threshold`, `recovery`, `busy` et, par canal, `configured`, `persisted`, `warning`, `next_test_at`, `cooldown_until`, `last_attempt`, `last_result`. `persisted` indique une référence de coffre ; si le secret est inaccessible, `configured` est faux et `warning` l’explique. `Delivery` contient `status` (`sent`, `failed`, `rate_limited`, `unavailable`, `not_configured`), un message français assaini et `retry_after` en secondes ou `null`. Les autres erreurs IPC rejettent avec une chaîne française. `hub_revision` invalide les formulaires et résultats d’un ancien contexte Hub. La capability du tray conserve uniquement ses commandes de lecture et de fenêtre.

## Format Discord et règles par source

Dans **Votre Hub → Discord**, le choix Texte classique / Carte illustrée Accord écrit seulement `discord_format`. Le Desktop relit d'abord la capacité, puis vérifie le format renvoyé par le PATCH. Si le GET omet ce champ, le contrôle est indisponible ; les autres réglages restent utilisables. Une erreur de sauvegarde ne laisse pas afficher un choix non confirmé.

**Voir Accord** ouvre deux exports statiques du vrai renderer, explicitement synthétiques (seuil et épuisement). Pour les régénérer : `cd hub/renderer`, `npm ci`, `npx tsx desktop-preview.ts`. Aucun runtime Node/resvg n'est ajouté à Desktop. **Tester la destination** conserve le message fixe : il ne prouve pas la livraison d'une carte automatique. Le rendu indisponible peut entraîner le repli texte du Hub, et la récupération reste en texte.

Chaque périmètre propose un seuil global, un seuil propre à une source, ou une source muette. `SourceAlertRule` vaut `{source_id, enabled, threshold}` ; seuil fini > 0 et ≤ 100. La règle locale utilise l'ID de configuration, la règle Hub utilise l'ID distant dans son espace. Les libellés ne participent jamais à l'identité. Sans règle, le seuil global s'applique. Muet arrête les alertes automatiques de cette source, pas sa collecte, sa chronologie ni les tests explicites de destination. Les émetteurs ne s'activent jamais l'un l'autre.

Les règles locales sont dans `notifications.source_rules` (optionnel, 32 maximum), exclues de l'export V1. Renommer conserve la règle ; supprimer la source la retire ; l'import remet les notifications à leurs valeurs par défaut. Les règles ne créent ni file ni retry. Une modification locale recale uniquement les états déjà connus de la source concernée sur sa dernière mesure, sans envoi ; un changement de seuil global recale seulement les sources sans règle. La déduplication existante par identité vérifiée/canal/fenêtre reste partagée si deux sources lisent exactement le même compte. Pour des politiques indépendantes, utiliser des comptes effectivement distincts.

L'épuisement local exact à 100 % est maintenant distinct du seuil : un seul message si le premier relevé est déjà épuisé, sans répétition tant que le cycle reste haut. Les anciens états JSON sans verrou `exhausted` sont considérés déjà couverts, pour éviter une annonce rétroactive. Les réservations avant réseau et cooldowns sont conservés.

| Méthode TypeScript | Commande Tauri | Résultat |
| --- | --- | --- |
| `setSourceAlertRule(sourceId, rule)` | `set_source_alert_rule` | Snapshot ; `null` retire la règle locale |
| `hubSourceAlertRules()` | `get_hub_source_alert_rules` | Règles de l'espace courant |
| `setHubSourceAlertRule(sourceId, rule)` | `set_hub_source_alert_rule` | Règles confirmées ; `null` supprime |

Les règles Hub exigent `source_rules_supported: true`. Une absence de capacité n'entraîne aucun PUT/DELETE. Un changement d'URL ou de clé invalide le contexte du formulaire.

Le Hub recale désormais sa base connue lors d'un changement de règle ou de seuil global par l'API : une consommation stable ne produit ni faux franchissement ni fausse récupération. Les réservations et cooldowns restent persistants. Le contrat IPC et les capacités V8 sont inchangés ; les deux moteurs restent indépendants. Détails dans le [contrat Hub](hub-notifications-api.md#règles-par-source-et-chronologie-schéma-v8).

## Validation sous Windows

```powershell
bun run --cwd app check
bun test app/tests
cargo fmt --manifest-path app/src-tauri/Cargo.toml -- --check
cargo test --manifest-path app/src-tauri/Cargo.toml
cargo clippy --manifest-path app/src-tauri/Cargo.toml --all-targets -- -D warnings
# Coffre Windows : destinations synthétiques, slots aléatoires nettoyés, aucun envoi.
cargo test --manifest-path app/src-tauri/Cargo.toml --test backend notifications_tests::windows_notification_vault_roundtrip -- --ignored --exact
bun run --cwd app tauri build --debug --no-bundle
```

Les tests de transport n’ont accès qu’à un serveur HTTP loopback éphémère. Ils couvrent les acceptations Discord/Telegram, corps invalide ou trop grand, redirection, délai, annulation, erreurs assainies, ancien Hub, `Retry-After`, transitions, fraîcheur, redémarrage, stockage défaillant et absence de secrets dans le disque/snapshot/export. Aucun fournisseur externe n’est contacté. Fermer l’exécutable de test avant une reconstruction Windows pour libérer `app.exe`.
