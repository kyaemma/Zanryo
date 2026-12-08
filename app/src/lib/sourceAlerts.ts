import type { Snapshot, SourceAlertRule } from './backend';
import { localSources, remoteSources, type QuotaSource } from './model';
import { percent, windowLength } from './format';
import { bucketName } from './gauge';
import { tr } from './i18n.svelte';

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
  return source.origin === 'local' ? tr('Desktop · cet ordinateur', 'Desktop · this computer')
    : source.origin === 'hub' ? tr('Hub · collecte autonome', 'Hub · standalone collection') : tr('Desktop · synchronisée au Hub', 'Desktop · synced to the Hub');
}

/** Inventory only: windows are never selectable and do not become rule identifiers. */
export function alertWindows(source: QuotaSource): { key: string; label: string; detail: string }[] {
  const unique = new Map(source.gauges.map(gauge => [JSON.stringify([gauge.bucket, gauge.window, gauge.minutes]), gauge]));
  return [...unique].map(([key, gauge]) => ({
    key,
    label: gauge.minutes > 0 && Number.isFinite(gauge.minutes) ? windowLength(gauge.minutes) : gauge.window || tr('Durée inconnue', 'Unknown duration'),
    detail: [gauge.bucket && bucketName(source.provider, gauge.bucket), gauge.window].filter(Boolean).join(' · '),
  }));
}

export function alertMode(rule?: SourceAlertRule): AlertMode {
  return !rule ? 'inherit' : rule.enabled ? 'custom' : 'mute';
}

export function alertPolicy(rule: SourceAlertRule | undefined, threshold: number): string {
  return !rule
    ? tr(`Global · ${percent(threshold)} %`, `Global · ${percent(threshold)}%`)
    : rule.enabled
      ? tr(`Personnalisé · ${percent(rule.threshold)} %`, `Custom · ${percent(rule.threshold)}%`)
      : tr('Alertes désactivées', 'Alerts off');
}
