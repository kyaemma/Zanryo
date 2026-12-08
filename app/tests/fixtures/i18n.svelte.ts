// This fixture is compiled by Svelte in i18n.test.ts; it does not use tests/runes.ts.
// @ts-ignore Node test types are intentionally outside the frontend build.
import assert from 'node:assert/strict';
import { flushSync, untrack } from 'svelte';
import { i18n, tr } from '../../src/lib/i18n.svelte';
import { translateError } from '../../src/lib/backendErrors';
import { backend, type Snapshot } from '../../src/lib/backend';
import { app } from '../../src/lib/store.svelte';
import { HubFlow, hubFlows } from '../../src/lib/hubFlow.svelte';
import { stageOf } from '../../src/lib/sourceState';

const eligibilityFr = "Accès à Antigravity refusé. Vérifiez l'état de votre compte Google dans l'application officielle Antigravity, puis relancez la collecte.";
const eligibilityEn = 'Access to Antigravity denied. Check the status of your Google account in the official Antigravity app, then retry collection.';

function verifyEligibilityDiagnostic(expected: string) {
  const collectedAt = '2026-11-06T12:00:00Z';
  const gauges = [{ key: 'gemini/5h', provider: 'antigravity', bucket: 'gemini', window: '5h', minutes: 300, used: 40, resetsAt: null, stale: true, collectedAt, note: null }];
  for (const [origin, error] of [['local', eligibilityFr], ['hub', eligibilityEn]] as const) {
    const stage = stageOf({ origin, provider: 'antigravity', health: 'error', error, gauges, collecting: false, lastAttempt: collectedAt });
    assert.equal(stage.technical?.code, 'antigravity_eligibility_denied');
    assert.equal(stage.message, expected);
    assert.equal(stage.kept, true);
    assert.equal(stage.action, 'retry');
    assert.equal(translateError(error), expected);
  }
}

export function verify() {
  let translated = $derived(tr('Bonjour', 'Hello'));
  let error = $derived(translateError('Clé Hub requise.'));
  const rendered: string[] = [];
  const stop = $effect.root(() => {
    $effect(() => { rendered.push(tr('Bonjour', 'Hello')); });
  });
  flushSync();
  assert.equal(i18n.choice, 'auto');
  assert.equal(i18n.locale, 'fr');
  assert.equal(translated, 'Bonjour');
  assert.equal(rendered.at(-1), 'Bonjour');
  i18n.set('en');
  flushSync();
  assert.equal(i18n.locale, 'en');
  assert.equal(i18n.intl, 'en-US');
  assert.equal(translated, 'Hello');
  assert.equal(rendered.at(-1), 'Hello');
  assert.equal(localStorage.getItem('zanryo.ui.locale'), 'en');
  assert.equal(error, 'Hub key required.');
  verifyEligibilityDiagnostic(eligibilityEn);
  assert.equal(translateError('Version Antigravity trop ancienne (agy 1.0.0). Zanryo exige agy 1.1.11 ou plus récent.'), 'Antigravity version too old (agy 1.0.0). Zanryo requires agy 1.1.11 or newer.');
  assert.equal(translateError('Unknown diagnostic'), 'Unknown diagnostic');
  i18n.set('fr');
  flushSync();
  assert.equal(i18n.intl, 'fr-FR');
  assert.equal(translated, 'Bonjour');
  assert.equal(rendered.at(-1), 'Bonjour');
  assert.equal(localStorage.getItem('zanryo.ui.locale'), 'fr');
  assert.equal(error, 'Clé Hub requise.');
  verifyEligibilityDiagnostic(eligibilityFr);
  i18n.set('auto');
  flushSync();
  assert.equal(i18n.locale, 'fr');
  stop();
}

export function verifySystemEnglish() {
  i18n.set('en');
  i18n.set('auto');
  flushSync();
  assert.equal(i18n.choice, 'auto');
  assert.equal(i18n.locale, 'en');
  assert.equal(tr('Bonjour', 'Hello'), 'Hello');
}

export function verifyStorageEvent() {
  flushSync();
  assert.equal(i18n.choice, 'fr');
  assert.equal(i18n.locale, 'fr');
}

export function verifyStored(choice: 'fr' | 'en') {
  assert.equal(i18n.choice, choice);
  assert.equal(i18n.locale, choice);
  assert.equal(tr('Bonjour', 'Hello'), choice === 'fr' ? 'Bonjour' : 'Hello');
}

export async function verifyFlowErrors() {
  const original = backend.hubInstallations;
  backend.hubInstallations = async () => { throw 'Clé Hub requise.'; };
  app.snapshot = { hub_revision: 1, hub_context_revision: 1 } as Snapshot;
  try {
    for (const [locale, expected] of [['en', 'Hub key required.'], ['fr', 'Clé Hub requise.']] as const) {
      i18n.set(locale);
      const flow = new HubFlow('claude', 'Synthetic');
      await flow.run();
      assert.equal(flow.problem, 'prepare');
      assert.equal(flow.error, expected);
      flow.stop();
    }
  } finally {
    backend.hubInstallations = original;
    app.snapshot = null;
  }
}

export async function verifyFlowContext() {
  const originals = { ...backend };
  let resolve!: (rows: Awaited<ReturnType<typeof backend.hubInstallations>>) => void;
  backend.hubInstallations = () => new Promise((done) => { resolve = done; });
  let creates = 0;
  backend.createHubProviderSource = async () => { creates++; throw 'unexpected create'; };
  app.snapshot = { hub_revision: 1, hub_context_revision: 1 } as Snapshot;
  const flow = new HubFlow('claude', 'Synthetic');
  hubFlows.items = [flow];
  let cards = $derived(hubFlows.items.length);
  const stop = $effect.root(() => {
    $effect(() => {
      const revision = app.snapshot?.hub_context_revision;
      untrack(() => hubFlows.reset(revision));
    });
  });
  const running = flow.run();
  try {
    flushSync();
    for (const hub_revision of [2, 3]) {
      app.snapshot = { hub_revision, hub_context_revision: 1 } as Snapshot;
      flushSync();
      assert.equal(cards, 1);
      assert.equal(hubFlows.items[0], flow);
    }
    app.snapshot = { hub_revision: 4, hub_context_revision: 2 } as Snapshot;
    flushSync();
    assert.equal(cards, 0);
    resolve([{ provider: 'claude', status: 'ready', installable: true }]);
    await running;
    assert.equal(creates, 0);
  } finally {
    stop();
    flow.stop();
    hubFlows.reset(undefined);
    app.snapshot = null;
    Object.assign(backend, originals);
  }
}
