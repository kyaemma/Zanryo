import { collectionIssue } from './diagnostics';
import type { QuotaSource } from './model';
import { providerOf } from './providers';
import { tr } from './i18n.svelte';

/**
 * Ce que l’utilisatrice doit comprendre d’une source, au-delà de la fraîcheur (`Health`) :
 * une source enregistrée n’est pas une source qui collecte, une CLI trouvée n’est pas un compte
 * connecté, et un compte qui répond ne garantit pas qu’un quota est lisible. Chaque état porte
 * une prochaine action honnête ; aucun ne prétend davantage que ce que le collecteur a prouvé.
 */
export type StageKind =
  | 'ok' // Collecte fonctionnelle, mesure récente.
  | 'stale' // Mesure conservée mais ancienne.
  | 'reading' // Première lecture en cours.
  | 'waiting' // Enregistrée, aucune lecture encore tentée.
  | 'cli' // CLI ou exécutable du fournisseur introuvable.
  | 'auth' // Session d’abonnement à connecter ou renouveler.
  | 'quota' // Le fournisseur répond, mais sans quota exploitable.
  | 'method' // Version ou réglage de la CLI incompatible.
  | 'identity' // Compte à revérifier.
  | 'recheck' // Réglages modifiés, nouvelle lecture attendue.
  | 'failed' // Échec non classé.
  | 'paused'; // Surveillance désactivée.

export type StageTone = 'ok' | 'warn' | 'bad' | 'info' | 'idle';
export type StageAction = 'detect' | 'retry' | null;

export interface Stage {
  kind: StageKind;
  tone: StageTone;
  /** Libellé court de la pastille. */
  label: string;
  /** Une phrase pour l’utilisatrice, ou `null` quand la jauge parle d’elle-même. */
  message: string | null;
  /** Une ancienne mesure reste affichée malgré l’échec de la dernière lecture. */
  kept: boolean;
  action: StageAction;
  /** Diagnostic technique facultatif (jamais le texte brut du collecteur). */
  technical: { code: string; help: string } | null;
}

export function stageOf(source: Pick<QuotaSource, 'provider' | 'origin' | 'health' | 'error' | 'gauges' | 'collecting' | 'lastAttempt'>): Stage {
  const provider = providerOf(source.provider);
  const local = source.origin === 'local';
  const kept = source.gauges.length > 0;
  const base = { kept: false, technical: null, message: null, action: null } as const;

  if (source.health === 'disabled')
    return { ...base, kind: 'paused', tone: 'idle', label: tr('En pause', 'Paused'), kept, message: kept ? null : tr('Surveillance en pause, aucune mesure conservée.', 'Monitoring paused, no reading kept.') };
  if (source.collecting && !kept) return { ...base, kind: 'reading', tone: 'idle', label: tr('Première lecture…', 'First reading…'), message: tr(`Zanryo interroge ${provider.name}, quelques secondes tout au plus.`, `Zanryo is querying ${provider.name}, a few seconds at most.`) };

  if (source.error) {
    const issue = collectionIssue(source.error);
    const technical = { code: issue.code, help: issue.help };
    const where = local ? tr('sur cet ordinateur', 'on this computer') : tr('sur la machine qui collecte', 'on the collecting machine');
    const old = kept ? tr(' La dernière mesure reste affichée.', ' The last reading stays on screen.') : '';
    switch (issue.code) {
      case 'provider_cli_missing':
      case 'codex_start':
        return {
          kind: 'cli', tone: 'warn', label: tr('CLI introuvable', 'CLI not found'), kept, technical, action: local ? 'detect' : null,
          message: tr(
            `Zanryo ne trouve pas la CLI ${provider.cli} ${where}.${source.provider === 'antigravity' ? ' L’IDE seul ne suffit pas pour lire les quotas.' : ''}${old}`,
            `Zanryo cannot find the ${provider.cli} CLI ${where}.${source.provider === 'antigravity' ? ' The IDE alone is not enough to read quotas.' : ''}${old}`,
          ),
        };
      case 'provider_auth_required':
        return {
          kind: 'auth', tone: 'warn', label: tr('Connexion requise', 'Sign-in required'), kept, technical, action: 'retry',
          message: tr(
            `Connectez votre abonnement dans la CLI ${provider.cli} ${where}, puis réessayez.${old}`,
            `Sign in to your subscription in the ${provider.cli} CLI ${where}, then try again.${old}`,
          ),
        };
      case 'antigravity_eligibility_denied':
        return {
          kind: 'failed', tone: kept ? 'warn' : 'bad', label: tr('Accès refusé', 'Access denied'), kept, technical, action: 'retry',
          message: `${issue.title} ${issue.help}`,
        };
      case 'provider_quota_unavailable':
      case 'quota_unavailable':
        return {
          kind: 'quota', tone: 'info', label: tr('Quotas indisponibles', 'Quotas unavailable'), kept, technical, action: 'retry',
          message: tr(
            `${provider.name} a répondu, mais sans quota d’abonnement pour le moment. Zanryo réessaiera au prochain relevé.${old}`,
            `${provider.name} responded, but with no subscription quota for now. Zanryo will try again at the next check.${old}`,
          ),
        };
      case 'provider_version_unvalidated':
        return {
          kind: 'method', tone: 'info', label: tr('Version non validée', 'Version not validated'), kept, technical, action: null,
          message: tr(
            `Zanryo n’a pas encore validé cette version de la CLI ${provider.cli} : les quotas ne sont pas lus, plutôt que risquer une valeur fausse. Inutile de mettre la CLI à jour ; une prochaine version de Zanryo la prendra en charge.${old}`,
            `Zanryo has not validated this version of the ${provider.cli} CLI yet: quotas are not read, rather than risk a wrong value. No need to update the CLI; a future version of Zanryo will support it.${old}`,
          ),
        };
      case 'provider_method_unsupported':
        return {
          kind: 'method', tone: 'warn', label: tr('Version incompatible', 'Incompatible version'), kept, technical, action: 'retry',
          message: tr(
            `Cette version de la CLI ${provider.cli} ne permet pas de lire les quotas. Mettez-la à jour, puis réessayez.${old}`,
            `This version of the ${provider.cli} CLI cannot read quotas. Update it, then try again.${old}`,
          ),
        };
      case 'identity_unverified':
        return { kind: 'identity', tone: 'warn', label: tr('Compte à vérifier', 'Account to check'), kept, technical, action: 'retry', message: issue.help };
      case 'settings_changed':
        return { kind: 'recheck', tone: 'idle', label: tr('À revérifier', 'To check again'), kept, technical, action: 'retry', message: issue.help };
      default:
        return {
          kind: 'failed', tone: kept ? 'warn' : 'bad', label: kept ? tr('Dernière lecture échouée', 'Last reading failed') : tr('Lecture échouée', 'Reading failed'), kept, technical, action: 'retry',
          message: `${issue.title}${old}`,
        };
    }
  }

  if (!kept) {
    if (source.collecting) return { ...base, kind: 'reading', tone: 'idle', label: tr('Première lecture…', 'First reading…') };
    return { ...base, kind: 'waiting', tone: 'idle', label: source.lastAttempt ? tr('Aucune mesure', 'No reading') : tr('En attente', 'Waiting'), action: local ? 'retry' : null,
      message: !local
        ? tr('Le Hub n’a pas encore reçu de mesure.', 'The Hub has not received a reading yet.')
        : source.lastAttempt
          ? tr('Aucun quota n’a encore été lu : rien n’est affiché plutôt qu’un faux 0 %.', 'No quota has been read yet: nothing is shown rather than a false 0%.')
          : tr('La première lecture n’a pas encore eu lieu.', 'The first reading has not happened yet.') };
  }
  if (source.health === 'stale') return { ...base, kind: 'stale', tone: 'warn', label: tr('Données anciennes', 'Stale data'), kept: true, action: local ? 'retry' : null };
  return { ...base, kind: 'ok', tone: 'ok', label: tr('À jour', 'Up to date'), kept: true };
}
