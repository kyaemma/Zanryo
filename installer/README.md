# Installeur Zanryo (GPUI)

Petit installeur natif : il récupère la dernière version publiée de Zanryo sur GitHub, vérifie sa
signature, puis lance l'installeur NSIS en mode silencieux. L'utilisateur ne voit que cette fenêtre.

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
