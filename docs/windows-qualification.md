# Qualification Windows de Zanryo

Essais du 7 décembre 2026 sur Windows 11 Pro x64 (build 26200), Rust 1.98.1, cible `x86_64-pc-windows-msvc` et WebView2 Evergreen 158.0.4370.61.

## Révisions et isolation

- Base de qualification `origin/bughunt/validation` à `0eeb9c7644aa4711cdad49d16ce7d59044e79e98`.
- `origin/bughunt/installer` à `ae23ae70c9920c5cdc980612cb2a7db68becf28e` et `origin/bughunt/desktop-process` à `1a9da13a4d35ecb6ab9bfe0d8effc7b1265b3fcf`. `git cherry` a confirmé la présence de patchs équivalents dans la branche de validation.
- Branche locale `codex/windows-qualification` dans un worktree séparé. Le clone d’origine a conservé son HEAD et son état de travail.
- Compilation et fixtures dans un répertoire temporaire dédié. Profil d’installation `profil été`, entrée Windows **Zanryo (qualification)**, identité `fr.kyaemma.zanryo.qualification`. Les ZIP beta.2 et beta.3 contiennent un exécutable MSVC synthétique et un marqueur de version distinct. Les manifestes ont été signés avec une clé jetable.

## Installeur GPUI et Paramètres Windows

| Étape exécutée | Résultat observé |
| --- | --- |
| Installation GPUI de beta.2 | Reçu de série 1 et raccourci de menu Démarrer créés. Lancement de l’exécutable synthétique confirmé. L’option de démarrage a été vérifiée désactivée sur la première installation puis activée dans le profil temporaire. |
| **Modifier → Réinstaller** sur beta.2 | Reçu de série 1 réécrit. Données et raccourci de démarrage préservés. Worker et dossier temporaire disparus après fermeture. |
| **Modifier → Mettre à jour vers 0.1.0-beta.3** | Reçu de série 2 réécrit. Version beta.3 et éditeur **kyaemma** observés dans **Applications installées** et dans le registre. Marqueur du ZIP, commande `ModifyPath`, données et raccourcis vérifiés. Worker et dossier temporaire disparus après fermeture. |
| **Modifier → Réinstaller** sur beta.3 | Reçu de série 2 réécrit. Éditeur **kyaemma**, données et raccourcis préservés. Worker et dossier temporaire disparus après fermeture. |
| **Applications installées → Désinstaller** sur beta.3 | La confirmation GPUI a été ouverte par le worker temporaire. Suppression des données laissée décochée. L’écran de succès a listé `notes.txt`. Programme, reçu, raccourcis, entrée du registre et entrée affichée dans Windows supprimés. Le fichier étranger était encore verrouillé après la désinstallation et le marqueur de données était présent. Worker et dossier temporaire disparus après fermeture. |

Le parcours **Modifier** a lancé une copie sous `%TEMP%\zanryo-worker-*\uninstall.exe`. Pendant la maintenance, le processus installé avait quitté et son fichier pouvait être ouvert en lecture-écriture exclusive. Les actions dans les fenêtres de worker ont été réalisées manuellement à la suite du lancement par les Paramètres, car l’outil de contrôle ne liste pas ces fenêtres.

Les essais complémentaires depuis l’exécutable GPUI extérieur au dossier installé ont validé les réinstallations beta.2 et beta.3, la mise à jour vers beta.3 et le refus de remplacement avec un fichier étranger. Le mutex synthétique a bloqué la réinitialisation. Après libération du mutex, **Vérifier** a levé le blocage, puis **Réinitialiser** a supprimé le marqueur synthétique tout en conservant le programme.

## Corrections locales

- L’écran **Options** affiche le répertoire réel dans la build de qualification. Le chemin avec espace et accent a été vérifié dans GPUI.
- L’inscription Windows utilise `kyaemma` pour `Publisher`. La valeur est vérifiée par le test de registre isolé et a été observée après la mise à jour depuis les Paramètres. Les crédits et les mentions de licence sont intacts.
- Les trois tests qui écrivent dans le coffre Windows utilisent un verrou commun dans le module de tests. Le code de production du coffre est inchangé.

## Tests automatisés

| Commande ou essai | Résultat observé |
| --- | --- |
| `cargo build --manifest-path app/src-tauri/Cargo.toml --locked --target x86_64-pc-windows-msvc` | `app.exe` compilé. |
| `cargo test --manifest-path app/src-tauri/Cargo.toml --locked --target x86_64-pc-windows-msvc --lib --test backend` | 33 tests unitaires et 104 tests backend réussis. 8 exécutions avec accès à une CLI ou au coffre réel laissées ignorées. |
| `codex::tests::codex_stops_descendants_on_timeout_and_cancellation` | 10 passages ciblés réussis en plus des suites. Après timeout et annulation, le descendant de la collecte ne peut plus écrire son marqueur. Le processus témoin continue. |
| `cargo test --manifest-path installer/Cargo.toml --locked --target x86_64-pc-windows-msvc` | 32 réussis, 1 ignoré (coffre réel), avec les corrections finales. |
| Même commande de test installeur avec `--features qualification` | 32 réussis, 1 ignoré, avec les corrections finales. |
| `cargo build --manifest-path installer/Cargo.toml --locked --target x86_64-pc-windows-msvc` | Installeur standard compilé. `--check-release` a validé le manifeste et le ZIP beta.2 pendant la qualification. |
| `cargo build --manifest-path installer/Cargo.toml --locked --features qualification --target x86_64-pc-windows-msvc` | Exécutable GPUI compilé et lancé. Les deux ZIP ont passé `--verify-release` avec signature, empreinte et extraction. Un premier ZIP contenant un PDB supplémentaire a été rejeté. La variante utilisée depuis les Paramètres a été liée avec le sous-système Windows GUI. |
| Depuis `app/`, `bun install --frozen-lockfile`, `bun run check`, `bun test tests/`, `bun run build` | Installation verrouillée et build réussis, 0 erreur ou avertissement Svelte, 78 tests réussis. |

### Investigation du coffre Windows

Le premier échec concernait `removes_data_credentials_and_keeps_the_unknown`. L’énumération finale retournait encore une entrée synthétique après la suppression. La suite suivante a réussi. Sur 30 exécutions de `data::tests::` à trois threads, une autre assertion a échoué. `refuses_while_zanryo_runs` voyait une seule entrée sur deux alors que le mutex interdisait la suppression. À un thread, 30 exécutions sur 30 ont réussi. Les fixtures utilisent des noms de service distincts, mais `CredEnumerateW` énumère le même coffre Windows. Ces résultats montrent une sensibilité aux opérations de test concurrentes. Le mécanisme interne de la première anomalie reste indéterminé.

Après sérialisation des trois tests, les 100 exécutions ciblées avec un lanceur à trois threads ont réussi. Le bilan est consigné dans `vault-repeat-after-summary.json`.

## Périmètre et preuves

La qualification porte sur les paquets synthétiques signés, le registre utilisateur et le système de fichiers Windows natifs. Le téléchargement public, le démarrage effectif après ouverture de session et les cas nécessitant des sessions CLI authentifiées ou le coffre réel sont hors des essais. Le fichier étranger et le marqueur de données sont restés dans le profil temporaire par conception.

Les journaux sont conservés dans le répertoire temporaire de qualification, notamment `gpui-lifecycle.jsonl`, les preuves `beta3-settings-*-verification.json` et les répétitions `vault-repeat*.log`.
