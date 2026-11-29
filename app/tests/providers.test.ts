// @ts-ignore Node test types are intentionally outside the frontend build.
import { test } from 'node:test';
// @ts-ignore
import assert from 'node:assert/strict';
import type { HistoryPoint, Snapshot } from '../src/lib/backend';
import { collectionIssue } from '../src/lib/diagnostics';
import { windowLength } from '../src/lib/format';
import { localSources, remoteSources } from '../src/lib/model';
import { buildSeries } from '../src/lib/stats';

test('provider identity and unknown duration survive local and remote display without creating windows', () => {
  const at = '2026-11-06T12:00:00Z';
  const snapshot = {
    sources: [{ source: { id: 'g', label: 'Grok', enabled: true, provider: 'grok' }, freshness: 'fresh', error: null,
      latest: { observed_at: at, provenance: 'grok_acp_billing', windows: [{ bucket: 'grok_shared', window: 'period', used_percent: 42 }] } },
      { source: { id: 'c', label: 'Old Codex', enabled: true }, freshness: 'missing', latest: null }],
    remote: { sources: [{ id: 'g', label: 'Grok', origin: 'hub', provider: 'grok', error: null }],
      latest: [{ source: 'g', kind: 'subscription', bucket: 'grok_shared', window: 'period', used: 42, status: 'ok', collected_at: at }], error: null },
  } as unknown as Snapshot;
  const local = localSources(snapshot);
  const remote = remoteSources(snapshot)[0];
  assert.equal(local[0].provider, 'grok');
  assert.equal(local[0].provenance, 'grok_acp_billing');
  assert.equal(local[1].provider, 'codex');
  assert.deepEqual(local[1].gauges, []);
  for (const source of [local[0], remote]) {
    assert.equal(source.gauges.length, 1);
    assert.equal(source.gauges[0].used, 42);
    assert.equal(source.gauges[0].resetsAt, null);
    assert.equal(windowLength(source.gauges[0].minutes), 'Période non précisée');
  }
});

test('history retains measured percentages with unknown duration and reset', () => {
  const point = { source: 'g', provider: 'grok', origin: 'hub', kind: 'subscription', bucket: 'grok_shared',
    window: 'period', used: 42, collected_at: '2026-11-06T12:00:00Z' } as HistoryPoint;
  const series = buildSeries([point, { ...point, collected_at: '2026-11-06T12:05:00Z', used: 43, window_minutes: null }]);
  assert.equal(series.length, 1);
  assert.deepEqual(series[0].points.map((p) => [p.used, p.resetsAt]), [[42, null], [43, null]]);
  assert.equal(windowLength(series[0].minutes), 'Période non précisée');
});

test('provider failures distinguish session, method and absent quota without exposing raw data', () => {
  for (const raw of ['Session d’abonnement Claude requise.', 'Session Grok.com requise ; API refusée.', 'Antigravity sign-in required'])
    assert.equal(collectionIssue(raw).code, 'provider_auth_required');
  assert.equal(collectionIssue('Version Antigravity non prise en charge.').code, 'provider_method_unsupported');
  assert.equal(collectionIssue('Version Antigravity trop ancienne (agy 1.0.0). Zanryo exige agy 1.1.11 ou plus récent.').code, 'provider_method_unsupported');
  const newer = collectionIssue('Version Antigravity non validée (agy 1.6.0). Zanryo a validé agy 1.1.11 à 1.5.19.');
  assert.equal(newer.code, 'provider_version_unvalidated');
  assert.ok(!/Mettez|mettre à jour la CLI/.test(newer.title + newer.help));
  assert.equal(collectionIssue('Quotas Claude absents.').code, 'provider_quota_unavailable');
  assert.ok(!JSON.stringify(collectionIssue('PRIVATE_TOKEN account@example.com')).includes('PRIVATE_TOKEN'));
});
