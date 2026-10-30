import type { Snapshot } from './backend';

/** Les cinq états visibles d’une source. Une absence de mesure n’est jamais 0 %. */
export type Health = 'fresh' | 'stale' | 'missing' | 'error' | 'disabled';
export type Origin = 'local' | 'hub' | 'client';

export interface QuotaGauge {
  key: string;
  minutes: number;
  bucket: string;
  window: string;
  used: number;
  resetsAt: string | null;
  stale: boolean;
  collectedAt: string;
  note: string | null;
}

export interface QuotaSource {
  key: string;
  id: string;
  label: string;
  origin: Origin;
  provider: string;
  health: Health;
  observedAt: string | null;
  lastAttempt: string | null;
  error: string | null;
  gauges: QuotaGauge[];
  collecting: boolean;
}

export const healthLabel: Record<Health, string> = {
  fresh: 'Fraîche',
  stale: 'Périmée',
  missing: 'Aucune mesure',
  error: 'Erreur',
  disabled: 'Désactivée',
};

/** Sources locales Desktop : lues telles quelles depuis le snapshot. */
export function localSources(snapshot: Snapshot): QuotaSource[] {
  return snapshot.sources.map((view) => {
    const latest = view.latest;
    const gauges: QuotaGauge[] = (latest?.windows ?? []).map((w) => ({
      key: `${w.bucket}/${w.window}`,
      minutes: w.window_minutes,
      bucket: w.bucket,
      window: w.window,
      used: w.used_percent,
      resetsAt: w.resets_at ?? null,
      stale: view.freshness === 'stale',
      collectedAt: latest!.observed_at,
      note: null,
    }));
    let health: Health;
    if (!view.source.enabled) health = 'disabled';
    else if (view.error && !latest) health = 'error';
    else if (view.freshness === 'missing') health = 'missing';
    else health = view.freshness;
    return {
      key: `local:${view.source.id}`,
      id: view.source.id,
      label: view.source.label,
      origin: 'local',
      provider: 'codex',
      health,
      observedAt: latest?.observed_at ?? null,
      lastAttempt: view.last_attempt,
      error: view.error,
      gauges,
      collecting: view.collecting,
    };
  });
}

/** Sources vues par le Hub. `origin: hub` = collecte autonome ; `client` = relevé poussé par un Desktop. */
export function remoteSources(snapshot: Snapshot): QuotaSource[] {
  const { remote } = snapshot;
  return remote.sources.map((source) => {
    const windows = remote.latest.filter((w) => w.source === source.id);
    const gauges: QuotaGauge[] = windows.map((w) => ({
      key: JSON.stringify([w.source, w.account ?? '', w.kind, w.bucket, w.window]),
      minutes: w.window_minutes,
      bucket: w.bucket,
      window: w.window,
      used: w.used,
      resetsAt: w.resets_at,
      stale: w.status === 'stale',
      collectedAt: w.collected_at,
      note: w.error,
    }));
    const observedAt = gauges.reduce<string | null>((max, g) => (max && Date.parse(max) >= Date.parse(g.collectedAt) ? max : g.collectedAt), source.last_observed);
    let health: Health;
    if (gauges.length === 0) health = source.error ? 'error' : 'missing';
    else if (source.error || gauges.some((g) => g.stale)) health = 'stale';
    else health = 'fresh';
    return {
      key: `${source.origin}:${source.id}`,
      id: source.id,
      label: source.label,
      origin: source.origin === 'hub' ? 'hub' : 'client',
      provider: source.provider,
      health,
      observedAt,
      lastAttempt: source.last_attempt,
      error: source.error,
      gauges,
      collecting: false,
    };
  });
}

export function hubConfigured(snapshot: Snapshot): boolean {
  return snapshot.config.hub.enabled && snapshot.config.hub.url !== '' && snapshot.has_hub_key;
}
