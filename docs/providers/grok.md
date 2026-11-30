# Grok Build / SuperGrok

Zanryo utilise la CLI officielle Grok Build et son extension interne ACP `_x.ai/billing`. Cette interface n'est pas un contrat public stable : une version de CLI peut ne pas l'exposer. Les collecteurs ne lancent aucune génération et refusent l'authentification API. L'identité vient du cache de la CLI (`_x.ai/auth/info`) ; sa correspondance avec la réponse de facturation n'est pas garantie par un identifiant dans cette réponse.

La mesure `creditUsagePercent` est un pourcentage utilisé. Si `isUnifiedBillingUser` est vrai, elle représente un seul pool partagé, sans quotas séparés par produit. Les crédits achetés restent distincts et ne sont pas convertis en pourcentage. Une valeur absente, une identité insuffisante ou une méthode absente produit une erreur plutôt qu'un zéro. Le type, la durée et le reset ne sont renseignés que si disponibles et interprétables.

La clé technique du quota inclus reste `grok_included`, même si l'indicateur de pool partagé est absent ou change, afin de ne pas créer une nouvelle série ou une alerte artificielle. Le statut partagé n'est pas déduit lorsqu'il n'est pas fourni.

La CLI utilise `GROK_HOME` pour son profil. Sur le Hub, ajoutez la source depuis Desktop (**Sources → Mon Hub**) : le Hub installe la CLI si besoin, lance `grok login --device-auth` dans le profil géré et affiche le code d’appareil, à saisir sur le site officiel xAI. Le Hub lit le quota inclus dès l’autorisation. Ne copiez pas la session Desktop. La collecte désactive l’auto-mise à jour de la CLI.

Références : [source officielle de facturation](https://github.com/xai-org/grok-build/blob/main/crates/codegen/xai-grok-shell/src/extensions/billing.rs), [authentification CLI](https://docs.x.ai/build/cli/reference), [limites SuperGrok](https://docs.x.ai/grok/faq).

Le 6 novembre 2026, une lecture autorisée sur Windows avec la CLI 1.0.41 n'a pas abouti : le profil utilisé par l'environnement courant n'annonçait pas de méthode de session en cache et la lecture de facturation était refusée. Aucun quota n'a pu être vérifié sur compte ; cela ne démontre pas l'absence d'une session dans un autre profil. Aucun parcours de connexion ni génération n'a été lancé. Le test de lecture réelle est marqué `ignored` et doit rester explicitement opt-in.

Le 10 novembre 2026, la CLI 1.0.41 a répondu à l’initialisation et à la demande d’état ACP sous Linux et Windows avec des profils neufs. Elle a renvoyé `methodId: null`, aucune identité et un refus de facturation `-32000`. Le collecteur distingue ce cas d’une méthode d’authentification API ou inconnue. Il lance ACP dans un dossier de travail vide pour éviter la configuration du projet courant.


Le 30 novembre 2026, une source Grok Build ajoutée depuis Desktop sur un Hub Docker neuf a fourni son quota hebdomadaire inclus (`grok_included/weekly`), collecté ensuite à la cadence du Hub. [Vérification](../complete-provider-proofs.md#vérification-du-30-novembre-2026)
