// These tests exercise async control flow with value-only runes, not Svelte reactivity.
import './runes';
// @ts-ignore Node test types are intentionally outside the frontend build.
import { afterEach, test } from 'node:test';
// @ts-ignore
import assert from 'node:assert/strict';
import { backend, type ProviderId, type Snapshot } from '../src/lib/backend';
import { app } from '../src/lib/store.svelte';
import { HubFlow, hubFlows } from '../src/lib/hubFlow.svelte';

const originals = { ...backend };
const flows: HubFlow[] = [];
afterEach(() => {
  hubFlows.reset(undefined);
  for (const flow of flows.splice(0)) flow.stop();
  Object.assign(backend, originals);
  app.snapshot = null;
});

test('local operation invalidation retains the Complete card and pending sign-in', async () => {
  app.snapshot = { hub_revision: 1, hub_context_revision: 1 } as Snapshot;
  backend.hubInstallations = async (revision) => {
    assert.equal(revision, 1);
    return [{ provider: 'claude', status: 'ready', installable: true }];
  };
  const pending = deferred<Awaited<ReturnType<typeof backend.createHubProviderSource>>>();
  const started = deferred<void>();
  backend.createHubProviderSource = (_id, _label, _provider, revision) => {
    assert.equal(revision, 1);
    started.resolve();
    return pending.promise;
  };
  backend.testHub = async () => { throw 'Configuration Hub modifiée pendant la requête ; résultat ignoré.'; };
  backend.providerLogin = async (_id, _provider, _action, _code, revision) => {
    assert.equal(revision, 1);
    return { state: 'awaiting_code' };
  };
  const value = flow();
  hubFlows.items = [value];
  const running = value.run();
  await started.promise;
  for (const hub_revision of [2, 3]) {
    // save_config(local interval), then clear_pending: only the operation revision changes.
    app.snapshot = { hub_revision, hub_context_revision: 1 } as Snapshot;
    hubFlows.reset(app.snapshot.hub_context_revision);
    assert.equal(hubFlows.items[0], value);
  }
  pending.resolve({ id: value.id, label: value.label, provider: 'claude', enabled: false, login_command: '' });
  await running;
  assert.equal(value.login?.state, 'awaiting_code');
  assert.equal(value.stage, 'connect');
  assert.equal(hubFlows.items[0], value);
});

function flow(provider: ProviderId = 'claude') {
  app.snapshot = { hub_revision: 1, hub_context_revision: 1 } as Snapshot;
  const value = new HubFlow(provider, 'Test source');
  flows.push(value);
  return value;
}
function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((done) => (resolve = done));
  return { promise, resolve };
}

test('changing Hub context during CLI setup must not create a source on the next Hub', async () => {
  const value = flow();
  const pending = deferred<Awaited<ReturnType<typeof backend.hubInstallations>>>();
  backend.hubInstallations = () => pending.promise;
  let creates = 0;
  backend.createHubProviderSource = async () => { creates++; throw 'unexpected create'; };
  const running = value.run();
  app.snapshot = { hub_revision: 2, hub_context_revision: 2 } as Snapshot;
  pending.resolve([{ provider: 'claude', status: 'ready', installable: true }]);
  await running;
  assert.equal(creates, 0);
});

test('changing Hub context during source creation must not start sign-in on the next Hub', async () => {
  const value = flow();
  backend.hubInstallations = async () => [{ provider: 'claude', status: 'ready', installable: true }];
  const pending = deferred<Awaited<ReturnType<typeof backend.createHubProviderSource>>>();
  const started = deferred<void>();
  backend.createHubProviderSource = () => { started.resolve(); return pending.promise; };
  let logins = 0;
  backend.providerLogin = async () => { logins++; return { state: 'pending', user_code: 'SYNTHETIC' }; };
  backend.testHub = async () => app.snapshot!;
  const running = value.run();
  await started.promise;
  app.snapshot = { hub_revision: 2, hub_context_revision: 2 } as Snapshot;
  pending.resolve({ id: value.id, label: value.label, provider: 'claude', enabled: false, login_command: '' });
  await running;
  assert.equal(logins, 0);
  assert.equal(value.login, null);
});

test('late sign-in instructions are discarded and stale flow actions make no further calls', async () => {
  const value = flow();
  backend.hubInstallations = async () => [{ provider: 'claude', status: 'ready', installable: true }];
  backend.createHubProviderSource = async () => ({ id: value.id, label: value.label, provider: 'claude', enabled: false, login_command: '' });
  backend.testHub = async () => app.snapshot!;
  const pending = deferred<Awaited<ReturnType<typeof backend.providerLogin>>>();
  const started = deferred<void>();
  let calls = 0;
  backend.providerLogin = () => { calls++; started.resolve(); return pending.promise; };
  backend.openProviderLogin = async () => { calls++; };
  backend.managedSource = async () => { calls++; throw 'unexpected read'; };
  const running = value.run();
  await started.promise;
  app.snapshot = { hub_revision: 2, hub_context_revision: 2 } as Snapshot;
  pending.resolve({ state: 'awaiting_code', verification_url: 'https://example.org', user_code: 'SYNTHETIC' });
  await running;
  await value.submitCode('SYNTHETIC');
  await value.cancel();
  await value.openBrowser();
  await value.readAgain();
  await value.run();
  assert.equal(calls, 1);
  assert.equal(value.login, null);
});

for (const provider of ['codex', 'claude', 'antigravity', 'grok'] as const) {
  test(`Complete ${provider}: automatic first reading is reused and absent quotas allow a manual retry`, async () => {
    const value = flow(provider);
    backend.hubInstallations = async () => [{ provider, status: 'ready', installable: true }];
    backend.createHubCodexSource = async () => ({ id: value.id, label: value.label, provider: 'codex', origin: 'hub' });
    backend.createHubProviderSource = async () => ({ id: value.id, label: value.label, provider, enabled: false, login_command: '' });
    backend.testHub = async () => app.snapshot!;
    backend.providerLogin = async () => ({ state: 'succeeded' });
    backend.startHubCodexLogin = async () => ({ state: 'succeeded' });
    backend.getHubCodexLogin = async () => ({ state: 'succeeded' });
    let reads = 0;
    backend.managedSource = async (_id, action) => {
      reads++;
      return { id: value.id, label: value.label, provider, enabled: action === 'test', ready: action === 'test', interval_minutes: 15, last_attempt: '2026-11-30T12:00:00Z' };
    };
    await value.run();
    await value['poll']();
    assert.equal(reads, 1);
    assert.equal(value.problem, 'read');
    assert.equal(value.stage, 'problem');
    await value.readAgain();
    assert.equal(reads, 2);
    assert.equal(value.stage, 'live');
    assert.equal(value.problem, null);
    assert.equal(value.interval, 15);
  });
}
