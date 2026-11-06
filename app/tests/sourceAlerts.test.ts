// @ts-ignore Node's test runner types are not part of the frontend build.
import { test } from 'node:test';
// @ts-ignore Node's test runner types are not part of the frontend build.
import assert from 'node:assert/strict';
import type { Snapshot } from '../src/lib/backend';
import type { QuotaSource } from '../src/lib/model';
import { alertMode, alertOrigin, alertPolicy, alertSources, alertWindows } from '../src/lib/sourceAlerts';

const snapshot = {
  config: { sources: [{ id: 'desktop-profile', label: 'Sans mesure', enabled: true }] },
  sources: [],
  hub_aliases: [{ source_id: 'remote', label: 'Mon alias' }],
  remote: {
    sources: [{ id: 'remote', label: 'Nom Hub', provider: 'claude', origin: 'client', last_observed: null, last_attempt: null, error: null }],
    latest: [], error: null,
  },
} as unknown as Snapshot;

test('source inventory keeps configured Desktop profiles without fabricating windows', () => {
  const sources = alertSources(snapshot, 'desktop');
  assert.equal(sources.length, 1);
  assert.equal(sources[0].id, 'desktop-profile');
  assert.equal(sources[0].provider, 'codex');
  assert.equal(alertOrigin(sources[0]), 'Desktop · cet ordinateur');
  assert.deepEqual(alertWindows(sources[0]), []);
});

test('Hub rules use the Hub ID and keep the Desktop origin and display alias', () => {
  const [source] = alertSources(snapshot, 'hub');
  assert.equal(source.id, 'remote');
  assert.equal(source.label, 'Mon alias');
  assert.equal(source.hubLabel, 'Nom Hub');
  assert.equal(source.provider, 'claude');
  assert.equal(alertOrigin(source), 'Desktop · synchronisée au Hub');
  assert.equal(alertOrigin({ ...source, origin: 'hub' }), 'Hub · collecte autonome');
});

test('window inventory uses received durations and preserves distinct buckets at the same duration', () => {
  const source = { gauges: [
    { minutes: 90, bucket: 'primary', window: 'rolling' },
    { minutes: 90, bucket: 'primary', window: 'rolling' },
    { minutes: 90, bucket: 'review', window: 'rolling' },
    { minutes: 1440, bucket: 'primary', window: 'daily' },
    { minutes: 0, bucket: '', window: 'unknown' },
  ] } as QuotaSource;
  const windows = alertWindows(source);
  assert.deepEqual(windows.map(window => window.label), ['1 h 30', '1 h 30', '24 h', 'unknown']);
  assert.equal(new Set(windows.map(window => window.key)).size, 4);
  assert.equal(windows[0].detail, 'primary · rolling');
  assert.equal(windows[1].detail, 'review · rolling');
});

test('saved policy distinguishes inheritance, an equal custom threshold, and muted alerts', () => {
  const custom = { source_id: 'desktop-profile', enabled: true, threshold: 80 };
  const muted = { ...custom, enabled: false };
  assert.equal(alertMode(), 'inherit');
  assert.equal(alertMode(custom), 'custom');
  assert.equal(alertMode(muted), 'mute');
  assert.equal(alertPolicy(undefined, 90), 'Global · 90 %');
  assert.equal(alertPolicy(custom, 90), 'Personnalisé · 80 %');
  assert.equal(alertPolicy(muted, 90), 'Alertes désactivées');
});
