# Zanryo — Accord runtime / PASS-HUB-004

TypeScript → Satori → resvg → PNG. Accord est retenu pour les alertes automatiques Discord du Hub. La CLI de reproduction R2 reste disponible ; elle est distincte du runtime. **Incision R1 est la base validée V0.1.** R2 ajoute trois variantes dans cette famille, avec les vrais symboles providers déjà utilisés par Desktop :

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

## Données et identité de la CLI de reproduction

Schéma des fixtures : id `[a-z0-9-]` jusqu'à 48 caractères ; fournisseur/source/fenêtre non vides jusqu'à 240 caractères ; utilisé/seuil entre 0 et 100 avec au plus une décimale ; reset ISO UTC strict `YYYY-MM-DDTHH:mm:ss.dddZ` ou `null`. La CLI accepte 1–30 fixtures avec identifiants uniques. Échéances datées en UTC, jamais calculées à partir de l'heure machine ; absence affichée « Inconnue ». Aucun reset effectif garanti.

Rouge critique à ≤10 % restants, ambre à ≤30 %, conformément à Desktop. À 91 % utilisés, la gravité est critique même pour l'événement « Seuil franchi ». L'égalité produit « Seuil atteint » et 100 % « Quota épuisé ». Ce sont des fixtures statiques, pas un moteur de détection temporelle.

Les alias Claude/Claude Code/Anthropic sélectionnent l'astérisque Claude ; Codex/OpenAI sélectionnent le symbole Codex. Aucun nom ni logo ChatGPT n'est ajouté à une source Codex. Dans la CLI de reproduction, un provider inconnu conserve son libellé et une initiale neutre ; le runtime Hub utilise le repli texte. `assets/providers/README.md` documente la provenance exacte et la propriété des marques. Les SVG ne sont pas redessinés et ne sont jamais chargés depuis le réseau au rendu. Les originaux Zanryo et les polices Inter OFL sont également embarqués.

Les libellés longs sont tronqués avec ellipse dans une largeur bornée ; les valeurs intégrales restent dans le manifeste. Inter embarquée couvre le latin courant ; le runtime refuse aussi les glyphes manquants (par exemple Ł ou Ÿ) et utilise alors le texte, comme pour emoji/CJK. Les boîtes Satori contrôlent débordements, collisions textuelles et superposition du provider avec le texte ; la revue des PNG reste nécessaire, notamment pour les glyphes et les effets de fond.

## Organisation et validation

`incision.tsx` porte les trois variantes R2, `provider.tsx` leur identité visuelle. `concepts.tsx` conserve les trois compositions R1. `prepare-assets.ts` prépare les assets ; `assets.ts` les charge. `common.tsx`, `data.ts`, `engine.tsx`, `render.tsx` assurent primitives, validation, rendu et CLI. `review-r2.ts` produit les nouvelles planches ; `proof.ts` reste le script de comparaison R1.

72 rendus testés : anciens concepts et nouvelles variantes, 0/80/91/100/99,9, valeurs et dates invalides, reset absent, longs libellés, caractères larges, providers connus/inconnus et les 12 finales R2. Le déterminisme de deux appels identiques et l’égalité runtime/moteur Accord sont vérifiés octet pour octet. La fidélité aux PNG R2 approuvés est mesurée et revue visuellement ; les nouvelles métriques de Satori peuvent modifier quelques pixels de texte.

PASS-HUB-004 vérifie Linux amd64 glibc (Node 24.20.0) et Docker Alpine amd64 musl (Node 24.16.0). Les dépendances R2 ont été corrigées comme décrit ci-dessous ; les audits npm complet/runtime ne signalent plus de vulnérabilité à la date de la passe. Arm64 et réception dans Discord réel restent non testés.

## Runtime Hub

Node 24 sur Linux. Installation reproductible :

```sh
npm ci
npm run check
npm test
npm run test:runtime  # construit dist puis teste stdin/stdout, sans HTTP
# Après les vérifications, déploiement minimal
npm run build
npm prune --omit=dev
```

`node /chemin/renderer/dist/runtime.js` lit un unique JSON sur stdin et produit seulement le PNG sur stdout. Exemple synthétique :

```json
{"id":"alert","provider":"claude","source":"Équipe Atelier","window":"5 h","used":91,"threshold":80,"reset":null,"event":"threshold"}
```

`event` vaut `threshold` ou `exhausted` et doit correspondre au pourcentage ; le runtime ne décide jamais une transition Hub. La validation et les limites/replis sont décrits dans [Notifications Hub](../../docs/hub-notifications-api.md). Lancer via Go ajoute délai, limites stdout, validation PNG et environnement minimal. Les CLI de preuve restent des outils locaux, pas des interfaces de service.

`assets/prepared/accord.json` contient les PNG déjà préparés selon les crops R2, avec leurs proportions. `prepare-assets.ts` permet de les reproduire en développement (`npm run prepare:assets`) ; ne pas le lancer à chaque notification. Le build copie ces données et les polices/licence dans `dist/assets`. Garder `dist`, `node_modules`, `package.json`, les notices `assets/README.md` et `assets/providers/README.md` ensemble. Sharp est uniquement une devDependency ; un `npm ci --omit=dev` avec un `dist` préconstruit ne l'installe pas. Réinstaller les dépendances sur la plateforme cible, notamment glibc contre musl.

Validation complète depuis `hub/` après build du renderer :

```sh
ZANRYO_TEST_RENDERER="$(pwd)/renderer/dist/runtime.js" go test ./...
# Optionnel : PNG de la requête réellement interceptée par httptest
ZANRYO_TEST_RENDERER="$(pwd)/renderer/dist/runtime.js" ZANRYO_TEST_EVIDENCE=/chemin/preuves go test ./internal/hub -run TestAccordHTTPPipeline -v
```

Preuves synthétiques reproductibles depuis ce dossier (devDependencies nécessaires) :

```sh
npx tsx proof-runtime.ts /chemin/preuves
# Comparaison pixel avec R2, après npm run render vers un dossier neuf
npx tsx proof-runtime.ts /chemin/preuves /chemin/evidence-r2 /chemin/reproduction-r2
```

Le template, les marques et la composition restent Accord R2. Satori 0.33.5 corrige l'échappement SVG ; un ajustement de gap compense son traitement du letter-spacing négatif pour préserver la position R2 du signe %. `fflate` est surchargé à 0.7.5 (correctif ZIP64 compatible) ; Sharp est corrigé à 0.35.5 et exclu du runtime. Aucun `audit fix --force`. Les avis et résultats détaillés sont archivés dans PASS-HUB-004.

## License

Original code: **AGPL-3.0-only**, under the repository [LICENSE](../../LICENSE). Third-party dependencies and assets retain their own terms; see [third-party notices and artwork policy](../../THIRD_PARTY_NOTICES.md).
