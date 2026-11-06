# Règles d’alertes par source — proposition UX

6 novembre 2026. Branche locale `feat/source-alerts-ux`, créée depuis `main` (`32bd2bc`) après vérification d’un checkout propre.

## Direction retenue

Deux pistes ont été examinées :

| Piste | Intérêt | Compromis |
| --- | --- | --- |
| Liste persistante de sources + éditeur adjacent | Comparaison immédiate des politiques | Consomme une colonne et comprime l’éditeur dans une petite fenêtre |
| Fiche de source + sélecteur en dialogue + trois cartes de politique | Identité complète, choix lisibles, largeur disponible pour l’édition | Une ouverture de dialogue pour changer de source |

La seconde piste est implémentée. Elle reprend les surfaces sombres, les bordures fines, les marques de fournisseurs et le rose désaturé de `branding/concept/V0.2/`. Le rose indique la sélection ; les fenêtres ne sont jamais des boutons.

La fiche montre le fournisseur et son éditeur, le nom de la source, son origine et les durées réellement reçues. Une source Desktop synchronisée reste identifiée comme Desktop dans les règles du Hub. Les alias locaux du Hub sont respectés, avec le nom Hub rappelé lorsqu’il diffère. Aucune durée n’est inventée pour une source sans mesure. Les fenêtres de même durée sont distinguées par leur bucket et leur nom.

Les trois politiques sont visibles ensemble : seuil global hérité, seuil personnalisé et alertes désactivées. La portée est explicite : **une règle pour toute la source, chaque fenêtre évaluée séparément**, y compris les fenêtres futures. Le mode personnalisé montre le pourcentage utilisé et la marge restante. L’état enregistré est distinct du brouillon. Changer de source abandonne le brouillon avec un avertissement dans le sélecteur ; Échap conserve le brouillon.

L’implémentation réutilise `Dialog`, `ProviderMark`, les radios natives et les tokens CSS existants. Aucun système de combobox, nouvelle dépendance applicative ou changement du Hub, des collecteurs ou des contrats API.

## Captures

Captures directes de la WebView2 d’une fenêtre Tauri Windows, avec l’identifiant isolé `fr.kyaemma.zanryo.source-alerts-ux`. Toutes les sources et règles sont fictives, les appels de l’adaptateur backend sont remplacés en mémoire. Aucune destination réelle n’a été configurée, aucun message envoyé. Les captures ne sont pas des maquettes HTML séparées.

| Capture | Vue | Taille de la WebView |
| --- | --- | --- |
| [01 — avant](01-avant.png) | Deux menus natifs, source Desktop et héritage | 1120 × 780 |
| [02 — après Desktop](02-apres-desktop.png) | Même source, même politique | 1120 × 780 |
| [03 — après Hub](03-apres-hub-personnalise.png) | Claude / Anthropic, seuil personnalisé | 1120 × 780 |
| [04 — sélecteur](04-selecteur-sources.png) | Fournisseurs, origines, fenêtres et règles enregistrées | 1120 × 780 |
| [05 — petite fenêtre](05-petite-fenetre.png) | Fournisseur inconnu et libellé long | 720 × 520 |
| [06 — sélecteur compact](06-selecteur-petit-format.png) | Dialogue et liste défilante dans la taille minimale native | 720 × 520 |
| [07 — actions compactes](07-petite-fenetre-actions.png) | Pied de la section après défilement | 720 × 520 |

## Vérifications effectuées

- `bun run check` : **0 erreur, 0 avertissement**.
- `bun run build` : **réussi**, export statique généré. Vite émet seulement une information de durée des plugins.
- `bun test tests` : **51 tests réussis**, dont 4 nouveaux tests sur l’inventaire des sources, les origines/alias, les fenêtres et les politiques.
- Lancement Tauri en mode développement : compilation Rust et ouverture réussies. Le linker Windows émet un avertissement informatif de création de bibliothèque d’import ; aucun échec.
- `git diff --check` : réussi.

Scénarios interactifs exécutés par Playwright connecté à la WebView2 Tauri :

- Sélection d’une source, d’une politique et saisie d’un seuil : aucun appel de mutation ni de test de notification.
- Sauvegarde Desktop à 72,5 %, désactivation conservant le seuil, retour à l’héritage avec `null`. Sauvegarde Hub attachée uniquement à l’identifiant de la source.
- Radios avec Espace et flèches ; recherche au focus initial ; recherche sans résultat ; Échap et retour du focus au bouton source.
- Seuil vide, 0 et 101 : sauvegarde bloquée et erreur accessible. Un champ vide ne réaffiche pas le seuil précédent comme valeur saisie.
- Changement de source : lecture de la règle correspondante ; aucune fenêtre inventée en l’absence de mesure.
- Lecture seule : consultation disponible, édition et sauvegarde bloquées.
- Échec de sauvegarde : erreur visible, brouillon conservé. Sauvegarde lente : source et politique verrouillées pendant la requête.
- Chargement et erreur de lecture Hub : aucune édition avant lecture réussie ; bouton de reprise fonctionnel.
- Ancien Hub sans capability : seuil global conservé et aucun appel à l’endpoint des règles, y compris lors du changement de révision. La lecture attend la stabilisation du parent et est abandonnée si l’éditeur est démonté.
- Actualisation du snapshot sans changement de règle : brouillon conservé.
- Fenêtre native réellement redimensionnée à 720 × 520 : aucun débordement horizontal ; nom long sur plusieurs lignes ; sélecteur contenu et actions accessibles par défilement.
- 24 sources, recherche par ID et libellé sans espaces de 100 caractères : aucun débordement horizontal.

Les fixtures et les résultats de vérification ponctuelle sont conservés localement dans `audits/source-alerts-ux/` (ignoré par Git). Playwright y est installé pour l’audit uniquement. Les tests unitaires sont dans `app/tests/sourceAlerts.test.ts`.

## Limites

La persistance native sur disque, une connexion Hub réelle et la livraison Discord/Telegram n’ont pas été retestées : leurs mécanismes sont inchangés et les scénarios utilisent l’adaptateur simulé. Pas de test avec un lecteur d’écran, ni sous macOS/Linux. Le dialogue repose sur le comportement modal natif de WebView2 ; la navigation peut passer brièvement par le focus du document en bouclant avec Tab, sans activer les contrôles en arrière-plan.

À 720 × 520, la fiche complète demande un défilement vertical ; le sélecteur dispose de son propre défilement. Les captures avant/après sont centrées sur la section, dont la hauteur augmente pour rendre les choix explicites.

## Fichiers de code

- `app/src/lib/ui/SourceAlertRules.svelte` : sélecteur, fiche, cartes radio, états et styles locaux.
- `app/src/lib/sourceAlerts.ts` : présentation des sources, origines, fenêtres et politiques à partir du snapshot existant.
- `app/tests/sourceAlerts.test.ts` : quatre tests de régression.

Pour tester avec les données habituelles : depuis `app/`, lancer `bun run tauri dev` puis ouvrir **Notifications**. La démonstration de l’audit utilise un identifiant d’application et un stockage séparés.
