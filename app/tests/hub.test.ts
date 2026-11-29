// @ts-ignore Node's test runner types are not part of the frontend build.
import { describe, test } from 'node:test';
// @ts-ignore Node's test runner types are not part of the frontend build.
import assert from 'node:assert/strict';
import { supportedCodexSources } from '../src/lib/hubCapabilities';
import { localSources, remoteSources, shownRemote } from '../src/lib/model';
import type { HubCodexSourceDetail, RemoteWindow, Snapshot } from '../src/lib/backend';

const detail = (id: string): HubCodexSourceDetail => ({ id, label: id, provider: 'codex', origin: 'hub', login: { state: 'idle' } });

describe('Hub authorization capabilities', () => {
  test('only confirmed managed Codex sources can be authorized', async () => {
    const calls: string[] = [];
    const sources = [
      { id: 'managed', origin: 'hub', provider: 'codex' },
      { id: 'legacy', origin: 'hub', provider: 'codex' },
      { id: 'offline', origin: 'hub', provider: 'codex' },
      { id: 'wrong-detail', origin: 'hub', provider: 'codex' },
      { id: 'claude', origin: 'hub', provider: 'claude' },
      { id: 'other', origin: 'hub', provider: 'other' },
      { id: 'client', origin: 'client', provider: 'codex' },
      { id: 'local', origin: 'local', provider: 'codex' },
    ];
    const result = await supportedCodexSources(sources, async (id) => {
      calls.push(id);
      if (id === 'legacy' || id === 'offline') throw new Error(id === 'legacy' ? '404' : 'network');
      return detail(id === 'wrong-detail' ? 'another' : id);
    });
    assert.deepEqual(result, ['managed']);
    assert.deepEqual(calls, ['managed', 'legacy', 'offline', 'wrong-detail']);
  });
});

const window = (account: string | null, overrides: Partial<RemoteWindow> = {}): RemoteWindow => ({
  source: 'shared', account, provider: 'codex', origin: 'hub', kind: 'subscription', bucket: 'codex',
  window: 'primary', window_minutes: 300, used: 25, remaining: 75, resets_at: null,
  collected_at: '2026-01-01T00:00:00Z', status: 'ok', provenance: 'fixture', error: null, ...overrides,
});

test('historical accounts retain every gauge with distinct collision-safe keys', () => {
  const snapshot = {
    sources: [{ source: { id: 'shared', label: 'Local', enabled: true }, latest: null, last_attempt: null, error: null, freshness: 'missing', collecting: false, identity: null }],
    remote: {
      sources: [{ id: 'shared', label: 'Hub', provider: 'codex', origin: 'hub', last_observed: null, last_attempt: null, error: null }],
      latest: [window('alias-a'), window('alias-b', { used: 40, status: 'stale' }), window(null, { bucket: 'a/b', window: 'c' }), window(null, { bucket: 'a', window: 'b/c' })],
    },
  } as unknown as Snapshot;
  const local = localSources(snapshot)[0];
  const remote = remoteSources(snapshot)[0];
  assert.notEqual(local.key, remote.key);
  assert.deepEqual(remote.gauges.map((g) => g.used), [25, 40, 25, 25]);
  assert.equal(new Set(remote.gauges.map((g) => g.key)).size, 4);
  assert.equal(remote.health, 'stale');
});

test('les relevés envoyés par ce PC ne doublent pas ses cartes, ceux des autres sur demande', () => {
  const src = (id: string, origin: string) => ({ id, label: id, provider: 'codex', origin, last_observed: null, last_attempt: null, error: null });
  const snapshot = {
    hub_aliases: [],
    sources: [{ identity: 'mine' }, { identity: null }],
    remote: { sources: [src('managed', 'hub'), src('mine', 'client'), src('other', 'client')], latest: [], checked_at: null, error: null },
  } as unknown as Snapshot;
  assert.deepEqual(shownRemote(snapshot, false).map((s) => s.id), ['managed']);
  assert.deepEqual(shownRemote(snapshot, true).map((s) => s.id), ['managed', 'other']);
});
