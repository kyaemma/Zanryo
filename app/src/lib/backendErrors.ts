import { antigravityEligibilityMessages } from './diagnostics';
import { i18n } from './i18n.svelte';

/**
 * Le backend Rust et le Hub renvoient leurs erreurs en français. En anglais, elles sont traduites ici :
 * d’abord à l’identique, puis par motif pour celles qui contiennent une valeur (nombre, nom, chemin).
 * Une erreur inconnue reste telle quelle plutôt que de disparaître.
 */
const EXACT: Record<string, string> = {
  // antigravity.rs
  'Préférences Antigravity illisibles.': 'Antigravity preferences could not be read.',
  'Préférences Antigravity trop volumineuses.': 'Antigravity preferences are too large.',
  'Préférences Antigravity invalides.': 'Antigravity preferences are invalid.',
  'Connectez agy à votre compte Google avant de tester la source.':
    'Sign in to agy with your Google account before testing the source.',
  'Connectez agy via un compte Google pour lire les quotas d’abonnement.':
    'Sign in to agy with a Google account to read subscription quotas.',
  'Réactivez les commandes slash dans les préférences d’agy pour lire les quotas.':
    'Re-enable slash commands in agy preferences to read quotas.',
  'Fenêtre Antigravity invalide.': 'Antigravity quota window is invalid.',
  'Date de reset Antigravity invalide.': 'Antigravity reset date is invalid.',
  'Fenêtres Antigravity invalides ou dupliquées.': 'Antigravity quota windows are invalid or duplicated.',
  'Aucun quota d’abonnement Antigravity disponible.': 'No Antigravity subscription quota is available.',
  'Collecte Antigravity annulée.': 'Antigravity collection cancelled.',
  'Délai Antigravity dépassé. Vérifiez la connexion d’agy.': 'Antigravity timed out. Check the agy sign-in.',
  'Impossible de démarrer agy.': 'Could not start agy.',
  'Impossible d’isoler agy.': 'Could not isolate agy.',
  'Sortie agy indisponible.': 'agy output unavailable.',
  'Fin du processus agy inconnue.': 'agy process end status unknown.',
  'Lecture de la sortie agy impossible.': 'Could not read agy output.',
  'Sortie agy trop volumineuse.': 'agy output is too large.',
  'Exécutable agy indisponible.': 'agy executable unavailable.',
  'Profil Antigravity indisponible.': 'Antigravity profile unavailable.',
  'Répertoire de collecte Antigravity indisponible.': 'Antigravity collection folder unavailable.',
  'Empreinte Antigravity impossible.': 'Could not compute Antigravity fingerprint.',
  'Format de réponse Antigravity inconnu.': 'Unknown Antigravity response format.',
  'Antigravity a refusé la lecture des quotas.': 'Antigravity refused to read quotas.',
  'Réponse de quota Antigravity non reconnue.': 'Antigravity quota response not recognized.',
  'La commande Antigravity a échoué.': 'The Antigravity command failed.',
  'Antigravity CLI /usage : quotas déclarés, compte non fourni':
    'Antigravity CLI /usage: declared quotas, account not provided',

  // claude.rs
  'CLI Claude Code absente.': 'Claude Code CLI not found.',
  'Sélectionnez l’exécutable natif claude.exe.': 'Select the native claude.exe executable.',
  'Répertoire de travail Claude Code indisponible.': 'Claude Code working folder unavailable.',
  'Le profil Claude Code doit utiliser un chemin absolu.': 'The Claude Code profile must use an absolute path.',
  'Méthode de lecture Claude Code indisponible. Vérifiez la version de la CLI.':
    'Claude Code read method unavailable. Check the CLI version.',
  'Le compte Claude Code a changé pendant la collecte.': 'The Claude Code account changed during collection.',
  'Collecte Claude Code interrompue ou expirée.': 'Claude Code collection was interrupted or timed out.',
  'Impossible de démarrer la CLI Claude Code.': 'Could not start the Claude Code CLI.',
  'Canal Claude Code indisponible.': 'Claude Code channel unavailable.',
  'Écriture vers Claude Code impossible.': 'Could not write to Claude Code.',
  'Sortie Claude Code indisponible.': 'Claude Code output unavailable.',
  'Lecture Claude Code impossible.': 'Could not read from Claude Code.',
  'Réponse Claude Code trop volumineuse.': 'Claude Code response is too large.',
  'Fin du processus Claude Code indéterminée.': 'Claude Code process end status is unknown.',
  'Collecte Claude Code annulée.': 'Claude Code collection cancelled.',
  'Délai de collecte Claude Code dépassé.': 'Claude Code collection timed out.',
  'Processus Claude Code indisponible.': 'Claude Code process unavailable.',
  'Isolation du processus Claude Code indisponible.': 'Claude Code process isolation unavailable.',
  'Statut de connexion Claude Code illisible.': 'Claude Code sign-in status could not be read.',
  'Session d’abonnement Claude Code absente ou expirée.':
    'Claude Code subscription session is missing or expired.',
  'Compte et organisation Claude Code non vérifiables.':
    'Claude Code account and organization could not be verified.',
  'Empreinte Claude Code impossible.': 'Could not compute Claude Code fingerprint.',
  'Identité Claude Code invalide.': 'Claude Code identity is invalid.',
  'Protocole Claude Code invalide.': 'Claude Code protocol is invalid.',
  'Méthode de lecture Claude Code indisponible ou réponse ambiguë.':
    'Claude Code read method unavailable or response ambiguous.',
  'Réponse de quota Claude Code absente.': 'Claude Code quota response is missing.',
  'Identité de fenêtre Claude Code invalide.': 'Claude Code window identity is invalid.',
  'Réponse de quota Claude Code invalide.': 'Claude Code quota response is invalid.',
  'Ce profil Claude Code ne fournit pas d’accès aux quotas d’abonnement.':
    'This Claude Code profile does not provide access to subscription quotas.',
  'Aucune fenêtre d’abonnement Claude Code récente disponible.':
    'No recent Claude Code subscription window is available.',
  'Fenêtres Claude Code dupliquées ou trop nombreuses.': 'Claude Code windows are duplicated or too many.',
  'Fenêtre de quota Claude Code invalide.': 'Claude Code quota window is invalid.',
  'Aucune fenêtre d’abonnement Claude Code exploitable.': 'No usable Claude Code subscription window.',
  'Claude Code : contrôle get_usage, réponse structurée récente':
    'Claude Code: get_usage check, recent structured response',

  // codex.rs
  'Lecture Codex impossible.': 'Could not read from Codex.',
  'Réponse Codex absente ou trop volumineuse.': 'Codex response is missing or too large.',
  'Protocole Codex invalide.': 'Codex protocol is invalid.',
  'Codex refuse la lecture : vérifiez la session existante et la version de la CLI.':
    'Codex refused the read: check the existing session and the CLI version.',
  'Réponse Codex vide.': 'Codex response is empty.',
  'Trop de notifications Codex ; lecture abandonnée.': 'Too many Codex notifications; read abandoned.',
  'Requête Codex invalide.': 'Codex request is invalid.',
  'Écriture Codex impossible.': 'Could not write to Codex.',
  'Shim shell non pris en charge. Choisissez le vrai codex.exe de l’installation, pas codex.cmd/.bat/.ps1.':
    'Shell shim not supported. Choose the real codex.exe from the installation, not codex.cmd/.bat/.ps1.',
  'CLI Codex absente : installez-la puis sélectionnez le binaire natif dans la source. Aucune connexion automatique.':
    'Codex CLI not found: install it, then select the native binary in the source. No automatic sign-in.',
  'Session ChatGPT Codex absente (ou compte API). Authentifiez la CLI vous-même avant de rafraîchir.':
    'ChatGPT Codex session missing (or API account). Sign in to the CLI yourself before refreshing.',
  'Identité non vérifiable : compte et workspace requis (champ expérimental workspaceRouting).':
    'Identity could not be verified: account and workspace required (experimental workspaceRouting field).',
  'Identité invalide.': 'Identity is invalid.',
  'Buckets Codex invalides.': 'Codex buckets are invalid.',
  'Quota Codex invalide.': 'Codex quota is invalid.',
  'Bucket historique ambigu.': 'Legacy bucket is ambiguous.',
  'Identité de bucket invalide.': 'Bucket identity is invalid.',
  'Date de reset invalide.': 'Reset date is invalid.',
  'Fenêtre Codex invalide.': 'Codex window is invalid.',
  'Aucune fenêtre de quota d’abonnement exploitable (ou trop de fenêtres).':
    'No usable subscription quota window (or too many windows).',
  'Impossible de démarrer Codex. Vérifiez le chemin du binaire natif et ses permissions.':
    'Could not start Codex. Check the native binary path and its permissions.',
  'Codex stdin indisponible.': 'Codex stdin unavailable.',
  'Codex stdout indisponible.': 'Codex stdout unavailable.',
  'Identité modifiée pendant la lecture ; mesure refusée.':
    'Identity changed during the read; measurement refused.',
  'Le workspace des quotas ne correspond pas au compte actif ; mesure refusée.':
    'The quota workspace does not match the active account; measurement refused.',
  'Collecte annulée à la fermeture.': 'Collection cancelled on close.',
  'Délai de collecte Codex dépassé ; dernière mesure conservée.':
    'Codex collection timed out; last measurement kept.',

  // collectors.rs
  'Fournisseur non pris en charge.': 'Provider not supported.',
  'Fournisseur inconnu.': 'Unknown provider.',
  'Choisissez l’exécutable natif, pas un script shell.': 'Choose the native executable, not a shell script.',
  'CLI trouvée. La connexion et les quotas seront vérifiés lors de la lecture.':
    'CLI found. Sign-in and quotas will be checked when read.',
  'CLI native absente. Installez le fournisseur puis indiquez son exécutable dans les options avancées.':
    'Native CLI not found. Install the provider, then enter its executable in advanced options.',
  'CLI native absente : installez-la et connectez-la vous-même.':
    'Native CLI not found: install it and sign in yourself.',

  // grok.rs
  'Requête Grok invalide.': 'Grok request is invalid.',
  'Écriture Grok impossible.': 'Could not write to Grok.',
  'Lecture Grok impossible.': 'Could not read from Grok.',
  'Réponse Grok absente ou trop volumineuse.': 'Grok response is missing or too large.',
  'Protocole Grok invalide.': 'Grok protocol is invalid.',
  'Méthode Grok non prise en charge par cette version.': 'Grok method not supported by this version.',
  'Lecture Grok refusée : vérifiez la session et la version CLI.':
    'Grok read refused: check the session and CLI version.',
  'Réponse Grok vide.': 'Grok response is empty.',
  'Trop de notifications Grok.': 'Too many Grok notifications.',
  'Session Grok.com absente ou expirée dans ce profil.': 'Grok.com session missing or expired in this profile.',
  'Session Grok.com requise ; authentification API ou inconnue refusée.':
    'Grok.com session required; API or unknown authentication refused.',
  'Identité Grok indisponible.': 'Grok identity unavailable.',
  'Identité Grok invalide.': 'Grok identity is invalid.',
  'Quota Grok indisponible.': 'Grok quota unavailable.',
  'Pourcentage Grok indisponible ou invalide.': 'Grok percentage unavailable or invalid.',
  'Fenêtre Grok invalide.': 'Grok window is invalid.',
  'Choisissez le binaire Grok natif, pas un script shell.': 'Choose the native Grok binary, not a shell script.',
  'CLI Grok absente : installez-la et authentifiez-la vous-même.':
    'Grok CLI not found: install it and sign in yourself.',
  'Exécutable Grok Build indisponible.': 'Grok Build executable unavailable.',
  'Répertoire de collecte Grok indisponible.': 'Grok collection folder unavailable.',
  'Impossible de démarrer Grok.': 'Could not start Grok.',
  'Isolation du processus Grok indisponible.': 'Grok process isolation unavailable.',
  'Grok stdin indisponible.': 'Grok stdin unavailable.',
  'Grok stdout indisponible.': 'Grok stdout unavailable.',
  'Identité Grok modifiée pendant la collecte.': 'Grok identity changed during collection.',
  'Collecte Grok annulée.': 'Grok collection cancelled.',
  'Délai Grok dépassé.': 'Grok timed out.',
  'Grok Build ACP _x.ai/billing : quota inclus, crédits achetés exclus':
    'Grok Build ACP _x.ai/billing: included quota, purchased credits excluded',

  // hub.rs
  'URL Hub invalide.': 'Hub URL is invalid.',
  'Hub : URL d’origine requise, sans chemin, identifiants, paramètres ou fragment.':
    'Hub: origin URL required, without path, credentials, parameters or fragment.',
  'HTTPS requis. HTTP exige une adresse localhost/IP privée et une acceptation explicite du risque.':
    'HTTPS required. HTTP requires a localhost or private IP address and explicit acceptance of the risk.',
  'Échec de l’autorisation sur le Hub.': 'Authorization failed on the Hub.',
  'Réponse Hub incompatible avec le contrat attendu.': 'Hub response does not match the expected contract.',
  'État de préparation Hub incompatible.': 'Hub setup state is incompatible.',
  'État de connexion Hub incompatible.': 'Hub sign-in state is incompatible.',
  'Instructions de connexion fournisseur non reconnues.': 'Provider sign-in instructions not recognized.',
  'Réglages de source Hub incompatibles.': 'Hub source settings are incompatible.',
  'Source Hub incompatible.': 'Hub source is incompatible.',
  'ID de source Hub invalide.': 'Hub source ID is invalid.',
  'Identifiant de source Hub invalide.': 'Hub source identifier is invalid.',
  'Liste de fournisseurs incompatible.': 'Provider list is incompatible.',
  'Fournisseur Hub incompatible.': 'Hub provider is incompatible.',
  'Source fournisseur invalide.': 'Provider source is invalid.',
  'Action de connexion inconnue.': 'Unknown sign-in action.',
  'Code à usage unique invalide.': 'One-time code is invalid.',
  'Réglages de collecte invalides.': 'Collection settings are invalid.',
  'Action inconnue.': 'Unknown action.',
  'Capacités du Hub incompatibles.': 'Hub capabilities are incompatible.',
  'Source Hub invalide.': 'Hub source is invalid.',
  'Client TLS Hub indisponible.': 'Hub TLS client unavailable.',
  'Clé Hub absente ou invalide (zry_…).': 'Hub key missing or invalid (zry_…).',
  'Route Hub invalide.': 'Hub route is invalid.',
  'Hub : délai dépassé.': 'Hub: timed out.',
  'Hub indisponible ou certificat TLS invalide.': 'Hub unavailable or TLS certificate invalid.',
  'Hub : statut de réponse inattendu.': 'Hub: unexpected response status.',
  'Hub 400 : requête ou réglages invalides.': 'Hub 400: request or settings invalid.',
  'Hub 401 : clé invalide ou révoquée.': 'Hub 401: key invalid or revoked.',
  'Hub 404 : source introuvable.': 'Hub 404: source not found.',
  'Hub 408 : délai dépassé ; réessayez plus tard.': 'Hub 408: timed out; try again later.',
  'Hub 429 : trop de requêtes ; réessayez plus tard.': 'Hub 429: too many requests; try again later.',
  'Une connexion ou une lecture est en cours pour cette source : réessayez dans un instant.':
    'A sign-in or read is already running for this source: try again shortly.',
  'Ce fournisseur exige un nouveau profil pour se reconnecter. Mettez cette source en pause puis ajoutez une nouvelle source.':
    'This provider needs a new profile to sign in again. Pause this source, then add a new source.',
  'Hub 409 : conflit ou opération impossible dans l’état actuel.':
    'Hub 409: conflict or operation not possible in the current state.',
  'Hub : redirection refusée pour protéger la clé Bearer.':
    'Hub: redirect refused to protect the Bearer key.',
  'Hub 4xx : requête refusée ; vérifiez le contrat et la configuration.':
    'Hub 4xx: request refused; check the contract and configuration.',
  'Hub : erreur serveur temporaire.': 'Hub: temporary server error.',
  'Réponse Hub interrompue ou délai dépassé.': 'Hub response interrupted or timed out.',
  'Réponse Hub trop volumineuse.': 'Hub response is too large.',
  'Requête Hub annulée.': 'Hub request cancelled.',
  'Libellé de source Hub invalide.': 'Hub source label is invalid.',
  'Ce Hub ne prend pas en charge le choix du format Discord. Aucun réglage modifié.':
    'This Hub does not support choosing the Discord format. No setting changed.',
  'Réglages d’alerte invalides.': 'Alert settings are invalid.',
  'Le Hub n’a pas confirmé le format Discord demandé. Relisez ses réglages.':
    'The Hub did not confirm the requested Discord format. Review its settings.',
  'Ce Hub ne prend pas en charge les règles par source.': 'This Hub does not support per-source rules.',
  'Règle de source invalide.': 'Source rule is invalid.',
  'Règles Hub invalides.': 'Hub rules are invalid.',
  'Ce Hub ne propose pas de chronologie persistante.': 'This Hub does not provide a persistent timeline.',
  'Chronologie Hub invalide.': 'Hub timeline is invalid.',
  'Ce Hub ne propose pas le test d’envoi. Mettez-le à jour pour l’utiliser.':
    'This Hub does not offer send testing. Update it to use this.',
  'Cette destination n’est pas configurée sur le Hub.': 'This destination is not configured on the Hub.',
  'Requête acceptée par le fournisseur via le Hub. La lecture du message n’est pas confirmée.':
    'Request accepted by the provider through the Hub. Message delivery is not confirmed.',
  'Réglages d’alerte du Hub indisponibles.': 'Hub alert settings unavailable.',
  'Hub 400 : requête de test invalide.': 'Hub 400: test request invalid.',
  'Mesures Hub invalides ; lecture refusée.': 'Hub measurements are invalid; read refused.',
  'Historique Hub invalide ; lecture refusée.': 'Hub history is invalid; read refused.',
  'Observation locale invalide ; envoi refusé.': 'Local observation is invalid; send refused.',
  'Observation locale invalide.': 'Local observation is invalid.',
  'Hub : observation non acceptée.': 'Hub: observation not accepted.',
  'Coffre système indisponible ; clé temporaire possible.':
    'System vault unavailable; a temporary key is possible.',
  'Coffre système inaccessible ; saisissez une clé temporaire ou réessayez le coffre.':
    'System vault inaccessible; enter a temporary key or try the vault again.',
  'Coffre non pris en charge ; clé temporaire uniquement.': 'Vault not supported; temporary key only.',
  'Coffre système indisponible.': 'System vault unavailable.',
  'Écriture/suppression de la clé dans le coffre impossible. Aucun repli en clair.':
    'Could not write or delete the key in the vault. No plain-text fallback.',
  'Coffre non pris en charge.': 'Vault not supported.',
  'Session fournisseur absente ou expirée. Connectez ce profil depuis cette fenêtre.':
    'Provider session missing or expired. Sign in to this profile from this window.',
  'CLI fournisseur indisponible. Vérifiez sa préparation dans les sources du Hub.':
    'Provider CLI unavailable. Check its setup in the Hub sources.',
  'Cette version de la CLI ne fournit pas la méthode de quotas attendue.':
    'This CLI version does not provide the expected quota method.',
  'L’identité du compte est différente, indisponible ou déjà suivie. Utilisez une source distincte pour un autre compte.':
    'The account identity is different, unavailable or already tracked. Use a separate source for another account.',
  'Une opération est déjà en cours sur ce profil. Réessayez dans une minute.':
    'An operation is already running on this profile. Try again in a minute.',
  'Aucun quota récent exploitable. La session peut être connectée sans que le fournisseur expose ses quotas ; la dernière mesure est conservée.':
    'No usable recent quota. The session may be signed in without the provider exposing its quotas; the last measurement is kept.',
  'Session fournisseur absente ou expirée. Reconnectez la CLI directement sur le Hub.':
    'Provider session missing or expired. Sign in to the CLI directly on the Hub.',
  'CLI fournisseur absente ou impossible à démarrer sur le Hub.':
    'Provider CLI missing or cannot start on the Hub.',
  'Version ou méthode de collecte non prise en charge par le fournisseur.':
    'Version or collection method not supported by the provider.',
  'Identité du compte modifiée, indisponible ou déjà suivie. Vérifiez le profil du Hub.':
    'Account identity changed, unavailable or already tracked. Check the profile on the Hub.',
  'Une lecture est déjà en cours pour ce profil. Réessayez dans une minute.':
    'A read is already running for this profile. Try again in a minute.',
  'Aucun quota récent exploitable. Vérifiez la connexion et la version de la CLI sur le Hub ; les dernières données sont conservées.':
    'No usable recent quota. Check the sign-in and CLI version on the Hub; the latest data is kept.',

  // model.rs
  'Configuration invalide : version 1, intervalle 5–1440 min, timeout 1–60 s, 32 sources maximum.':
    'Invalid configuration: version 1, interval 5–1440 min, timeout 1–60 s, 32 sources maximum.',
  'Source invalide : identifiant unique, libellé 1–120 octets et CODEX_HOME absolu requis.':
    'Invalid source: unique ID, label 1–120 bytes and an absolute CODEX_HOME required.',
  'URL du Hub requise.': 'Hub URL required.',
  'Fichier de données invalide ou version inconnue ; original conservé.':
    'Invalid data file or unknown version; original kept.',
  'Enregistrements dupliqués ; original conservé.': 'Duplicate records; original kept.',
  'Alias dupliqués ; original conservé.': 'Duplicate aliases; original kept.',

  // notifications.rs
  'Limite d’envoi atteinte. Attendez avant de relancer le test.':
    'Send limit reached. Wait before running the test again.',
  'Envoi non confirmé. Le fournisseur peut avoir reçu le message ; aucun nouvel essai automatique.':
    'Delivery not confirmed. The provider may have received the message; no automatic retry.',
  'Requête acceptée par le fournisseur. La lecture du message n’est pas confirmée.':
    'Request accepted by the provider. Message delivery is not confirmed.',
  'Réglages de notifications invalides.': 'Notification settings are invalid.',
  'Destination invalide : webhook Discord HTTPS exact, ou jeton et chat Telegram valides requis.':
    'Invalid destination: an exact HTTPS Discord webhook, or a valid Telegram token and chat, is required.',
  'Destination du coffre invalide.': 'Vault destination is invalid.',
  'Destination du coffre incompatible.': 'Vault destination is incompatible.',
  'Transport de notifications indisponible.': 'Notification transport unavailable.',
  'Destination absente du coffre.': 'Destination missing from the vault.',
  'Destination inaccessible dans le coffre. Saisissez de nouveau son secret.':
    'Destination cannot be accessed in the vault. Enter its secret again.',

  // runtime.rs
  'Stockage protégé après erreur de lecture : réparez le fichier conservé puis relancez l’application.':
    'Storage protected after a read error: repair the kept file, then restart the app.',
  'Clé invalide : format zry_ suivi de 43 caractères attendu.':
    'Invalid key: expected the zry_ format followed by 43 characters.',
  'Stockage en lecture seule ; clé non modifiée.': 'Storage is read-only; key not changed.',
  'Enregistrez d’abord l’URL du Hub avant de mémoriser sa clé.':
    'Save the Hub URL first before remembering its key.',
  'Clé temporaire en mémoire : elle sera perdue à la fermeture.':
    'Temporary key in memory: it will be lost when the app closes.',
  'Confirmation explicite requise avant remplacement.': 'Explicit confirmation required before replacing.',
  'Libellé invalide : 1 à 120 octets, sans caractère de contrôle.':
    'Invalid label: 1 to 120 bytes, without control characters.',
  'Configuration remplacée depuis l’ouverture de ce réglage ; réessayez.': 'The configuration was replaced while these settings were open. Try again.',
  'Source inconnue.': 'Unknown source.',
  'Une autre source locale porte déjà ce nom.': 'Another local source already has this name.',
  'Connexion Hub requise pour nommer ses sources.': 'Hub sign-in required to name its sources.',
  'Source Hub inconnue : relisez le Hub puis réessayez.': 'Unknown Hub source: reload the Hub, then try again.',
  'Une autre source du Hub porte déjà ce nom.': 'Another Hub source already has this name.',
  'Stockage en lecture seule ; collecte suspendue.': 'Storage is read-only; collection paused.',
  'Source désactivée.': 'Source disabled.',
  'Collecte déjà en cours pour cette source.': 'Collection already running for this source.',
  'Compte/workspace changé : mesure refusée. Créez une nouvelle source pour ce compte.':
    'Account/workspace changed: measurement refused. Create a new source for this account.',
  'Cette identité est déjà suivie par une autre source : ce n’est pas un abonnement indépendant.':
    'This identity is already tracked by another source: it is not an independent subscription.',
  'Source inconnue ou règle incompatible.': 'Unknown source or incompatible rule.',
  'Stockage en lecture seule ; destination inchangée.': 'Storage is read-only; destination unchanged.',
  'Destination non configurée ou coffre inaccessible.': 'Destination not configured or vault inaccessible.',
  'Connexion Hub désactivée.': 'Hub sign-in disabled.',
  'Clé Hub requise.': 'Hub key required.',
  'Configuration Hub modifiée pendant la requête ; résultat ignoré.':
    'Hub configuration changed during the request; result ignored.',
  'Hub occupé ou stockage en lecture seule.': 'Hub busy or storage is read-only.',
  'Réglages modifiés ; rafraîchissez pour revérifier cette source.':
    'Settings changed; refresh to check this source again.',
  'Source liée à une collecte autonome du Hub ; ancien envoi suspendu pour éviter les doublons.':
    'Source linked to an autonomous Hub collection; old send paused to avoid duplicates.',
  'Ancienne destination non supprimée du coffre ; elle n’est plus référencée.':
    'Old destination not removed from the vault; it is no longer referenced.',
  'File de sync pleine (100) ; nouvelle mesure conservée localement uniquement. Videz la file si nécessaire.':
    'Sync queue full (100); new measurement kept locally only. Clear the queue if needed.',
  'Configuration importée trop volumineuse (128 Kio maximum).':
    'Imported configuration is too large (128 KiB maximum).',
  'JSON de configuration invalide, inconnu ou contenant des champs non autorisés.':
    'Invalid configuration JSON, unknown, or containing unauthorized fields.',

  // storage.rs
  'Lecture des données impossible ; fichier conservé.': 'Could not read data; file kept.',
  'Données inaccessibles ou trop volumineuses ; fichier conservé.':
    'Data inaccessible or too large; file kept.',
  'JSON corrompu ; fichier conservé. Sauvegardez et réparez zanryo-v1.json avant de relancer.':
    'Corrupt JSON; file kept. Back up and repair zanryo-v1.json before restarting.',
  'Répertoire de données absent.': 'Data folder missing.',
  'Création du répertoire de données impossible.': 'Could not create the data folder.',
  'Protection du répertoire impossible.': 'Could not protect the folder.',
  'Création du fichier temporaire impossible.': 'Could not create the temporary file.',
  'Sérialisation des données impossible.': 'Could not serialize data.',
  'Écriture des données impossible.': 'Could not write data.',
  'Remplacement atomique impossible ; données précédentes conservées.':
    'Atomic replacement failed; previous data kept.',

  // lib.rs
  'Aucune connexion navigateur en attente.': 'No browser sign-in pending.',
  'Impossible d’ouvrir le navigateur système.': 'Could not open the system browser.',
  'Export impossible.': 'Export failed.',
  'Dossier Téléchargements introuvable.': 'Downloads folder not found.',
  'Écriture de l’export impossible dans Téléchargements.': 'Could not write the export to Downloads.',
  'Cet export n’existe plus : il a été déplacé ou supprimé.':
    'This export no longer exists: it was moved or deleted.',
  'Fichier d’export inconnu.': 'Unknown export file.',
  'Impossible d’ouvrir l’explorateur.': 'Could not open File Explorer.',
  'Impossible d’ouvrir le dossier.': 'Could not open the folder.',

  // activity.rs
  'Chronologie locale invalide ; original conservé.': 'Invalid local timeline; original kept.',
};

/** Motifs : `$1`, `$2`… reprennent les groupes capturés. */
const PATTERNS: [RegExp, string][] = [
  // antigravity.rs, version_error
  [
    /^Version Antigravity trop ancienne \(agy (.+?)\)\. Zanryo exige agy (.+?) ou plus récent\.$/,
    'Antigravity version too old (agy $1). Zanryo requires agy $2 or newer.',
  ],
  [
    /^Version Antigravity non validée \(agy (.+?)\)\. Zanryo a validé agy (.+?) à (.+?)\.$/,
    'Antigravity version not validated (agy $1). Zanryo validated agy $2 to $3.',
  ],
  [
    /^Version Antigravity non validée\. Zanryo a validé agy (.+?) à (.+?)\.$/,
    'Antigravity version not validated. Zanryo validated agy $1 to $2.',
  ],
];

export function translateError(text: string): string {
  if (text === antigravityEligibilityMessages.fr || text === antigravityEligibilityMessages.en)
    return antigravityEligibilityMessages[i18n.locale];
  if (i18n.locale !== 'en') return text;
  const exact = EXACT[text];
  if (exact) return exact;
  for (const [pattern, english] of PATTERNS) if (pattern.test(text)) return text.replace(pattern, english);
  return text;
}
