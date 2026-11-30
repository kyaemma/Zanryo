import { i18n, tr } from './i18n.svelte';

const MIN = 60_000;
const HOUR = 60 * MIN;
const DAY = 24 * HOUR;

export function percent(value: number): string {
  return new Intl.NumberFormat(i18n.intl, { maximumFractionDigits: 1 }).format(value);
}

/** « il y a 3 min ». Les dates futures (horloge décalée) retombent sur « à l’instant ». */
export function ago(iso: string | null | undefined, now: number): string {
  if (!iso) return tr('jamais', 'never');
  const delta = now - Date.parse(iso);
  if (!Number.isFinite(delta)) return tr('date inconnue', 'unknown date');
  if (delta < MIN) return tr('à l’instant', 'just now');
  if (delta < HOUR) {
    const m = Math.floor(delta / MIN);
    return tr(`il y a ${m} min`, `${m} min ago`);
  }
  if (delta < DAY) {
    const h = Math.floor(delta / HOUR);
    return tr(`il y a ${h} h`, `${h} h ago`);
  }
  const days = Math.floor(delta / DAY);
  return tr(`il y a ${days} j`, `${days} d ago`);
}

/** Durée restante lisible : « 2 h 05 », « 3 j 4 h », « 12 min ». */
export function span(ms: number): string {
  const total = Math.max(0, ms);
  if (total < MIN) return tr('moins d’une minute', 'less than a minute');
  if (total < HOUR) return `${Math.floor(total / MIN)} min`;
  if (total < DAY) {
    const h = Math.floor(total / HOUR);
    const m = Math.floor((total % HOUR) / MIN);
    return `${h} h ${String(m).padStart(2, '0')}`;
  }
  const d = Math.floor(total / DAY);
  const h = Math.floor((total % DAY) / HOUR);
  return h
    ? tr(`${d} j ${h} h`, `${d} d ${h} h`)
    : tr(`${d} j`, `${d} d`);
}

export function countdown(ms: number): string {
  const total = Math.max(0, Math.ceil(ms / 1000));
  const m = Math.floor(total / 60);
  const s = total % 60;
  return `${m}:${String(s).padStart(2, '0')}`;
}

export function clock(iso: string | null | undefined): string {
  if (!iso) return tr('inconnu', 'unknown');
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return tr('inconnu', 'unknown');
  return d.toLocaleString(i18n.intl, { weekday: 'short', day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' });
}

/** La durée d’une fenêtre vient du backend : on ne suppose jamais 5 h / 7 jours. */
export function windowLength(minutes: number): string {
  if (!Number.isFinite(minutes) || minutes <= 0) return tr('Période non précisée', 'Period not specified');
  if (minutes < 60) return `${minutes} min`;
  if (minutes % 1440 === 0) {
    const d = minutes / 1440;
    return d === 1 ? '24 h' : tr(`${d} jours`, `${d} days`);
  }
  if (minutes % 60 === 0) return `${minutes / 60} h`;
  return `${Math.floor(minutes / 60)} h ${String(minutes % 60).padStart(2, '0')}`;
}

export function plural(n: number, one: string, many: string): string {
  return `${n} ${n > 1 ? many : one}`;
}

/** Fragment d’identifiant stable à partir d’un libellé : « Codex bureau » → « codex-bureau ». */
export function slug(label: string): string {
  return label
    .normalize('NFD')
    .replace(/[̀-ͯ]/g, '')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 48);
}
