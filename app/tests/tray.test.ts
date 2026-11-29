// @ts-ignore Node's test runner types are not part of the frontend build.
import { describe, test } from 'node:test';
// @ts-ignore Node's test runner types are not part of the frontend build.
import assert from 'node:assert/strict';
import { MAX_TRAY_GAUGES, trayView } from '../src/lib/trayModel';
import { localSources, remoteSources } from '../src/lib/model';
import { hiddenCount, visibleGauges, windowChoices, windowId } from '../src/lib/visibility';
import type { RemoteWindow, Snapshot, SourceView } from '../src/lib/backend';

const NOW = Date.parse('2026-01-01T12:00:00Z');

const local = (id: string, label: string, overrides: Partial<SourceView> = {}): SourceView => ({
  source: { id, label, enabled: true, binary: '', codex_home: null },
  latest: {
    id: 'o', source_id: `identity-${id}`, label, provider: 'codex', observed_at: '2026-01-01T11:58:00Z',
    windows: [
      { bucket: 'codex', window: 'secondary', kind: 'subscription', window_minutes: 10080, used_percent: 61, resets_at: '2026-01-04T00:00:00Z' },
      { bucket: 'codex', window: 'primary', kind: 'subscription', window_minutes: 300, used_percent: 38, resets_at: '2026-01-01T13:35:00Z' },
    ],
  },
  last_attempt: '2026-01-01T11:58:00Z', error: null, freshness: 'fresh', collecting: false, identity: `identity-${id}`, ...overrides,
});

const win = (source: string, window: string, minutes: number, used: number, overrides: Partial<RemoteWindow> = {}): RemoteWindow => ({
  source, account: null, provider: 'claude', origin: 'hub', kind: 'subscription', bucket: 'claude', window, window_minutes: minutes,
  used, remaining: 100 - used, resets_at: null, collected_at: '2026-01-01T11:59:00Z', status: 'ok', provenance: 'hub', error: null, ...overrides,
});

const snapshot = (overrides: Partial<Snapshot> = {}): Snapshot =>
  ({
    config: { hub: { url: 'https://hub.example', enabled: true, sync_enabled: false, allow_insecure_local: false } },
    sources: [local('l1', 'Codex Windows')],
    remote: {
      sources: [
        { id: 'claude-vm', label: 'Claude VM', provider: 'claude', origin: 'hub', last_observed: null, last_attempt: null, error: null },
        { id: 'codex-vm', label: 'Codex VM', provider: 'codex', origin: 'hub', last_observed: null, last_attempt: null, error: null },
      ],
      latest: [
        win('claude-vm', 'seven_day', 10080, 45),
        win('claude-vm', 'five_hour', 300, 12),
        win('claude-vm', 'opus', 10080, 5),
        win('claude-vm', 'sonnet', 10080, 9),
        win('codex-vm', 'primary', 300, 72, { provider: 'codex', bucket: 'codex', status: 'stale' }),
      ],
      checked_at: '2026-01-01T11:59:00Z',
      error: null,
    },
    hub_aliases: [],
    has_hub_key: true,
    storage_error: null,
    read_only: false,
    ...overrides,
  }) as unknown as Snapshot;

describe('mini-fenêtre de la zone de notification', () => {
  test('résume les sources locales et du Hub avec le même vocabulaire que l’application', () => {
    const view = trayView(snapshot(), NOW);
    assert.deepEqual([view.summary.headline, view.summary.tone], ['1 source à vérifier', 'bad']);
    assert.deepEqual(view.summary.parts.map((p) => p.text), ['1 avec données anciennes']);
    assert.deepEqual(view.rows.map((r) => [r.label, r.origin, r.health]), [
      ['Codex Windows', 'local', 'fresh'],
      ['Claude VM', 'hub', 'fresh'],
      ['Codex VM', 'hub', 'stale'],
    ]);
    assert.equal(view.notice, null);
    // Tout frais : titre court, aucun détail d’anomalie.
    const fresh = trayView(snapshot({ remote: { ...snapshot().remote, latest: snapshot().remote.latest.map((w) => ({ ...w, status: 'ok' as const })) } }), NOW);
    assert.deepEqual([fresh.summary.headline, fresh.summary.tone, fresh.summary.parts], ['Tout est à jour', 'ok', []]);
    // Aucun statut individuel n’est attendu : seules les lignes non nominales en portent un.
    assert.deepEqual(fresh.rows.map((r) => r.health), ['fresh', 'fresh', 'fresh']);
  });

  test('libellés personnalisés : alias du Hub et nom local, jamais l’original', () => {
    const view = trayView(snapshot({ hub_aliases: [{ source_id: 'claude-vm', label: 'Claude serveur' }] }), NOW);
    assert.deepEqual(view.rows.map((r) => r.label), ['Codex Windows', 'Claude serveur', 'Codex VM']);
  });

  test('fenêtres essentielles : la plus contrainte d’abord, même si elle est hebdomadaire', () => {
    const claude = trayView(snapshot(), NOW).rows[1];
    assert.equal(MAX_TRAY_GAUGES, 3);
    assert.deepEqual(claude.gauges.map((g) => [g.window, g.left]), [['7 jours', 55], ['5 h', 88], ['7 jours', 91]]);
    assert.equal(claude.more, 1);
    const codex = trayView(snapshot(), NOW).rows[0];
    assert.deepEqual(codex.gauges.map((g) => [g.window, g.left]), [['7 jours', 39], ['5 h', 62]]);
    assert.equal(codex.more, 0);
  });

  test('un pourcentage restant n’est jamais inventé : valeurs anciennes signalées comme telles', () => {
    const stale = trayView(snapshot(), NOW).rows[2];
    assert.deepEqual([stale.gauges[0].left, stale.gauges[0].stale], [28, true]);
    assert.match(stale.gauges[0].title, /Données anciennes/);
    const waiting = trayView(snapshot({ sources: [local('w', 'Codex attente', { latest: null, freshness: 'missing', last_attempt: null })] }), NOW).rows[0];
    assert.deepEqual([waiting.health, waiting.gauges.length, waiting.measured], ['missing', 0, null]);
  });

  test('Hub injoignable : dernières valeurs conservées et avertissement lisible', () => {
    const down = snapshot({ remote: { ...snapshot().remote, error: 'Hub indisponible' } });
    const view = trayView(down, NOW);
    assert.equal(view.notice?.kind, 'warn');
    assert.match(view.notice!.text, /injoignable/);
    assert.equal(view.rows.length, 3);
    assert.equal(view.rows[1].gauges[0].left, 55);
    assert.ok(view.rows[1].gauges.every(g => g.stale));
  });

  test('Hub désactivé ou sans clé : ses sources ne sont pas montrées, la collecte locale reste', () => {
    for (const hidden of [
      snapshot({ config: { hub: { url: 'https://hub.example', enabled: false } } as Snapshot['config'] }),
      snapshot({ has_hub_key: false }),
    ]) {
      const view = trayView(hidden, NOW);
      assert.deepEqual(view.rows.map((r) => r.label), ['Codex Windows']);
      assert.equal(view.summary.headline, 'Tout est à jour');
      assert.equal(view.notice, null);
    }
  });

  test('beaucoup de sources : toutes présentes dans la liste défilante', () => {
    const many = snapshot({ sources: Array.from({ length: 12 }, (_, i) => local(`s${i}`, `Source ${i}`)) });
    const view = trayView(many, NOW);
    assert.equal(view.rows.length, 14);
    assert.equal(view.summary.headline, '1 source à vérifier');
  });

  test('aucune source : état vide sans chiffres fictifs ; stockage en erreur signalé', () => {
    const empty = trayView(snapshot({ sources: [], has_hub_key: false }), NOW);
    assert.equal(empty.rows.length, 0);
    assert.deepEqual([empty.summary.headline, empty.summary.tone], ['Rien à suivre pour l’instant', 'none']);
    const broken = trayView(snapshot({ storage_error: 'Fichier illisible' }), NOW);
    assert.equal(broken.notice?.kind, 'bad');
  });

  test('reprend l’état honnête de l’application : un quota absent n’est pas une panne', () => {
    const view = trayView(
      snapshot({
        sources: [
          local('q', 'Grok', { latest: null, error: 'Quota Grok indisponible.', freshness: 'stale' }),
          local('c', 'Agy', { latest: null, error: 'Exécutable agy indisponible.', freshness: 'stale' }),
        ],
      }),
      NOW,
    );
    const stages = view.rows.filter((r) => r.origin === 'local').map((r) => [r.stage.label, r.stage.tone]);
    assert.deepEqual(stages, [
      ['Quotas indisponibles', 'info'],
      ['CLI introuvable', 'warn'],
    ]);
  });

  test('fenêtres masquées : retirées de la ligne, la source disparaît si tout est masqué, le résumé reste complet', () => {
    const snap = snapshot();
    const codex = localSources(snap)[0];
    const claude = remoteSources(snap)[0];
    const fiveHour = codex.gauges.find((g) => g.minutes === 300)!;
    // Codex : seule la fenêtre de 5 h masquée.
    const one = new Set([windowId(codex.key, fiveHour.key)]);
    assert.deepEqual(visibleGauges(codex, one).map((g) => g.minutes), [10080]);
    assert.equal(hiddenCount(codex, one), 1);
    const view = trayView(snap, NOW, one);
    assert.deepEqual(view.rows[0].gauges.map((g) => g.window), ['7 jours']);
    assert.equal(view.rows[0].more, 0);
    // La même durée reste visible sur une autre source.
    assert.ok(view.rows[1].gauges.some((g) => g.window === '5 h'));
    // Claude entièrement masqué : plus de ligne, mais toujours compté dans le résumé.
    const all = new Set(claude.gauges.map((g) => windowId(claude.key, g.key)));
    const without = trayView(snap, NOW, all);
    assert.deepEqual(without.rows.map((r) => r.label), ['Codex Windows', 'Codex VM']);
    assert.equal(without.summary.headline, trayView(snap, NOW).summary.headline);
  });

  test('libellés du choix : la durée, et ce qui distingue deux fenêtres de même durée', () => {
    const claude = remoteSources(snapshot())[0];
    assert.deepEqual(windowChoices(claude).map((c) => [c.label, c.detail]), [
      ['7 jours', 'seven_day'],
      ['5 h', null],
      ['7 jours', 'opus'],
      ['7 jours', 'sonnet'],
    ]);
  });
});
