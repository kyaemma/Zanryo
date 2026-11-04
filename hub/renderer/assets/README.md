# Provenance des assets

- `symbol-original.png` : copie exacte de `branding/logo/Zanryo-nobg.png` (1254 × 1254).
- `banner-original.png` : copie exacte de `branding/banner/Zanryo_Transparent_2048x682.png` (2048 × 682).
- `prepare-assets.ts` retire uniquement les marges transparentes du symbole. Le wordmark est extrait dans le rectangle x=824, y=271, largeur=934, hauteur=191 puis ses marges transparentes sont retirées. Pas de déformation, recolorisation, rotation ou dessin de remplacement. Affichage du symbole à opacité réduite, comme le fond Desktop.
- `fonts/` : Inter Latin 400/600/700 de `@fontsource/inter` 5.3.0, copie identique aux WOFF du paquet verrouillé. Licence SIL OFL incluse. Ce substitut redistribuable évite d'embarquer Segoe UI de Windows.

Les marques sont les assets Zanryo du dépôt, employés pour cette exploration autorisée. Aucune licence tierce de marque n'est ajoutée. Aucun asset de la référence privée Veyl n'est utilisé.

`prepared/accord.json` conserve ces données préparées pour le runtime, sans Sharp. Le build copie les polices et leur licence OFL dans `dist/assets/fonts/`.
