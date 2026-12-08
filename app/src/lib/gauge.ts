import { tr } from './i18n.svelte';
import { ago, clock, percent, span, windowLength } from './format';
import type { Health, QuotaGauge } from './model';

/** Quota restant selon le niveau : un seuil bas prévient, il n’alarme pas sans raison. */
export type Level = 'plenty' | 'low' | 'critical' | 'none';

/**
 * Pourcentage restant à partir du pourcentage utilisé du backend. Une valeur absente ou illisible
 * donne `null`, jamais 100 %.
 */
export function remaining(used: number | null | undefined): number | null {
  if (used === null || used === undefined || !Number.isFinite(used)) return null;
  return Math.round((100 - Math.min(100, Math.max(0, used))) * 10) / 10;
}

/**
 * Noms lisibles des groupes dont le fournisseur ne donne qu’un identifiant technique. Des `Map` et
 * non des objets : un identifiant reçu comme `constructor` ou `__proto__` ne doit atteindre aucune
 * propriété héritée.
 */
const bucketNames: ReadonlyMap<string, ReadonlyMap<string, () => string>> = new Map([
  ['antigravity', new Map([
    ['gemini', () => 'Gemini'],
    ['3p', () => tr('Claude et GPT', 'Claude and GPT')],
  ])],
]);

/**
 * Nom affiché d’un groupe de quota. Seul l’affichage change : l’identifiant reçu reste la clé de
 * l’historique, des alertes et des fenêtres masquées. Un identifiant inconnu est rendu tel quel.
 */
export function bucketName(provider: string, bucket: string): string {
  return bucketNames.get(provider)?.get(bucket)?.() ?? bucket;
}

/**
 * Claude renvoie sa fenêtre de session à 0 % et sans échéance tant qu’aucune session n’a commencé
 * (réponse vérifiée sur Claude Code 2.1.289). Ailleurs, une échéance absente reste inconnue.
 */
export function sessionNotStarted(gauge: QuotaGauge): boolean {
  return gauge.provider === 'claude' && gauge.window === 'session' && gauge.used === 0 && !gauge.resetsAt;
}

export interface GaugeView {
  left: number | null;
  level: Level;
  stale: boolean;
  length: string;
  reset: { text: string; past: boolean; at: string | null } | null;
  /** « Dernière mesure connue » : données anciennes ou source désactivée. */
  staleNote: string | null;
  aria: string;
}

export function describeGauge(gauge: QuotaGauge | null, health: Health, now: number): GaugeView {
  const left = remaining(gauge?.used);
  const stale = gauge !== null && left !== null && (gauge.stale || health === 'stale' || health === 'error' || health === 'disabled');
  const level: Level = left === null ? 'none' : left <= 10 ? 'critical' : left <= 30 ? 'low' : 'plenty';

  let reset: GaugeView['reset'] = null;
  if (gauge) {
    if (sessionNotStarted(gauge)) reset = { text: tr('Session non démarrée', 'Session not started'), past: false, at: null };
    else if (!gauge.resetsAt) reset = { text: tr('Réinitialisation inconnue', 'Reset time unknown'), past: false, at: null };
    else {
      const delta = Date.parse(gauge.resetsAt) - now;
      reset =
        delta <= 0
          ? // L’échéance est passée, mais seule une nouvelle mesure peut confirmer la réinitialisation.
            { text: tr(`Réinitialisation prévue ${ago(gauge.resetsAt, now)} · à confirmer`, `Reset expected ${ago(gauge.resetsAt, now)} · to confirm`), past: true, at: null }
          : { text: tr(`Réinitialisation dans ${span(delta)}`, `Resets in ${span(delta)}`), past: false, at: clock(gauge.resetsAt) };
    }
  }

  const length = gauge ? windowLength(gauge.minutes) : '';
  const aria =
    gauge === null || left === null
      ? tr('Aucune mesure disponible', 'No reading available')
      : tr(
          `Fenêtre de ${length} : ${percent(left)} % restant${stale ? ', données anciennes' : ''}${reset?.past ? ', réinitialisation prévue non confirmée' : ''}${gauge && sessionNotStarted(gauge) ? ', session non démarrée' : ''}`,
          `Window of ${length}: ${percent(left)}% left${stale ? ', stale data' : ''}${reset?.past ? ', expected reset not confirmed' : ''}${gauge && sessionNotStarted(gauge) ? ', session not started' : ''}`,
        );

  return {
    left,
    level,
    stale,
    length,
    reset,
    staleNote: stale && gauge
      ? `${health === 'disabled' ? tr('Désactivée · ', 'Disabled · ') : tr('Données anciennes · ', 'Stale data · ')}${tr('mesurée ', 'measured ')}${ago(gauge.collectedAt, now)}`
      : null,
    aria,
  };
}
