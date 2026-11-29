/** Only known collector codes are translated. Arbitrary server text is never rendered or copied. */
export interface Diagnostic { title: string; help: string; code: string }
export function collectionIssue(raw: string): Diagnostic {
  if (/^(CLI (Claude Code|Grok|Codex|native) absente|Exécutable agy indisponible|Claude Code CLI unavailable|cannot start grok|Impossible de démarrer (Grok|agy|la CLI Claude))/.test(raw))
    return { title: 'La CLI du fournisseur est introuvable.', help: 'Installez la CLI officielle sur la machine qui collecte et vérifiez son chemin dans la source.', code: 'provider_cli_missing' };
  if (/^(Connectez agy|Connectez Claude|Session Grok|Claude subscription session|Antigravity sign-in required|Grok authentication|Session (d’abonnement )?Claude)/.test(raw))
    return { title: 'La session d’abonnement doit être connectée.', help: 'Connectez-vous directement dans la CLI officielle sur cette machine. Une clé API ne remplace pas une session d’abonnement.', code: 'provider_auth_required' };
  // Une CLI plus récente que les versions validées n’est pas « à mettre à jour » : elle attend une version de Zanryo.
  if (/^Version Antigravity non validée/.test(raw))
    return { title: 'Cette version de la CLI n’est pas encore validée.', help: 'Zanryo ne lit les quotas qu’avec des versions vérifiées, pour ne rien afficher de faux. La CLI n’a pas besoin d’être mise à jour.', code: 'provider_version_unvalidated' };
  if (/^(Version Antigravity (non prise|trop ancienne)|Méthode (Grok|de lecture Claude)|Antigravity CLI version|Grok billing method|Réactivez les commandes slash|Antigravity slash commands)/.test(raw))
    return { title: 'La méthode de quotas n’est pas disponible.', help: 'Vérifiez la version et les réglages de la CLI. Aucune génération n’est utilisée pour estimer les quotas.', code: 'provider_method_unsupported' };
  if (/^(Aucun quota d’abonnement|Quota Grok indisponible|Pourcentage Grok indisponible|no (Antigravity|Grok)|Claude quota|Quotas Claude|Fenêtres Claude)/.test(raw))
    return { title: 'Aucun quota récent exploitable.', help: 'La dernière mesure valide est conservée. Les valeurs absentes, périmées ou non reconnues ne sont pas remplacées par zéro.', code: 'provider_quota_unavailable' };

  if (/^codex process ended or timed out$/.test(raw) || /^codex phase=(initialize|account|limits|verify|account_read|rate_limits|account_verify) error=(process_ended|timeout|eof)$/.test(raw) || /^(Délai de collecte dépassé|Collecte Codex interrompue)/.test(raw))
    return { title: 'Codex n’a pas terminé la lecture.', help: 'Le processus s’est arrêté ou le délai a expiré. Relancez une collecte ; si cela persiste, vérifiez le binaire et la session Codex.', code: 'codex_incomplete' };
  if (/^(cannot start codex app-server|Binaire Codex introuvable|Impossible de démarrer Codex|Codex introuvable)/.test(raw))
    return { title: 'Codex n’a pas pu démarrer.', help: 'Vérifiez le chemin du véritable exécutable dans les options de la source.', code: 'codex_start' };
  if (/^(identity unverified:|Compte\/workspace changé|Cette identité est déjà suivie|Identité.*non vérifi)/.test(raw))
    return { title: 'L’identité du compte doit être vérifiée.', help: 'La mesure n’a pas été attribuée. Vérifiez le compte connecté et créez une nouvelle source si le compte a changé.', code: 'identity_unverified' };
  if (/^Réglages modifiés ;/.test(raw))
    return { title: 'La source doit être revérifiée.', help: 'Les réglages ont changé. Une nouvelle collecte confirmera les quotas.', code: 'settings_changed' };
  if (/^codex phase=(initialize|account_before|rate_limits|account_after|account_verify) (error=(invalid_response|rpc_error|empty_response|write_error|scanner_error|process_ended|timeout)|adapter=(exec_attempt|sandbox_failure|network_failure))$/.test(raw))
    return { title: 'La lecture Codex n’a pas abouti.', help: 'Le collecteur n’a pas reçu de mesure exploitable. Vérifiez la session et la version du binaire Codex.', code: raw.replace(/[^a-z_= ]/g, '').slice(0, 120) };
  if (/^(no quota windows available|Aucun quota|Réponse.*invalide|invalid rate limit response)/.test(raw))
    return { title: 'Aucun quota exploitable n’a été reçu.', help: 'La source a répondu sans mesure compatible. La dernière valeur connue reste conservée.', code: 'quota_unavailable' };
  return { title: 'La collecte n’a pas abouti.', help: 'Le diagnostic reçu n’est pas reconnu. Il ne permet pas de conclure à un quota épuisé ou à un problème de connexion. Son contenu brut est masqué pour protéger les données du compte.', code: 'collection_unclassified' };
}
