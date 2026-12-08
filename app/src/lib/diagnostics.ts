import { i18n, tr } from './i18n.svelte';

const antigravityEligibility = {
  fr: {
    title: 'Accès à Antigravity refusé.',
    help: "Vérifiez l'état de votre compte Google dans l'application officielle Antigravity, puis relancez la collecte.",
  },
  en: {
    title: 'Access to Antigravity denied.',
    help: 'Check the status of your Google account in the official Antigravity app, then retry collection.',
  },
};

export const antigravityEligibilityMessages = {
  fr: `${antigravityEligibility.fr.title} ${antigravityEligibility.fr.help}`,
  en: `${antigravityEligibility.en.title} ${antigravityEligibility.en.help}`,
};

/** Only known collector codes are translated. Arbitrary server text is never rendered or copied. */
export interface Diagnostic { title: string; help: string; code: string }
export function collectionIssue(raw: string): Diagnostic {
  if (raw === antigravityEligibilityMessages.fr || raw === antigravityEligibilityMessages.en)
    return { ...antigravityEligibility[i18n.locale], code: 'antigravity_eligibility_denied' };
  if (/^(CLI (Claude Code|Grok|Codex|native) absente|Exécutable agy indisponible|Claude Code CLI unavailable|cannot start grok|Impossible de démarrer (Grok|agy|la CLI Claude))/.test(raw))
    return { title: tr('La CLI du fournisseur est introuvable.', 'The provider CLI was not found.'), help: tr('Installez la CLI officielle sur la machine qui collecte et vérifiez son chemin dans la source.', 'Install the official CLI on the machine that collects, and check its path in the source.'), code: 'provider_cli_missing' };
  if (/^(Connectez agy|Connectez Claude|Session Grok|Claude subscription session|Antigravity sign-in required|Grok authentication|Session (d’abonnement )?Claude)/.test(raw))
    return { title: tr('La session d’abonnement doit être connectée.', 'The subscription session must be signed in.'), help: tr('Connectez-vous directement dans la CLI officielle sur cette machine. Une clé API ne remplace pas une session d’abonnement.', 'Sign in directly in the official CLI on this machine. An API key does not replace a subscription session.'), code: 'provider_auth_required' };
  // Une CLI plus récente que les versions validées n’est pas « à mettre à jour » : elle attend une version de Zanryo.
  if (/^Version Antigravity non validée/.test(raw))
    return { title: tr('Cette version de la CLI n’est pas encore validée.', 'This CLI version is not validated yet.'), help: tr('Zanryo ne lit les quotas qu’avec des versions vérifiées, pour ne rien afficher de faux. La CLI n’a pas besoin d’être mise à jour.', 'Zanryo only reads quotas with verified versions, so it never shows false figures. The CLI does not need to be updated.'), code: 'provider_version_unvalidated' };
  if (/^(Version Antigravity (non prise|trop ancienne)|Méthode (Grok|de lecture Claude)|Antigravity CLI version|Grok billing method|Réactivez les commandes slash|Antigravity slash commands)/.test(raw))
    return { title: tr('La méthode de quotas n’est pas disponible.', 'The quota method is not available.'), help: tr('Vérifiez la version et les réglages de la CLI. Aucune génération n’est utilisée pour estimer les quotas.', 'Check the CLI version and settings. No generation is used to estimate quotas.'), code: 'provider_method_unsupported' };
  if (/^(Aucun quota d’abonnement|Quota Grok indisponible|Pourcentage Grok indisponible|no (Antigravity|Grok)|Claude quota|Quotas Claude|Fenêtres Claude)/.test(raw))
    return { title: tr('Aucun quota récent exploitable.', 'No recent usable quota.'), help: tr('La dernière mesure valide est conservée. Les valeurs absentes, périmées ou non reconnues ne sont pas remplacées par zéro.', 'The last valid reading is kept. Missing, outdated or unrecognized values are not replaced by zero.'), code: 'provider_quota_unavailable' };

  if (/^codex process ended or timed out$/.test(raw) || /^codex phase=(initialize|account|limits|verify|account_read|rate_limits|account_verify) error=(process_ended|timeout|eof)$/.test(raw) || /^(Délai de collecte dépassé|Collecte Codex interrompue)/.test(raw))
    return { title: tr('Codex n’a pas terminé la lecture.', 'Codex did not finish reading.'), help: tr('Le processus s’est arrêté ou le délai a expiré. Relancez une collecte ; si cela persiste, vérifiez le binaire et la session Codex.', 'The process stopped or timed out. Start a new collection; if it persists, check the Codex binary and session.'), code: 'codex_incomplete' };
  if (/^(cannot start codex app-server|Binaire Codex introuvable|Impossible de démarrer Codex|Codex introuvable)/.test(raw))
    return { title: tr('Codex n’a pas pu démarrer.', 'Codex could not start.'), help: tr('Vérifiez le chemin du véritable exécutable dans les options de la source.', 'Check the path to the actual executable in the source options.'), code: 'codex_start' };
  if (/^(identity unverified:|Compte\/workspace changé|Cette identité est déjà suivie|Identité.*non vérifi)/.test(raw))
    return { title: tr('L’identité du compte doit être vérifiée.', 'The account identity must be verified.'), help: tr('La mesure n’a pas été attribuée. Vérifiez le compte connecté et créez une nouvelle source si le compte a changé.', 'The reading was not assigned. Check the signed-in account, and create a new source if the account changed.'), code: 'identity_unverified' };
  if (/^Réglages modifiés ;/.test(raw))
    return { title: tr('La source doit être revérifiée.', 'The source must be checked again.'), help: tr('Les réglages ont changé. Une nouvelle collecte confirmera les quotas.', 'The settings changed. A new collection will confirm the quotas.'), code: 'settings_changed' };
  if (/^codex phase=(initialize|account_before|rate_limits|account_after|account_verify) (error=(invalid_response|rpc_error|empty_response|write_error|scanner_error|process_ended|timeout)|adapter=(exec_attempt|sandbox_failure|network_failure))$/.test(raw))
    return { title: tr('La lecture Codex n’a pas abouti.', 'The Codex reading did not succeed.'), help: tr('Le collecteur n’a pas reçu de mesure exploitable. Vérifiez la session et la version du binaire Codex.', 'The collector received no usable reading. Check the session and the Codex binary version.'), code: raw.replace(/[^a-z_= ]/g, '').slice(0, 120) };
  if (/^(no quota windows available|Aucun quota|Réponse.*invalide|invalid rate limit response)/.test(raw))
    return { title: tr('Aucun quota exploitable n’a été reçu.', 'No usable quota was received.'), help: tr('La source a répondu sans mesure compatible. La dernière valeur connue reste conservée.', 'The source replied with no compatible reading. The last known value is kept.'), code: 'quota_unavailable' };
  return { title: tr('La collecte n’a pas abouti.', 'The collection did not succeed.'), help: tr('Le diagnostic reçu n’est pas reconnu. Il ne permet pas de conclure à un quota épuisé ou à un problème de connexion. Son contenu brut est masqué pour protéger les données du compte.', 'The diagnostic received is not recognized. It does not show that a quota is used up or that there is a connection problem. Its raw content is hidden to protect account data.'), code: 'collection_unclassified' };
}
