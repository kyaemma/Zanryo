// @ts-ignore Node's test runner types are not part of the frontend build.
import { describe, test } from 'node:test';
// @ts-ignore Node's test runner types are not part of the frontend build.
import assert from 'node:assert/strict';
import { checkLabel, defaultLabel } from '../src/lib/labels';
import { bucketName, describeGauge } from '../src/lib/gauge';
import { rowSpan } from '../src/lib/masonry';
import { healthLabel, hubState, localSources, railStatus, remoteSources, summaryLine, tally, type Health, type QuotaGauge, type QuotaSource } from '../src/lib/model';
import type { RemoteWindow, Snapshot, SourceView } from '../src/lib/backend';

const NOW = Date.parse('2026-01-01T12:00:00Z');

const view = (id: string, label: string, overrides: Partial<SourceView> = {}, enabled = true): SourceView => ({
  source: { id, label, enabled, binary: '', codex_home: null },
  latest: {
    id: `obs-${id}`, source_id: `identity-${id}`, label, provider: 'codex', observed_at: '2026-01-01T11:58:00Z',
    windows: [{ bucket: 'codex', window: 'primary', kind: 'subscription', window_minutes: 300, used_percent: 30 }],
  },
  last_attempt: '2026-01-01T11:58:00Z', error: null, freshness: 'fresh', collecting: false, identity: `identity-${id}`, ...overrides,
});

const win = (source: string, overrides: Partial<RemoteWindow> = {}): RemoteWindow => ({
  source, account: null, provider: 'codex', origin: 'hub', kind: 'subscription', bucket: 'codex', window: 'primary',
  window_minutes: 300, used: 20, remaining: 80, resets_at: null, collected_at: '2026-01-01T11:59:00Z', status: 'ok',
  provenance: 'fixture', error: null, ...overrides,
});

const snapshot = (overrides: Partial<Snapshot> = {}): Snapshot =>
  ({
    config: { hub: { url: 'https://hub.example', enabled: true, sync_enabled: false, allow_insecure_local: false } },
    sources: [view('local-1', 'Codex bureau')],
    remote: {
      sources: [
        { id: 'codex-vm', label: 'Codex VM', provider: 'codex', origin: 'hub', last_observed: null, last_attempt: null, error: null },
        { id: 'claude-vm', label: 'Claude VM', provider: 'claude', origin: 'hub', last_observed: null, last_attempt: null, error: null },
      ],
      latest: [win('codex-vm'), win('claude-vm', { provider: 'claude' })],
      checked_at: '2026-01-01T11:59:00Z',
      error: null,
    },
    hub_aliases: [],
    has_hub_key: true,
    read_only: false,
    ...overrides,
  }) as unknown as Snapshot;

describe('vocabulaire d’état', () => {
  test('« À jour » et « Données anciennes » remplacent « Fraîche » et « Périmée »', () => {
    assert.equal(healthLabel.fresh, 'À jour');
    assert.equal(healthLabel.stale, 'Données anciennes');
    assert.equal(healthLabel.missing, 'En attente');
    assert.equal(healthLabel.error, 'Collecte échouée');
    assert.equal(healthLabel.disabled, 'Désactivée');
    for (const text of Object.values(healthLabel)) assert.doesNotMatch(text, /fra[iî]che|p[ée]rim|actif/i);
  });

  test('un Hub connecté ne rend pas ses chiffres « à jour » : activité et fraîcheur restent distinctes', () => {
    const stale = snapshot({
      remote: { ...snapshot().remote, latest: [win('codex-vm', { status: 'stale' }), win('claude-vm')] },
    });
    const sources = remoteSources(stale);
    assert.equal(hubState(stale), 'connected');
    assert.equal(railStatus(stale).hub, 'Hub connecté');
    assert.equal(sources.find((s) => s.id === 'codex-vm')!.health, 'stale');
    assert.equal(sources.find((s) => s.id === 'claude-vm')!.health, 'fresh');
  });

  test('un source locale activée mais jamais mesurée est « en attente », pas « à jour »', () => {
    const waiting = localSources(snapshot({ sources: [view('l', 'L', { latest: null, freshness: 'missing', last_attempt: null })] }))[0];
    assert.equal(waiting.health, 'missing');
  });
});

describe('résumé de l’aperçu', () => {
  const sources = (health: Health[]) => health.map((h) => ({ health: h }) as QuotaSource);

  test('tout frais : une phrase globale et un rond vert, sans détail ni indicateur par source', () => {
    const snap = snapshot({ sources: [view('l', 'Codex bureau')] });
    const all = [...localSources(snap), ...remoteSources(snap)];
    // Trois sources, trois fenêtres : on compte des sources, jamais des fenêtres.
    assert.equal(all.reduce((n, s) => n + s.gauges.length, 0), 3);
    const line = summaryLine(tally(all));
    assert.deepEqual([line.headline, line.tone, line.allFresh, line.parts], ['Toutes les sources sont à jour', 'ok', true, []]);
    assert.equal(summaryLine(tally(all), true).headline, 'Tout est à jour');
  });

  test('au moins une source non fraîche : rond rouge et « N sources à vérifier », jamais « à jour »', () => {
    const mixed = summaryLine(tally(sources(['fresh', 'fresh', 'stale', 'missing', 'error', 'disabled'])));
    assert.deepEqual([mixed.headline, mixed.tone, mixed.allFresh], ['3 sources à vérifier', 'bad', false]);
    assert.deepEqual(mixed.parts.map((p) => p.text), ['1 avec données anciennes', '1 en attente', '1 en erreur', '1 désactivée']);
    for (const bad of ['stale', 'missing', 'error'] as const) {
      const one = summaryLine(tally(sources(['fresh', 'fresh', bad])));
      assert.deepEqual([one.headline, one.tone, one.allFresh], ['1 source à vérifier', 'bad', false]);
      assert.equal(summaryLine(tally(sources([bad])), true).headline, '1 source à vérifier');
    }
  });

  test('désactivée : jamais présentée comme fraîche, sans rendre le résumé des sources suivies inexact', () => {
    const withOff = summaryLine(tally(sources(['fresh', 'disabled'])));
    assert.deepEqual([withOff.headline, withOff.tone], ['Toutes les sources sont à jour', 'ok']);
    assert.deepEqual(withOff.parts.map((p) => p.text), ['1 désactivée']);
    const off = summaryLine(tally(sources(['disabled', 'disabled'])));
    assert.deepEqual([off.headline, off.tone], ['Aucune source suivie', 'none']);
    const none = summaryLine(tally([]));
    assert.deepEqual([none.tone, none.parts.length], ['none', 0]);
  });

  test('pied de navigation : sources locales activées et Hub, sans mélanger fraîcheur et activité', () => {
    assert.deepEqual(railStatus(snapshot()), { local: '1 source locale', hub: 'Hub connecté', hubState: 'connected' });
    const down = snapshot({ remote: { ...snapshot().remote, error: 'Hub indisponible' } });
    assert.equal(railStatus(down).hub, 'Hub injoignable');
    const none = snapshot({ sources: [], has_hub_key: false });
    assert.deepEqual(railStatus(none), { local: '', hub: 'Hub non connecté', hubState: 'off' });
    const paused = snapshot({ sources: [view('a', 'A'), view('b', 'B', {}, false), view('c', 'C', {}, false)] });
    assert.equal(railStatus(paused).local, '1 source locale · 2 en pause');
    assert.equal(railStatus(snapshot({ sources: [view('b', 'B', {}, false)] })).local, '1 source locale en pause');
    const disabledHub = snapshot({ config: { hub: { url: 'https://hub.example', enabled: false } } as Snapshot['config'] });
    assert.equal(railStatus(disabledHub).hubState, 'off');
  });
});

describe('alias de sources du Hub', () => {
  test('l’alias s’applique par identifiant de source et garde le libellé d’origine', () => {
    const snap = snapshot({ hub_aliases: [{ source_id: 'codex-vm', label: 'Codex serveur' }] });
    const [codex, claude] = remoteSources(snap);
    assert.equal(codex.label, 'Codex serveur');
    assert.equal(codex.hubLabel, 'Codex VM');
    assert.equal(claude.label, 'Claude VM');
    assert.equal(claude.hubLabel, null);
  });

  test('un alias n’atteint ni une source locale de même identifiant ni une autre source de même libellé', () => {
    const twin = snapshot({
      sources: [view('codex-vm', 'Codex VM')],
      hub_aliases: [{ source_id: 'codex-vm', label: 'Alias Hub' }],
      remote: {
        ...snapshot().remote,
        sources: [
          { id: 'codex-vm', label: 'Codex', provider: 'codex', origin: 'hub', last_observed: null, last_attempt: null, error: null },
          { id: 'codex-vm-2', label: 'Codex', provider: 'codex', origin: 'client', last_observed: null, last_attempt: null, error: null },
        ],
      },
    });
    assert.equal(localSources(twin)[0].label, 'Codex VM');
    const [aliased, other] = remoteSources(twin);
    assert.deepEqual([aliased.label, other.label], ['Alias Hub', 'Codex']);
    assert.notEqual(aliased.key, other.key);
  });

  test('snapshot sans alias (ancien backend) et alias identique au libellé', () => {
    const legacy = snapshot();
    delete (legacy as Partial<Snapshot>).hub_aliases;
    assert.equal(remoteSources(legacy)[0].label, 'Codex VM');
    const same = snapshot({ hub_aliases: [{ source_id: 'codex-vm', label: 'Codex VM' }] });
    assert.equal(remoteSources(same)[0].hubLabel, null);
  });
});

describe('validation des noms', () => {
  const snap = snapshot({
    sources: [view('a', 'Codex bureau'), view('b', 'Codex portable')],
    hub_aliases: [{ source_id: 'claude-vm', label: 'Claude perso' }],
  });
  const local = (id: string) => localSources(snap).find((s) => s.id === id)!;
  const hub = (id: string) => remoteSources(snap).find((s) => s.id === id)!;

  test('vide, trop long (en octets), caractères de contrôle', () => {
    assert.equal(checkLabel(snap, local('a'), '   '), 'empty');
    assert.equal(checkLabel(snap, local('a'), 'é'.repeat(61)), 'long');
    assert.equal(checkLabel(snap, local('a'), 'é'.repeat(60)), null);
    assert.equal(checkLabel(snap, local('a'), 'a\u0007b'), 'control');
    assert.equal(checkLabel(snap, local('a'), '  Codex perso  '), null);
  });

  test('doublons : sans casse, dans la même famille seulement, la source elle-même exclue', () => {
    assert.equal(checkLabel(snap, local('a'), 'codex PORTABLE'), 'duplicate');
    assert.equal(checkLabel(snap, local('a'), 'Codex bureau'), null);
    // Un alias Hub peut porter le nom d’une source locale : l’origine reste affichée sur la carte.
    assert.equal(checkLabel(snap, hub('codex-vm'), 'Codex bureau'), null);
    assert.equal(checkLabel(snap, hub('codex-vm'), 'claude PERSO'), 'duplicate');
    assert.equal(checkLabel(snap, hub('claude-vm'), 'Claude perso'), null);
  });

  test('champ vidé : nom par défaut (fournisseur, numéroté si pris) ou nom d’origine du Hub', () => {
    assert.equal(defaultLabel(snap, local('a')), 'Codex');
    const taken = snapshot({ sources: [view('a', 'Codex'), view('b', 'Codex portable'), view('c', 'Codex 2')] });
    const mine = (id: string) => localSources(taken).find((s) => s.id === id)!;
    // La source qui porte déjà « Codex » le garde ; les autres prennent le premier numéro libre.
    assert.equal(defaultLabel(taken, mine('a')), 'Codex');
    assert.equal(defaultLabel(taken, mine('b')), 'Codex 3');
    assert.equal(defaultLabel(snap, hub('claude-vm')), 'Claude VM');
    assert.equal(defaultLabel(snap, hub('codex-vm')), 'Codex VM');
  });
});

describe('réinitialisation prévue', () => {
  const gauge = (resetsAt: string | null, stale = false): QuotaGauge => ({
    key: 'k', provider: 'codex', minutes: 300, bucket: 'codex', window: 'primary', used: 40, resetsAt, stale, collectedAt: '2026-01-01T10:00:00Z', note: null,
  });

  test('une échéance passée n’est pas présentée comme une réinitialisation confirmée', () => {
    const v = describeGauge(gauge('2026-01-01T11:00:00Z', true), 'stale', NOW);
    assert.ok(v.reset?.past);
    assert.match(v.reset!.text, /prévue/);
    assert.match(v.reset!.text, /à confirmer/);
    assert.doesNotMatch(v.reset!.text, /^Réinitialisée/);
    assert.match(v.aria, /non confirmée/);
    assert.equal(v.left, 60);
    assert.match(v.staleNote ?? '', /Données anciennes/);
  });

  test('reset inconnu ou futur', () => {
    assert.equal(describeGauge(gauge(null), 'fresh', NOW).reset?.text, 'Réinitialisation inconnue');
    const future = describeGauge(gauge('2026-01-01T14:00:00Z'), 'fresh', NOW);
    assert.match(future.reset!.text, /dans 2 h/);
    assert.equal(future.reset!.past, false);
  });

  test('session Claude non démarrée : seulement à 0 % sans échéance, et seulement chez Claude', () => {
    const session = (over: Partial<QuotaGauge>): QuotaGauge => ({ ...gauge(null), provider: 'claude', bucket: 'claude', window: 'session', used: 0, ...over });
    const idle = describeGauge(session({}), 'fresh', NOW);
    assert.equal(idle.reset?.text, 'Session non démarrée');
    assert.match(idle.aria, /session non démarrée/);
    assert.equal(describeGauge(session({ used: 3 }), 'fresh', NOW).reset?.text, 'Réinitialisation inconnue');
    assert.equal(describeGauge(session({ window: 'seven_day' }), 'fresh', NOW).reset?.text, 'Réinitialisation inconnue');
    assert.equal(describeGauge(session({ provider: 'antigravity' }), 'fresh', NOW).reset?.text, 'Réinitialisation inconnue');
    assert.match(describeGauge(session({ resetsAt: '2026-01-01T14:00:00Z' }), 'fresh', NOW).reset!.text, /dans 2 h/);
  });

  test('les groupes Antigravity ont un nom lisible, les identifiants restent les clés', () => {
    assert.equal(bucketName('antigravity', '3p'), 'Claude et GPT');
    assert.equal(bucketName('antigravity', 'gemini'), 'Gemini');
    assert.equal(bucketName('antigravity', 'nouveau'), 'nouveau');
    assert.equal(bucketName('codex', '3p'), '3p');
  });

  test('un identifiant inconnu reste tel quel, même s’il porte le nom d’une propriété héritée', () => {
    const inherited = ['constructor', '__proto__', 'toString', 'hasOwnProperty', 'valueOf', '__defineGetter__'];
    for (const name of inherited) {
      assert.equal(bucketName('antigravity', name), name);
      assert.equal(bucketName(name, name), name);
      assert.equal(bucketName(name, 'gemini'), 'gemini');
    }
  });
});

describe('cartes en colonnes sans trou', () => {
  test('une carte occupe sa hauteur plus l’écart, arrondie vers le haut, jamais zéro', () => {
    assert.equal(rowSpan(256, 14), 135);
    assert.equal(rowSpan(255, 14, 2), 135);
    assert.equal(rowSpan(0, 0), 1);
  });
});
