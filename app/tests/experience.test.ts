// @ts-ignore Node test types are intentionally outside the frontend build.
import { test } from 'node:test';
// @ts-ignore
import assert from 'node:assert/strict';
import { collectionIssue } from '../src/lib/diagnostics';
import { compareReadings } from '../src/lib/stats';
import { remoteSources } from '../src/lib/model';
import { trayRow } from '../src/lib/trayModel';
import type { Snapshot } from '../src/lib/backend';

test('collector diagnostics are useful without echoing arbitrary remote content', () => {
  assert.equal(collectionIssue('codex process ended or timed out').code, 'codex_incomplete');
  assert.equal(collectionIssue('identity unverified: account or workspace changed').code, 'identity_unverified');
  for (const raw of ['unknown failure https://discord.com/api/webhooks/1/PRIVATE', 'token=PRIVATE user@example.com C:\\profile', 'codex phase=private error=private']) {
    const rendered = JSON.stringify(collectionIssue(raw));
    assert.ok(!rendered.includes('PRIVATE') && !rendered.includes('example.com') && !rendered.includes('phase=private'));
    assert.equal(collectionIssue(raw).code, 'collection_unclassified');
  }
});
test('remote error occurs once; failed collection preserves dated values', () => {
  const error = 'codex process ended or timed out';
  const snapshot = { hub_aliases: [], remote: { sources: [{ id: 's', label: 'Demo', origin: 'hub', provider: 'codex', error }], latest: [{ source: 's', account: 'a', kind: 'subscription', bucket: 'b', window: 'w', window_minutes: 300, used: 100, status: 'ok', resets_at: null, collected_at: '2026-11-04T10:00:00Z', error }], error: null } } as unknown as Snapshot;
  const source = remoteSources(snapshot)[0];
  assert.equal(source.health, 'error'); assert.equal(source.gauges[0].note, null); assert.equal(source.gauges[0].used, 100);
  const tray = trayRow(source, Date.parse('2026-11-04T11:00:00Z'));
  assert.equal(tray.gauges[0].stale, true); assert.equal(tray.gauges[0].left, 0);
  assert.equal(tray.error, collectionIssue(error).title);
});
test('a paused Hub source retains its last dated quota', () => {
  const collectedAt = '2026-11-04T10:00:00Z';
  const resetsAt = '2026-11-04T14:00:00Z';
  const snapshot = {
    hub_aliases: [],
    remote: {
      sources: [{ id: 'paused', label: 'Demo', origin: 'hub', provider: 'claude', enabled: false, last_observed: collectedAt, error: null }],
      latest: [{
        source: 'paused', account: 'a', kind: 'subscription', bucket: 'claude', window: 'session',
        window_minutes: 300, used: 35, status: 'stale', collected_at: collectedAt, resets_at: resetsAt,
      }],
      error: null,
    },
  } as unknown as Snapshot;
  const [source] = remoteSources(snapshot);
  assert.equal(source.health, 'disabled');
  assert.equal(source.observedAt, collectedAt);
  assert.equal(source.gauges.length, 1);
  assert.equal(source.gauges[0].used, 35);
  assert.equal(source.gauges[0].collectedAt, collectedAt);
  assert.equal(source.gauges[0].resetsAt, resetsAt);
  const tray = trayRow(source, Date.parse('2026-11-04T11:00:00Z'));
  assert.equal(tray.health, 'disabled');
  assert.equal(tray.gauges[0].left, 65);
  assert.equal(tray.gauges[0].stale, true);
});
test('comparisons report observed differences and disclose gaps and resets', () => {
  const points = [{ t: 1, used: 90, resetsAt: 2 }, { t: 3, used: 20, resetsAt: 5 }, { t: 4, used: 25, resetsAt: 5 }];
  const comparison = compareReadings(points, 1, [{ from: 1, to: 3, trailing: false }], [{ at: 2, kind: 'scheduled', confirmed: true }]);
  assert.equal(comparison?.delta, -65); assert.equal(comparison?.gap, true); assert.equal(comparison?.reset, true);
  assert.equal(compareReadings(points, null, [], [])?.delta, 5);
  assert.equal(compareReadings(points, 4, [], []), null);
  assert.equal(compareReadings(points, 99, [], []), null);
  assert.equal(compareReadings([], null, [], []), null);
});
