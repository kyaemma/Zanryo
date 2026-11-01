# Zanryo — alertes de quotas / PASS-HUB-003-R2

Prototype local Node/npm : TypeScript → Satori → resvg → PNG, sans envoi ni intégration Hub. **Incision R1 est la base validée V0.1.** R2 ajoute trois variantes dans cette famille, avec les vrais symboles providers déjà utilisés par Desktop :

- **Accord** : identité provider horizontale en tête de la colonne droite.
- **Relais** : identité associée directement au restant, à gauche ; contexte à droite.
- **Empreinte** : symbole provider plus ample dans le creux droit de Zanryo ; recommandation artistique R2.

## Reproduire

Depuis ce dossier, y compris celui extrait du bundle :

```sh
npm ci
npm run check
npm test
npm run render -- /chemin/sortie
# Fixtures personnalisées (collection R2 par défaut)
npm run render -- /chemin/sortie /chemin/fixtures.json
# Les trois concepts R1 restent disponibles, sans modification de composition
npm run render -- /chemin/sortie-r1 fixtures.json r1
# Planches R2 par provider et variante ; comparaisons si les dossiers sont fournis
npm run review:r2 -- /chemin/sortie [/chemin/jet1] [/chemin/evidence-r1]
# Capturer les cas de résistance (facultatif)
npm test -- /chemin/preuves-tests
```

Sortie par défaut `./output`, relative au répertoire courant ; les fichiers homonymes sont remplacés. Choisir une nouvelle destination pour conserver un jet. Les assets, polices et fixtures par défaut sont résolus relativement aux modules ; les arguments de chemins sont relatifs au répertoire courant.

`fixtures-providers.json` contient quatre cas fictifs : Claude et Codex, source « Atelier », fenêtre 5 h, 91 % utilisés / 100 %, seuil 80 %, reset prévu ISO UTC / inconnu. R2 produit **12 PNG 1200 × 640**, **12 aperçus 600 × 320**, `planche.png` 2520 × 1140 et un manifeste contenant les fixtures intégrales. `review:r2` ajoute deux planches providers 1272 × 1132, trois planches variantes 1272 × 760 et, si demandées, les comparaisons. Les suffixes `-50` identifient les aperçus.

## Données et identité

Schéma inchangé : id `[a-z0-9-]` jusqu'à 48 caractères ; fournisseur/source/fenêtre non vides jusqu'à 240 caractères ; utilisé/seuil entre 0 et 100 avec au plus une décimale ; reset ISO UTC strict `YYYY-MM-DDTHH:mm:ss.000Z` ou `null`. La CLI accepte 1–30 fixtures avec identifiants uniques. Échéances datées en UTC, jamais calculées à partir de l'heure machine ; absence affichée « Inconnue ». Aucun reset effectif garanti.

Rouge critique à ≤10 % restants, ambre à ≤30 %, conformément à Desktop. À 91 % utilisés, la gravité est critique même pour l'événement « Seuil franchi ». L'égalité produit « Seuil atteint » et 100 % « Quota épuisé ». Ce sont des fixtures statiques, pas un moteur de détection temporelle.

Les alias Claude/Claude Code/Anthropic sélectionnent l'astérisque Claude ; Codex/OpenAI sélectionnent le symbole Codex. Aucun nom ni logo ChatGPT n'est ajouté à une source Codex. Un provider inconnu conserve son libellé et une initiale neutre. `assets/providers/README.md` documente la provenance exacte et la propriété des marques. Les SVG ne sont pas redessinés et ne sont jamais chargés depuis le réseau au rendu. Les originaux Zanryo et les polices Inter OFL sont également embarqués.

Les libellés longs sont tronqués avec ellipse dans une largeur bornée ; les valeurs intégrales restent dans le manifeste. Inter embarquée couvre le latin, sans garantie emoji/CJK. Les boîtes Satori contrôlent débordements, collisions textuelles et superposition du provider avec le texte ; la revue des PNG reste nécessaire, notamment pour les glyphes et les effets de fond.

## Organisation et validation

`incision.tsx` porte les trois variantes R2, `provider.tsx` leur identité visuelle. `concepts.tsx` conserve les trois compositions R1. `assets.ts`, `common.tsx`, `data.ts`, `engine.tsx`, `render.tsx` assurent préparation, primitives, validation, rendu et CLI. `review-r2.ts` produit les nouvelles planches ; `proof.ts` reste le script de comparaison R1.

72 rendus testés : anciens concepts et nouvelles variantes, 0/80/91/100/99,9, valeurs et dates invalides, reset absent, longs libellés, caractères larges, providers connus/inconnus et les 12 finales R2. Le rendu final et sa reproduction sont comparés octet pour octet dans les preuves de la passe.

Linux x64, Node 24.20.0 / npm 11.19.0. Lockfile et dépendances inchangés : Satori 0.18.4, Sharp 0.34.5, resvg 2.6.2. L'audit signale toujours deux modérées (Satori, fflate) et une élevée (Sharp) ; aucune migration dans cette passe artistique. Binaires natifs à vérifier pour une autre architecture/libc ou Docker. Aucun test dans un client Discord réel.
