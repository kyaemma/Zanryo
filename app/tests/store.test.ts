import './runes';
// @ts-ignore Node test types are intentionally outside the frontend build.
import { afterEach, test } from 'node:test';
// @ts-ignore
import assert from 'node:assert/strict';
import { backend, type ConfigChange, type Snapshot } from '../src/lib/backend';
import { app } from '../src/lib/store.svelte';

const original = { ...backend };
afterEach(() => {
  Object.assign(backend, original);
  app.snapshot = null;
});

function reading(snapshot_revision: number, a: boolean, b: boolean): Snapshot {
  return {
    snapshot_revision,
    config: { sources: [{ id: 'a', enabled: a }, { id: 'b', enabled: b }] },
  } as Snapshot;
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((done) => (resolve = done));
  return { promise, resolve };
}

for (const newerFirst of [true, false]) {
  test(`store keeps the latest native capture when ${newerFirst ? 'the mutation' : 'the read'} replies first`, async () => {
    app.snapshot = reading(1, true, true);
    const old = deferred<Snapshot>();
    const changed = deferred<Snapshot>();
    backend.snapshot = () => old.promise;
    backend.renameSource = () => changed.promise;
    const reload = app.reload();
    const action = app.run('rename:a', async () => (app.snapshot = await backend.renameSource('a', 'Synthetic')));

    const completeRead = async () => {
      old.resolve(reading(2, true, true));
      await reload;
    };
    const completeAction = async () => {
      changed.resolve(reading(3, false, true));
      assert.ok(await action);
    };
    if (newerFirst) {
      await completeAction();
      await completeRead();
    } else {
      await completeRead();
      await completeAction();
    }
    assert.equal(app.snapshot?.snapshot_revision, 3);
    assert.equal(app.snapshot?.config.sources[0].enabled, false);
  });

  test(`independent source actions send targeted changes and keep both results when ${newerFirst ? 'the newer' : 'the older'} reply arrives first`, async () => {
    app.snapshot = reading(1, true, true);
    const calls: [ConfigChange, number][] = [];
    const first = deferred<Snapshot>();
    const second = deferred<Snapshot>();
    backend.changeConfig = (change, revision) => {
      calls.push([change, revision]);
      return calls.length === 1 ? first.promise : second.promise;
    };
    const a = { kind: 'source_enabled', id: 'a', enabled: false } as const;
    const b = { kind: 'source_enabled', id: 'b', enabled: false } as const;
    const pauseA = app.changeConfig('source:a', a);
    const pauseB = app.changeConfig('source:b', b);
    assert.deepEqual(calls, [[a, 1], [b, 1]]);

    const completeA = async () => {
      first.resolve(reading(2, false, true));
      assert.equal(await pauseA, true);
    };
    const completeB = async () => {
      second.resolve(reading(3, false, false));
      assert.equal(await pauseB, true);
    };
    if (newerFirst) {
      await completeB();
      await completeA();
    } else {
      await completeA();
      await completeB();
    }
    assert.deepEqual(app.snapshot?.config.sources.map((row) => row.enabled), [false, false]);
  });
}

test('a confirmed removal keeps the snapshot revision from when the dialog opened', async () => {
  const whenOpened = reading(1, true, true);
  app.snapshot = whenOpened;
  app.snapshot = reading(2, true, true);
  backend.changeConfig = async (_change, revision) => {
    assert.equal(revision, whenOpened.snapshot_revision);
    return reading(3, false, true);
  };
  const removed = await app.changeConfig('remove:a', { kind: 'remove_source', id: 'a' }, undefined, whenOpened.snapshot_revision);
  assert.equal(removed, true);
});
