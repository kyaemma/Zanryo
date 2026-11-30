import type { Snapshot } from './backend';
import { collectionIssue } from './diagnostics';
import { ago, windowLength } from './format';
import { describeGauge, type Level } from './gauge';
import { stageOf, type StageKind, type StageTone } from './sourceState';
import { allHidden, withVisibleGauges } from './visibility';
import { hubConfigured, localSources, shownRemote, summaryLine, tally, type Health, type SummaryLine, type Origin, type QuotaSource } from './model';
import { tr } from './i18n.svelte';

/**
 * Vue compacte pour la mini-fenêtre de la zone de notification. Elle lit le même snapshot que
 * l’application (rien n’est recalculé ailleurs) et reprend les mêmes libellés, alias et états.
 */
export interface TrayGauge {
  key: string;
  /** « 5 h », « 7 jours » : la durée vient du backend, jamais supposée. */
  window: string;
  left: number | null;
  level: Level;
  stale: boolean;
  /** Info-bulle : réinitialisation prévue ou « inconnue ». */
  title: string;
  reset: string;
}

export interface TrayRow {
  key: string;
  label: string;
  origin: Origin;
  provider: string;
  health: Health;
  /** « mesure il y a 3 min », ou `null` quand rien n’a encore été mesuré. */
  measured: string | null;
  gauges: TrayGauge[];
  /** Fenêtres non affichées faute de place. */
  more: number;
  error: string | null;
  /** État court et honnête (« CLI introuvable », « Quotas indisponibles »…), le même que dans l’application. */
  stage: { label: string; tone: StageTone; kind: StageKind };
}

export const MAX_TRAY_GAUGES = 3;

export function trayRow(source: QuotaSource, now: number, maxGauges = MAX_TRAY_GAUGES): TrayRow {
  // Fresh critical quotas first. Duration alone never tells which quota is most depleted.
  const sorted = [...source.gauges].sort((a, b) => Number(a.stale) - Number(b.stale) || b.used - a.used || a.minutes - b.minutes);
  const gauges = sorted.slice(0, maxGauges).map((gauge) => {
    const view = describeGauge(gauge, source.health, now);
    const reset = view.reset?.text ?? tr('Réinitialisation inconnue', 'Reset time unknown');
    return {
      key: gauge.key,
      window: windowLength(gauge.minutes),
      left: view.left,
      level: view.level,
      stale: view.stale,
      title: `${view.length} · ${reset}${view.staleNote ? ` · ${view.staleNote}` : ''}`,
      reset,
    };
  });
  return {
    key: source.key,
    label: source.label,
    origin: source.origin,
    provider: source.provider,
    health: source.health,
    measured: source.observedAt ? tr(`mesure ${ago(source.observedAt, now)}`, `measured ${ago(source.observedAt, now)}`) : null,
    gauges,
    more: Math.max(0, sorted.length - gauges.length),
    error: source.error ? collectionIssue(source.error).title : null,
    stage: (({ label, tone, kind }) => ({ label, tone, kind }))(stageOf(source)),
  };
}

export interface TrayView {
  /** Résumé global (rond + phrase courte) ; aucun indicateur n’est répété par source tant que tout est à jour. */
  summary: SummaryLine;
  rows: TrayRow[];
  /** Avertissement de connexion à afficher en tête, jamais un secret. */
  notice: { kind: 'warn' | 'bad'; text: string } | null;
}

/**
 * `hidden` : fenêtres masquées dans l’application. Une source dont toutes les fenêtres mesurées sont
 * masquées n’a plus de ligne ; le résumé, lui, compte toujours toutes les sources.
 */
export function trayView(snapshot: Snapshot, now: number, hidden: ReadonlySet<string> = new Set(), otherDesktops = false): TrayView {
  const local = localSources(snapshot);
  // Sans Hub activé et clé en mémoire, ses sources ne sont pas montrées : même règle que l’aperçu.
  const remote = hubConfigured(snapshot) ? shownRemote(snapshot, otherDesktops) : [];
  const all = [...local, ...remote];
  const line = summaryLine(tally(all), true);
  let notice: TrayView['notice'] = null;
  if (snapshot.storage_error) notice = { kind: 'bad', text: tr('Stockage en erreur : les données existantes sont conservées.', 'Storage error: existing data is kept.') };
  else if (remote.length > 0 && snapshot.remote.error) notice = { kind: 'warn', text: tr('Hub injoignable : dernières valeurs connues.', 'Hub unreachable: last known values shown.') };
  else if (hubConfigured(snapshot) && snapshot.remote.error) notice = { kind: 'warn', text: tr('Hub injoignable.', 'Hub unreachable.') };
  const rows = all.filter((s) => !allHidden(s, hidden)).map((s) => trayRow(withVisibleGauges(s, hidden), now));
  return { summary: line, rows, notice };
}
