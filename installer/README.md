# Installeur Zanryo (GPUI)

Petit installeur natif : il récupère la dernière version publiée de Zanryo sur GitHub, vérifie sa
signature, puis lance l'installeur NSIS en mode silencieux. L'utilisateur ne voit que cette fenêtre.

**État actuel : maquettes.** Le téléchargement est simulé, rien n'est récupéré ni installé.

```powershell
cargo run                               # barre de démonstration en bas pour changer de variante et d'étape
cargo run -- --variant b --play         # variante B, installation simulée de bout en bout
cargo run -- --variant c --stage error  # ouvre directement une étape
```

Variantes : `a` (carte centrée), `b` (anneau), `c` (volet). Étapes : `download`, `verify`,
`install`, `done`, `error` ; `--options` ouvre les options (variante A).

- UI : [`gpui`](https://crates.io/crates/gpui) `=0.2.2`, figé (pré-1.0, changements cassants fréquents).
- Pas de WebView2 : rendu DirectX, un seul `.exe` (≈ 5 Mo en release).
- Limite connue de gpui 0.2.2 : le retour à la ligne coupe sur l'apostrophe typographique `’`,
  d'où les apostrophes droites dans les textes.

`mockups/variantes.png` : captures des trois variantes (accueil, en cours, fin ou erreur).
