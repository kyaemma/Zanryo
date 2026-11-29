import { collectionIssue } from './diagnostics';
import type { QuotaSource } from './model';
import { providerOf } from './providers';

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
    return { ...base, kind: 'paused', tone: 'idle', label: 'En pause', kept, message: kept ? null : 'Surveillance en pause, aucune mesure conservée.' };
  if (source.collecting && !kept) return { ...base, kind: 'reading', tone: 'idle', label: 'Première lecture…', message: `Zanryo interroge ${provider.name}, quelques secondes tout au plus.` };

  if (source.error) {
    const issue = collectionIssue(source.error);
    const technical = { code: issue.code, help: issue.help };
    const where = local ? 'sur cet ordinateur' : 'sur la machine qui collecte';
    const old = kept ? ' La dernière mesure reste affichée.' : '';
    switch (issue.code) {
      case 'provider_cli_missing':
      case 'codex_start':
        return {
          kind: 'cli', tone: 'warn', label: 'CLI introuvable', kept, technical, action: local ? 'detect' : null,
          message: `Zanryo ne trouve pas la CLI ${provider.cli} ${where}.${source.provider === 'antigravity' ? ' L’IDE seul ne suffit pas pour lire les quotas.' : ''}${old}`,
        };
      case 'provider_auth_required':
        return {
          kind: 'auth', tone: 'warn', label: 'Connexion requise', kept, technical, action: 'retry',
          message: `Connectez votre abonnement dans la CLI ${provider.cli} ${where}, puis réessayez.${old}`,
        };
      case 'provider_quota_unavailable':
      case 'quota_unavailable':
        return {
          kind: 'quota', tone: 'info', label: 'Quotas indisponibles', kept, technical, action: 'retry',
          message: `${provider.name} a répondu, mais sans quota d’abonnement pour le moment. Zanryo réessaiera au prochain relevé.${old}`,
        };
      case 'provider_version_unvalidated':
        return {
          kind: 'method', tone: 'info', label: 'Version non validée', kept, technical, action: null,
          message: `Zanryo n’a pas encore validé cette version de la CLI ${provider.cli} : les quotas ne sont pas lus, plutôt que risquer une valeur fausse. Inutile de mettre la CLI à jour ; une prochaine version de Zanryo la prendra en charge.${old}`,
        };
      case 'provider_method_unsupported':
        return {
          kind: 'method', tone: 'warn', label: 'Version incompatible', kept, technical, action: 'retry',
          message: `Cette version de la CLI ${provider.cli} ne permet pas de lire les quotas. Mettez-la à jour, puis réessayez.${old}`,
        };
      case 'identity_unverified':
        return { kind: 'identity', tone: 'warn', label: 'Compte à vérifier', kept, technical, action: 'retry', message: issue.help };
      case 'settings_changed':
        return { kind: 'recheck', tone: 'idle', label: 'À revérifier', kept, technical, action: 'retry', message: issue.help };
      default:
        return {
          kind: 'failed', tone: kept ? 'warn' : 'bad', label: kept ? 'Dernière lecture échouée' : 'Lecture échouée', kept, technical, action: 'retry',
          message: `${issue.title}${old}`,
        };
    }
  }

  if (!kept) {
    if (source.collecting) return { ...base, kind: 'reading', tone: 'idle', label: 'Première lecture…' };
    return { ...base, kind: 'waiting', tone: 'idle', label: source.lastAttempt ? 'Aucune mesure' : 'En attente', action: local ? 'retry' : null,
      message: !local
        ? 'Le Hub n’a pas encore reçu de mesure.'
        : source.lastAttempt
          ? 'Aucun quota n’a encore été lu : rien n’est affiché plutôt qu’un faux 0 %.'
          : 'La première lecture n’a pas encore eu lieu.' };
  }
  if (source.health === 'stale') return { ...base, kind: 'stale', tone: 'warn', label: 'Données anciennes', kept: true, action: local ? 'retry' : null };
  return { ...base, kind: 'ok', tone: 'ok', label: 'À jour', kept: true };
}
