## Français

Zanryo Desktop 0.1.0-beta.2 pour Windows x64 utilise un installeur GPUI par utilisateur. Si Evergreen WebView2 Runtime manque, installez-le séparément.

**Depuis beta.1**, fermez Zanryo depuis la zone de notification, puis téléchargez et lancez le [nouvel installeur beta.2](https://github.com/kyaemma/Zanryo/releases/download/channel-beta/Zanryo-Installer.exe). L’ancien installeur refuse le manifeste beta.2. Le nouvel installeur vérifie la signature du manifeste, puis la taille et l’empreinte SHA-256 du ZIP.

- Les installations NSIS historiques reconnues migrent vers GPUI en conservant la configuration, les identifiants locaux, les sessions CLI et la connexion au Hub.
- La maintenance s’effectue depuis **Paramètres Windows → Applications → Zanryo**. Les mises à jour, les réinstallations et la désinstallation standard conservent les données locales. La suppression des données gérées demande une confirmation distincte.
- Desktop améliore la reprise de synchronisation avec le Hub et la coordination des alertes. Le Hub corrige la collecte et les réessais, et ignore les fenêtres de quota arrivées à expiration.

Les exécutables ne sont pas signés Authenticode. SmartScreen peut afficher un avertissement. Cette version ne fournit aucun paquet Desktop Linux.

Licence du code AGPL-3.0-only. La licence, les notices tierces et la référence du code source accompagnent les binaires.

## English

Zanryo Desktop 0.1.0-beta.2 for Windows x64 uses a per-user GPUI installer. Install the Evergreen WebView2 Runtime separately if it is missing.

**Upgrading from beta.1?** Close Zanryo from the system tray, then download and run the [new beta.2 installer](https://github.com/kyaemma/Zanryo/releases/download/channel-beta/Zanryo-Installer.exe). The old installer rejects the beta.2 manifest. The new installer verifies the manifest signature, then checks the ZIP size and SHA-256 digest.

- Recognized legacy NSIS installations migrate to GPUI and retain settings, local credentials, CLI sessions, and the Hub connection.
- Use **Windows Settings → Apps → Zanryo** for maintenance. Updates, reinstalls, and standard uninstall keep local data. Removing managed data requires separate confirmation.
- Desktop improves Hub sync recovery and alert coordination. The Hub fixes collection and retries, and skips expired quota windows.

The executables lack Authenticode signatures. SmartScreen may show a warning. This release has no Linux Desktop package.

The code is licensed under AGPL-3.0-only. The license, third-party notices, and source reference accompany the binaries.
