// @ts-ignore Node test types are intentionally outside the frontend build.
import process from 'node:process';
// @ts-ignore Node's test runner types are not part of the frontend build.
import { describe, test } from 'node:test';
// @ts-ignore Node's test runner types are not part of the frontend build.
import assert from 'node:assert/strict';
import {
  availableRanges,
  buildSeries,
  defaultRange,
  domainFor,
  findGaps,
  findResets,
  gapThreshold,
  inDomain,
  nearestIndex,
  niceTicks,
  summarize,
  valueOf,
  type SeriesPoint,
} from '../src/lib/stats';
import type { HistoryPoint } from '../src/lib/backend';

const MIN = 60_000;
const HOUR = 60 * MIN;
const DAY = 24 * HOUR;
const NOW = Date.parse('2026-02-10T12:00:00Z');

const raw = (minutesAgo: number, used: number, extra: Partial<HistoryPoint> = {}): HistoryPoint => ({
  source: 'codex-vm', account: null, provider: 'codex', origin: 'hub', kind: 'subscription', bucket: 'codex', window: 'primary',
  window_minutes: 300, used, resets_at: null, collected_at: new Date(NOW - minutesAgo * MIN).toISOString(), ...extra,
});
const pt = (minutesAgo: number, used: number, resetsInMin: number | null = null): SeriesPoint => ({
  t: NOW - minutesAgo * MIN, used, resetsAt: resetsInMin === null ? null : NOW - minutesAgo * MIN + resetsInMin * MIN,
});
/** Une mesure toutes les 15 minutes, de la plus ancienne à la plus récente. */
const regular = (count: number, startAgo = (count - 1) * 15) => Array.from({ length: count }, (_, i) => pt(startAgo - i * 15, 10 + i));

describe('séries d’historique', () => {
  test('une série par fenêtre, triée par date ; les comptes historiques ne sont jamais fusionnés', () => {
    const series = buildSeries([
      raw(10, 40),
      raw(30, 20, { account: 'alias-b' }),
      raw(20, 25),
      raw(10, 60, { window: 'secondary', window_minutes: 10080 }),
      raw(30, 15),
      raw(40, 35, { account: 'alias-b' }),
    ]);
    assert.equal(series.length, 3);
    // Compte courant d’abord, fenêtres de la plus courte à la plus longue, comptes historiques ensuite.
    assert.deepEqual(series.map((s) => [s.account, s.window]), [['', 'primary'], ['', 'secondary'], ['alias-b', 'primary']]);
    assert.deepEqual(series[0].points.map((p) => p.used), [15, 25, 40]);
    assert.ok(series[0].points.every((p, i, all) => i === 0 || all[i - 1].t < p.t));
    assert.deepEqual(series[2].points.map((p) => p.used), [35, 20]);
  });

  test('la durée de la fenêtre fait partie de l’identité de la série', () => {
    const series = buildSeries([raw(10, 10), raw(20, 12, { window_minutes: 60 })]);
    assert.equal(series.length, 2);
  });

  test('doublons exacts écartés, valeurs illisibles ignorées, aucune valeur inventée', () => {
    const series = buildSeries([raw(10, 40), raw(10, 40), raw(5, Number.NaN), raw(5, 41, { collected_at: 'pas une date' }), raw(1, 0)]);
    assert.deepEqual(series[0].points.map((p) => p.used), [40, 0]);
    assert.deepEqual(buildSeries([]), []);
  });

  test('utilisé et restant restent cohérents', () => {
    assert.equal(valueOf(37.5, 'used'), 37.5);
    assert.equal(valueOf(37.5, 'remaining'), 62.5);
    assert.equal(valueOf(100, 'remaining'), 0);
    assert.equal(valueOf(0, 'remaining'), 100);
  });
});

describe('plages de temps', () => {
  test('une plage n’est proposée que si l’historique la couvre entièrement', () => {
    assert.deepEqual(availableRanges([], NOW), []);
    assert.deepEqual(availableRanges(regular(10), NOW), ['all']);
    assert.deepEqual(availableRanges([pt(7 * 60, 10), pt(0, 20)], NOW), ['6h', 'all']);
    assert.deepEqual(availableRanges([pt(40 * 60, 10), pt(0, 20)], NOW), ['6h', '24h', 'all']);
    assert.deepEqual(availableRanges([pt(8 * 24 * 60, 10), pt(0, 20)], NOW), ['6h', '24h', '7d', 'all']);
    assert.deepEqual(availableRanges([pt(31 * 24 * 60, 10), pt(0, 20)], NOW), ['6h', '24h', '7d', '30d', 'all']);
  });

  test('plage par défaut : la plus grande jusqu’à 7 jours, sinon tout', () => {
    assert.equal(defaultRange(['all']), 'all');
    assert.equal(defaultRange(['6h', 'all']), '6h');
    assert.equal(defaultRange(['6h', '24h', '7d', '30d', 'all']), '7d');
  });

  test('« Tout » commence à la première mesure, sans marge vide', () => {
    const points = [pt(180, 10), pt(0, 20)];
    assert.deepEqual(domainFor('all', points, NOW), [NOW - 180 * MIN, NOW]);
    assert.deepEqual(domainFor('24h', points, NOW), [NOW - DAY, NOW]);
    assert.equal(inDomain(points, domainFor('6h', points, NOW)).length, 2);
    assert.equal(inDomain([pt(400, 1), pt(10, 2)], domainFor('6h', points, NOW)).length, 1);
  });
});

describe('trous de collecte', () => {
  const withHole = [...regular(8, 300), pt(60, 50), pt(45, 52), pt(30, 55), pt(15, 56), pt(0, 57)];

  test('un trou est un trou : aucune mesure n’est inventée pour le combler', () => {
    const gaps = findGaps(withHole, NOW);
    assert.equal(gaps.length, 1);
    assert.deepEqual([gaps[0].from, gaps[0].to, gaps[0].trailing], [NOW - 195 * MIN, NOW - 60 * MIN, false]);
    assert.equal(findGaps(regular(20), NOW).length, 0);
  });

  test('aucun jugement sur moins de trois mesures sans intervalle connu', () => {
    assert.equal(gapThreshold([pt(500, 1), pt(0, 2)]), null);
    assert.deepEqual(findGaps([pt(500, 1), pt(0, 2)], NOW), []);
    assert.deepEqual(findGaps([pt(500, 1), pt(0, 2)], NOW, 15 * MIN).map((g) => g.trailing), [false]);
    assert.deepEqual(findGaps([], NOW), []);
  });

  test('l’absence de mesure récente est un trou final, signe de données anciennes', () => {
    const old = regular(10, 240).slice(0, 10);
    const gaps = findGaps(old, NOW);
    assert.equal(gaps.length, 1);
    assert.ok(gaps[0].trailing);
    assert.equal(gaps[0].to, NOW);
    assert.equal(findGaps(regular(10), NOW).filter((g) => g.trailing).length, 0);
  });

  test('le seuil suit le rythme réel et l’intervalle des réglages Desktop', () => {
    assert.equal(gapThreshold(regular(10)), 37.5 * MIN);
    assert.equal(gapThreshold(regular(10), 60 * MIN), 120 * MIN);
    assert.equal(gapThreshold([pt(3, 1), pt(2, 1), pt(1, 1), pt(0, 1)]), 5 * MIN);
  });
});

describe('réinitialisations', () => {
  test('échéance annoncée puis atteinte, confirmée seulement si la consommation baisse', () => {
    const confirmed = findResets([pt(60, 90, 30), pt(20, 5)]);
    assert.deepEqual(confirmed, [{ at: NOW - 30 * MIN, kind: 'scheduled', confirmed: true }]);
    const unconfirmed = findResets([pt(60, 90, 30), pt(20, 91)]);
    assert.deepEqual(unconfirmed, [{ at: NOW - 30 * MIN, kind: 'scheduled', confirmed: false }]);
  });

  test('pas de réinitialisation tant que l’échéance n’est pas atteinte', () => {
    assert.deepEqual(findResets([pt(60, 40, 120), pt(30, 45)]), []);
    assert.deepEqual(findResets([pt(60, 40), pt(30, 45)]), []);
  });

  test('une baisse nette sans échéance annoncée est signalée comme telle, le bruit non', () => {
    assert.deepEqual(findResets([pt(60, 80), pt(30, 4)]), [{ at: NOW - 30 * MIN, kind: 'drop', confirmed: true }]);
    assert.deepEqual(findResets([pt(60, 80), pt(30, 78.5)]), []);
  });
});

describe('lecture du graphique', () => {
  test('point le plus proche par recherche dichotomique', () => {
    const points = [pt(60, 1), pt(40, 2), pt(30, 3), pt(0, 4)];
    assert.equal(nearestIndex(points, NOW - 61 * MIN), 0);
    assert.equal(nearestIndex(points, NOW - 36 * MIN), 1);
    assert.equal(nearestIndex(points, NOW - 34 * MIN), 2);
    assert.equal(nearestIndex(points, NOW + HOUR), 3);
    assert.equal(nearestIndex([], NOW), -1);
  });

  test('graduations dans le domaine et en nombre raisonnable', () => {
    for (const span of [3 * HOUR, 6 * HOUR, DAY, 7 * DAY, 30 * DAY]) {
      const ticks = niceTicks(NOW - span, NOW, 6);
      assert.ok(ticks.length >= 2 && ticks.length <= 8, `${span}: ${ticks.length}`);
      assert.ok(ticks.every((t) => t >= NOW - span && t <= NOW));
      assert.ok(ticks.every((t, i) => i === 0 || t > ticks[i - 1]));
    }
    assert.deepEqual(niceTicks(NOW, NOW), []);
  });

  test('les graduations quotidiennes restent à minuit aux deux changements d’heure', () => {
    const previousTimezone = process.env.TZ;
    try {
      process.env.TZ = 'Europe/Paris';
      for (const [month, firstDay] of [[2, 26], [9, 22]]) {
        const expected = Array.from({ length: 5 }, (_, i) => new Date(2026, month, firstDay + i).getTime());
        const start = expected[0];
        const end = new Date(2026, month, firstDay + 4, 12).getTime();
        assert.notEqual(new Date(start).getTimezoneOffset(), new Date(end).getTimezoneOffset());
        assert.deepEqual(niceTicks(start, end), expected);
      }
    } finally {
      if (previousTimezone === undefined) delete process.env.TZ;
      else process.env.TZ = previousTimezone;
    }
  });

  test('résumé : pic sur la plage, prochaine échéance seulement si elle est à venir', () => {
    const all = [pt(300, 20), pt(200, 70), pt(100, 30), pt(0, 40, 90)];
    const stat = summarize(all, all.slice(1), NOW);
    assert.equal(stat.count, 3);
    assert.equal(stat.peakUsed, 70);
    assert.equal(stat.peakAt, NOW - 200 * MIN);
    assert.equal(stat.lastUsed, 40);
    assert.equal(stat.nextReset, NOW + 90 * MIN);
    assert.equal(summarize([pt(0, 40, -5)], [pt(0, 40, -5)], NOW).nextReset, null);
    assert.equal(summarize([], [], NOW).count, 0);
  });
});
