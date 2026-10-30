# Zanryo Desktop — inventaire visuel V0.2

Captures du 30 octobre 2026, réalisées dans la fenêtre native Tauri sous Windows (1122 × 782 px), avec un identifiant d’application de test distinct et un stockage séparé. « Réel » désigne un écran de l’application sans données fictives injectées ; « simulé » indique un état ou des données de test. Aucune capture ne représente les données de l’utilisateur.

| Fichier | Écran ou état | Nature |
|---|---|---|
| 01-onboarding-choix.png | Choix Application seule / Avec un Hub | Réel |
| 02-onboarding-local.png | Onboarding : source locale | Réel |
| 03-onboarding-local-avance.png | Onboarding : options locales avancées | Réel |
| 04-onboarding-hub-adresse.png | Onboarding : adresse du Hub | Réel |
| 05-onboarding-hub-avertissement-http-simule.png | Onboarding : avertissement HTTP, adresse locale de test | Simulé |
| 06-onboarding-hub-cle.png | Onboarding : formulaire de clé vide | Réel |
| 07-apercu-vide.png | Aperçu sans source ni mesure | Réel |
| 08-sources-locales-vide.png | Liste vide et ajout d’une source | Réel |
| 09-sources-locales-ajout-avance.png | Ajout : options avancées | Réel |
| 10-source-test-ajoutee.png | Source ajoutée, sans mesure, notification de succès | Simulé |
| 11-source-test-erreur-modification.png | Source en erreur et options de modification | Simulé |
| 12-apercu-erreur-simulee.png | Aperçu : erreur de collecte | Simulé |
| 13-hub-connexion-haut.png | Hub : connexion et adresse de test | Simulé |
| 14-hub-connexion-bas.png | Hub : clé vide et test de connexion indisponible | Simulé |
| 15-hub-sources-deconnecte.png | Sources du Hub : état déconnecté | Simulé |
| 16-hub-alertes-deconnecte.png | Alertes : état déconnecté | Simulé |
| 17-reglages-haut.png | Affichage, collecte et file de synchronisation | Simulé |
| 18-reglages-anneaux.png | Préférence visuelle : anneaux | Simulé |
| 19-reglages-import-export.png | File de synchronisation et import/export | Simulé |
| 20-reglages-export-prepare-simule.png | Export préparé et notification | Simulé |
| 21-import-erreur-simulee.png | Import JSON invalide et notification d’erreur | Simulé |
| 22-confirmation-retrait-source.png | Dialogue de retrait d’une source de test | Simulé |
| 23-apercu-anneaux-simules.png | Quotas fictifs, jauges en anneaux | Simulé |
| 24-apercu-barres-simulees.png | Mêmes quotas fictifs, jauges en barres | Simulé |
| 25-apercu-perime-simule.png | Mesure fictive périmée | Simulé |

La source de test pointe vers un exécutable inexistant ; les quotas des trois dernières captures ont été fabriqués dans le stockage isolé. L’adresse Hub est une adresse locale fictive et aucune clé n’a été saisie. L’application et son interface n’ont pas été modifiées.

## Limites

L’animation de démarrage n’a pas été saisie. Les écrans de réussite et d’échec du parcours de connexion Hub, les sources Hub connectées, le parcours Device Code et les formulaires Discord/Telegram n’ont pas été couverts : ils demandent une connexion Hub valide ou une simulation de service non réalisée. La réussite d’une collecte locale et l’aperçu de confirmation d’un import valide n’ont pas été capturés. Aucun compte réel ni service externe n’a été sollicité.
