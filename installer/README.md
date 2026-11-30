# Installeur Zanryo (GPUI)

Prototype d’installeur natif. Le parcours prévu est de récupérer une release Zanryo, vérifier sa
signature puis lancer NSIS ; ces opérations ne sont pas implémentées dans cette maquette.

**État actuel : maquette fonctionnelle de la variante « Carte ».** Le téléchargement est simulé,
rien n'est récupéré ni installé.

```powershell
cargo run                      # barre de démonstration en bas pour figer chaque étape
cargo run -- --play            # installation simulée de bout en bout
cargo run -- --stage error     # ouvre directement une étape
```

Étapes : `download`, `verify`, `install`, `done`, `error` ; `--options` ouvre les options.

- UI : [`gpui`](https://crates.io/crates/gpui) `=0.2.2`, figé (pré-1.0, changements cassants fréquents).
- Pas de WebView2 : rendu DirectX, un seul `.exe` (≈ 5 Mo en release).
- Contournements gpui 0.2.2 :
  - le retour à la ligne coupe sur l'apostrophe typographique `’` : apostrophes droites dans les textes ;
  - les images sont réduites sur le GPU sans mipmaps (contours en escalier) : le logo est réduit
    en Lanczos par l'installeur, à la taille exacte en pixels de l'écran, et affiché 1:1.

`mockups/carte.png` : la variante retenue, étape par étape. `mockups/variantes.png` : les trois
variantes explorées (carte, anneau, volet).

## Licence

Code original : **AGPL-3.0-only**, selon la [LICENSE du dépôt](../LICENSE). Les dépendances et ressources tierces conservent leurs droits et licences ; voir les [notices et la politique graphique](../THIRD_PARTY_NOTICES.md).
