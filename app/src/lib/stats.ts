import type { HistoryPoint } from './backend';
import { remaining } from './gauge';
import { i18n, tr } from './i18n.svelte';

/**
 * Calculs des statistiques : uniquement des mesures réellement relevées. Aucune interpolation, aucune
 * valeur de remplacement : un trou de collecte reste un trou, et deux comptes ne s’additionnent jamais.
 */

const MIN = 60_000;
const HOUR = 60 * MIN;
const DAY = 24 * HOUR;

export interface SeriesPoint {
  t: number;
  used: number;
  resetsAt: number | null;
}

/** Une fenêtre de quota d’un compte donné : la plus petite unité qu’on trace. */
export interface Series {
  key: string;
  /** Alias de compte historique du Hub ; vide pour le compte courant ou une source locale. */
  account: string;
  kind: string;
  bucket: string;
  window: string;
  minutes: number;
  points: SeriesPoint[];
}

export const seriesKey = (p: Pick<HistoryPoint, 'account' | 'kind' | 'bucket' | 'window' | 'window_minutes'>) =>
  JSON.stringify([p.account ?? '', p.kind, p.bucket, p.window, p.window_minutes]);

/** Regroupe les mesures par fenêtre et par compte, chacune triée par date, doublons exacts écartés. */
export function buildSeries(raw: HistoryPoint[]): Series[] {
  const map = new Map<string, Series>();
  for (const p of raw) {
    const t = Date.parse(p.collected_at);
    if (!Number.isFinite(t) || !Number.isFinite(p.used) || p.used < 0 || p.used > 100 || (p.window_minutes != null && p.window_minutes <= 0)) continue;
    const key = seriesKey(p);
    let series = map.get(key);
    if (!series) {
      series = { key, account: p.account ?? '', kind: p.kind, bucket: p.bucket, window: p.window, minutes: p.window_minutes ?? 0, points: [] };
      map.set(key, series);
    }
    const reset = p.resets_at ? Date.parse(p.resets_at) : NaN;
    series.points.push({ t, used: p.used, resetsAt: Number.isFinite(reset) ? reset : null });
  }
  const all = [...map.values()];
  for (const s of all) {
    s.points.sort((a, b) => a.t - b.t);
    s.points = s.points.filter((p, i) => i === 0 || p.t !== s.points[i - 1].t || p.used !== s.points[i - 1].used);
  }
  // Le compte courant d’abord, puis les fenêtres de la plus courte à la plus longue.
  return all.sort((a, b) => Number(!!a.account) - Number(!!b.account) || a.account.localeCompare(b.account) || a.minutes - b.minutes || a.bucket.localeCompare(b.bucket) || a.window.localeCompare(b.window));
}

// ——— Plages ———

export type RangeId = '6h' | '24h' | '7d' | '30d' | 'all';
export const RANGES: { id: Exclude<RangeId, 'all'>; ms: number; label: string }[] = [
  { id: '6h', ms: 6 * HOUR, label: '6 h' },
  { id: '24h', ms: DAY, label: '24 h' },
  // Getters : le libellé suit la langue au moment où il est lu.
  {
    id: '7d',
    ms: 7 * DAY,
    get label() {
      return tr('7 j', '7 d');
    },
  },
  {
    id: '30d',
    ms: 30 * DAY,
    get label() {
      return tr('30 j', '30 d');
    },
  },
];

/**
 * Plages proposées : une plage fixe n’existe que si l’historique la couvre entièrement ; sinon elle
 * montrerait un graphique à moitié vide présenté comme une période. « Tout » est toujours là.
 */
export function availableRanges(points: SeriesPoint[], now: number): RangeId[] {
  if (points.length === 0) return [];
  const span = now - points[0].t;
  return [...RANGES.filter((r) => span >= r.ms).map((r) => r.id), 'all'];
}

/** La plus grande plage fixe jusqu’à 7 jours, sinon « Tout ». */
export function defaultRange(available: RangeId[]): RangeId {
  const preferred = available.filter((r) => r === '6h' || r === '24h' || r === '7d');
  return preferred.length ? preferred[preferred.length - 1] : 'all';
}

export function domainFor(range: RangeId, points: SeriesPoint[], now: number): [number, number] {
  const fixed = RANGES.find((r) => r.id === range);
  if (fixed) return [now - fixed.ms, now];
  // « Tout » ne s’étend pas au-delà de ce qui a été mesuré : pas de marge vide à gauche.
  const first = points[0]?.t ?? now - HOUR;
  return [Math.min(first, now - 5 * MIN), now];
}

export const inDomain = (points: SeriesPoint[], [t0, t1]: [number, number]) => points.filter((p) => p.t >= t0 && p.t <= t1);

// ——— Trous et réinitialisations ———

export interface Gap {
  from: number;
  to: number;
  /** Aucune mesure depuis la dernière jusqu’à maintenant : les valeurs affichées vieillissent. */
  trailing: boolean;
}

const median = (values: number[]) => {
  const sorted = [...values].sort((a, b) => a - b);
  const mid = Math.floor(sorted.length / 2);
  return sorted.length % 2 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
};

/**
 * Seuil au-delà duquel un écart entre deux mesures est un trou : 2,5 × l’écart médian observé (au
 * moins 5 minutes), et deux intervalles de collecte quand on les connaît (Desktop). Aucun trou n’est
 * jugé sur moins de trois mesures sans intervalle connu.
 */
export function gapThreshold(points: SeriesPoint[], intervalMs?: number): number | null {
  const deltas = points.slice(1).map((p, i) => p.t - points[i].t);
  if (deltas.length < 2 && !intervalMs) return null;
  return Math.max(5 * MIN, deltas.length >= 2 ? 2.5 * median(deltas) : 0, intervalMs ? 2 * intervalMs : 0);
}

export function findGaps(points: SeriesPoint[], now: number, intervalMs?: number): Gap[] {
  const limit = gapThreshold(points, intervalMs);
  if (limit === null || points.length === 0) return [];
  const gaps: Gap[] = [];
  for (let i = 1; i < points.length; i++) {
    if (points[i].t - points[i - 1].t > limit) gaps.push({ from: points[i - 1].t, to: points[i].t, trailing: false });
  }
  const last = points[points.length - 1];
  if (now - last.t > limit) gaps.push({ from: last.t, to: now, trailing: true });
  return gaps;
}

export interface ResetMark {
  at: number;
  /** `scheduled` : l’échéance annoncée par la mesure précédente est passée ; `drop` : baisse sans échéance annoncée. */
  kind: 'scheduled' | 'drop';
  /** Une mesure postérieure montre bien une consommation plus basse. */
  confirmed: boolean;
}

/** Une baisse d’au moins ce nombre de points est lue comme une probable réinitialisation. */
const DROP = 3;

export function findResets(points: SeriesPoint[]): ResetMark[] {
  const marks: ResetMark[] = [];
  for (let i = 1; i < points.length; i++) {
    const a = points[i - 1];
    const b = points[i];
    if (a.resetsAt !== null && a.resetsAt > a.t && a.resetsAt <= b.t) {
      marks.push({ at: a.resetsAt, kind: 'scheduled', confirmed: b.used < a.used });
    } else if (a.used - b.used >= DROP) {
      marks.push({ at: b.t, kind: 'drop', confirmed: true });
    }
  }
  return marks;
}

// ——— Axes et lecture ———

const STEPS = [15 * MIN, 30 * MIN, HOUR, 2 * HOUR, 3 * HOUR, 6 * HOUR, 12 * HOUR, DAY, 2 * DAY, 7 * DAY];

/** Graduations calées sur l’heure ou le jour local, au plus `max`. */
export function niceTicks(t0: number, t1: number, max = 6): number[] {
  const span = t1 - t0;
  if (!(span > 0)) return [];
  const step = STEPS.find((s) => span / s <= max) ?? 7 * DAY;
  const offset = new Date(t0).getTimezoneOffset() * MIN;
  const first = Math.ceil((t0 - offset) / step) * step;
  const ticks: number[] = [];
  if (step < DAY) {
    for (let t = first + offset; t <= t1; t += step) ticks.push(t);
    return ticks;
  }
  // Use UTC for calendar arithmetic, then resolve each midnight in the local timezone.
  const local = new Date(t0);
  for (let day = first; ; day += step) {
    const calendar = new Date(day);
    local.setFullYear(calendar.getUTCFullYear(), calendar.getUTCMonth(), calendar.getUTCDate());
    const tick = local.setHours(0, 0, 0, 0);
    if (!Number.isFinite(tick) || tick > t1) break;
    if (tick >= t0 && tick > (ticks.at(-1) ?? -Infinity)) ticks.push(tick);
  }
  return ticks;
}

export function tickLabel(t: number, span: number): string {
  const d = new Date(t);
  if (span <= 36 * HOUR) return d.toLocaleTimeString(i18n.intl, { hour: '2-digit', minute: '2-digit' });
  if (span <= 8 * DAY) return d.toLocaleString(i18n.intl, { weekday: 'short', hour: '2-digit', minute: '2-digit' }).replace('.', '');
  return d.toLocaleDateString(i18n.intl, { day: 'numeric', month: 'short' });
}

/** Index du point le plus proche de `t` ; `-1` si la série est vide. */
export function nearestIndex(points: SeriesPoint[], t: number): number {
  if (points.length === 0) return -1;
  let lo = 0;
  let hi = points.length - 1;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (points[mid].t < t) lo = mid + 1;
    else hi = mid;
  }
  return lo > 0 && t - points[lo - 1].t <= points[lo].t - t ? lo - 1 : lo;
}

export const valueOf = (used: number, metric: 'remaining' | 'used') => (metric === 'used' ? Math.round(used * 10) / 10 : remaining(used) ?? 0);

// ——— Résumé ———

export interface Stat {
  count: number;
  firstAt: number | null;
  lastAt: number | null;
  /** Dernière mesure de la série (pas de la plage). */
  lastUsed: number | null;
  /** Consommation la plus forte relevée sur la plage, et quand. */
  peakUsed: number | null;
  peakAt: number | null;
  /** Prochaine échéance annoncée par la dernière mesure, si elle est encore à venir. */
  nextReset: number | null;
  /** Dernière réinitialisation constatée sur la plage. */
  lastReset: ResetMark | null;
}

export function summarize(all: SeriesPoint[], inRangePoints: SeriesPoint[], now: number): Stat {
  const last = all[all.length - 1];
  let peak: SeriesPoint | null = null;
  for (const p of inRangePoints) if (!peak || p.used > peak.used) peak = p;
  const resets = findResets(inRangePoints);
  return {
    count: inRangePoints.length,
    firstAt: inRangePoints[0]?.t ?? null,
    lastAt: inRangePoints[inRangePoints.length - 1]?.t ?? null,
    lastUsed: last?.used ?? null,
    peakUsed: peak?.used ?? null,
    peakAt: peak?.t ?? null,
    nextReset: last?.resetsAt != null && last.resetsAt > now ? last.resetsAt : null,
    lastReset: resets[resets.length - 1] ?? null,
  };
}

/** Comparison of two actual readings in a single series. This is never accumulated consumption. */
export function compareReadings(points: SeriesPoint[], reference: number | null, gaps: Gap[], resets: ResetMark[]) {
  const last = points.at(-1);
  const first = (reference === null ? points.at(-2) : points.find(p => p.t === reference));
  if (!first || !last || first.t >= last.t) return null;
  return {
    first, last, delta: Math.round((last.used - first.used) * 10) / 10,
    gap: gaps.some(g => g.from < last.t && g.to > first.t),
    reset: resets.some(r => r.at > first.t && r.at <= last.t),
  };
}
