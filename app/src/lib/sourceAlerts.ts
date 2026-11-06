import type { Snapshot, SourceAlertRule } from './backend';
import { localSources, remoteSources, type QuotaSource } from './model';
import { percent, windowLength } from './format';

export type AlertMode = 'inherit' | 'custom' | 'mute';

/** Keep configured sources selectable before their first view or observation arrives. */
export function alertSources(snapshot: Snapshot, scope: 'desktop' | 'hub'): QuotaSource[] {
  if (scope === 'hub') return remoteSources(snapshot);
  const views = new Map(localSources(snapshot).map(source => [source.id, source]));
  return snapshot.config.sources.map(source => views.get(source.id) ?? {
    key: `local:${source.id}`, id: source.id, label: source.label, hubLabel: null,
    origin: 'local', provider: source.provider ?? 'codex', health: source.enabled ? 'missing' : 'disabled',
    observedAt: null, lastAttempt: null, error: null, gauges: [], collecting: false,
  });
}

export function alertOrigin(source: QuotaSource): string {
  return source.origin === 'local' ? 'Desktop · cet ordinateur'
    : source.origin === 'hub' ? 'Hub · collecte autonome' : 'Desktop · synchronisée au Hub';
}

/** Inventory only: windows are never selectable and do not become rule identifiers. */
export function alertWindows(source: QuotaSource): { key: string; label: string; detail: string }[] {
  const unique = new Map(source.gauges.map(gauge => [JSON.stringify([gauge.bucket, gauge.window, gauge.minutes]), gauge]));
  return [...unique].map(([key, gauge]) => ({
    key,
    label: gauge.minutes > 0 && Number.isFinite(gauge.minutes) ? windowLength(gauge.minutes) : gauge.window || 'Durée inconnue',
    detail: [gauge.bucket, gauge.window].filter(Boolean).join(' · '),
  }));
}

export function alertMode(rule?: SourceAlertRule): AlertMode {
  return !rule ? 'inherit' : rule.enabled ? 'custom' : 'mute';
}

export function alertPolicy(rule: SourceAlertRule | undefined, threshold: number): string {
  return !rule ? `Global · ${percent(threshold)} %` : rule.enabled ? `Personnalisé · ${percent(rule.threshold)} %` : 'Alertes désactivées';
}
