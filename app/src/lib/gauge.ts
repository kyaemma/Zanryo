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

export interface GaugeView {
  left: number | null;
  level: Level;
  stale: boolean;
  length: string;
  reset: { text: string; past: boolean; at: string | null } | null;
  /** « Dernière mesure connue » : périmée ou source désactivée. */
  staleNote: string | null;
  aria: string;
}

export function describeGauge(gauge: QuotaGauge | null, health: Health, now: number): GaugeView {
  const left = remaining(gauge?.used);
  const stale = gauge !== null && left !== null && (gauge.stale || health === 'stale' || health === 'disabled');
  const level: Level = left === null ? 'none' : left <= 10 ? 'critical' : left <= 30 ? 'low' : 'plenty';

  let reset: GaugeView['reset'] = null;
  if (gauge) {
    if (!gauge.resetsAt) reset = { text: 'Réinitialisation inconnue', past: false, at: null };
    else {
      const delta = Date.parse(gauge.resetsAt) - now;
      reset =
        delta <= 0
          ? { text: `Réinitialisée ${ago(gauge.resetsAt, now)}`, past: true, at: null }
          : { text: `Réinitialisation dans ${span(delta)}`, past: false, at: clock(gauge.resetsAt) };
    }
  }

  const length = gauge ? windowLength(gauge.minutes) : '';
  const aria =
    gauge === null || left === null
      ? 'Aucune mesure disponible'
      : `Fenêtre de ${length} : ${percent(left)} % restant${stale ? ', mesure périmée' : ''}`;

  return {
    left,
    level,
    stale,
    length,
    reset,
    staleNote: stale && gauge ? `${health === 'disabled' ? 'Désactivée · ' : 'Périmée · '}mesurée ${ago(gauge.collectedAt, now)}` : null,
    aria,
  };
}
