# Zanryo — cartes de quotas / PASS-HUB-003-R1

Prototype local Node/npm, TypeScript → Satori → resvg → PNG. Trois compositions autonomes : **Incision**, séparation diagonale par la marque ; **Réserve**, anneau central du quota restant ; **Signal**, bandeau éditorial et pourcentage utilisé. Aucun appel Hub, Discord ou Telegram.

Depuis `hub/renderer/` (ou ce dossier extrait du bundle) :

```sh
npm ci
npm run check
npm test
npm run render -- /chemin/vers/sortie
# Facultatif : fixtures JSON alternatives et exports de résistance
npm run render -- /chemin/vers/sortie /chemin/fixtures.json
npm test -- /chemin/vers/preuves-tests
```

Sortie par défaut : `./output` relatif au répertoire courant, ignoré dans ce dossier. Un fichier déjà présent de même nom dans la destination est remplacé : choisir un nouveau dossier pour conserver une itération. Le script et ses assets se résolvent par rapport à leurs modules ; les arguments de la CLI se résolvent par rapport au répertoire courant.

Chaque fixture produit trois PNG **1200 × 640** et trois aperçus **600 × 320**. Les fixtures livrées donnent six finales et six aperçus, `planche.png` **1272 × 1140**, plus `manifest.json` (données complètes, dimensions, octets et temps indicatifs). Le suffixe `-50` identifie les aperçus. Aucun SVG à diffuser ; il n'est qu'un intermédiaire en mémoire.

`fixtures.json` contient exclusivement des données fictives. Schéma : id `[a-z0-9-]` jusqu'à 48 caractères ; fournisseur/source/fenêtre non vides jusqu'à 240 caractères ; utilisé/seuil entre 0 et 100 avec au plus une décimale ; reset ISO UTC strict `YYYY-MM-DDTHH:mm:ss.000Z` ou `null`. La CLI rejette les identifiants dupliqués et accepte 1–30 fixtures. Pas de calcul relatif à l'heure machine : une échéance connue est « prévue », datée et explicitement UTC. L'absence reste « Inconnue ». Aucune promesse de réinitialisation effective.

Le rouge à ≤10 % restants et l'ambre à ≤30 % viennent de `app/src/lib/gauge.ts`. À 91 % utilisés, le **niveau est critique** même lorsque l'événement est un franchissement du seuil 80 %. À 80 exactement, « seuil atteint » ; au-dessus, « seuil franchi » ; à 100, « quota épuisé ». Ces états sont déduits de fixtures statiques ; aucune détection temporelle d'événement n'est implémentée. Seuil affiché en pourcentage **utilisé**, anneau mesurant le **restant**, conformément à Desktop.

Le code sépare `data.ts` (validation et sémantique), `assets.ts` (préparation), `common.tsx` (primitives), `concepts.tsx` (trois compositions), `engine.tsx` (Satori/resvg), `render.tsx` (CLI/planche), `test.ts` (résistance). Les vrais originaux Zanryo et les WOFF Inter OFL sont embarqués dans `assets/`. Il n'y a aucun accès au reste du dépôt au rendu.

Les libellés longs sont abrégés par graphèmes et ellipse CSS dans une largeur fixe ; les données originales restent dans le manifeste. Une identification complète de noms proches n'est pas garantie par une image tronquée. La police embarquée couvre le latin, pas les emoji ou tous les scripts. Les boîtes de texte sont contrôlées par Satori pour les collisions et limites du canevas ; ce contrôle ne remplace pas la revue visuelle des glyphes à 50 %.

Validation sur Linux x64, Node 24.20.0 / npm 11.19.0. Le lockfile existant est inchangé : Satori 0.18.4, resvg 2.6.2, Sharp 0.34.5. Les paquets préinstallés différaient du lockfile ; `npm ci` les a réalignés. `npm audit` signale **deux modérées (Satori, fflate) et une élevée (Sharp)**. Aucune migration de dépendances entreprise dans cette passe artistique. Ces points restent à traiter avant intégration. Binaires natifs resvg/Sharp à vérifier pour une autre architecture/libc ou Docker ; aucune image Docker ni performance de production validée.
