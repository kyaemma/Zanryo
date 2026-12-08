import { windowLength } from './format';
import { bucketName } from './gauge';
import type { QuotaGauge, QuotaSource } from './model';

/**
 * Fenêtres de quota masquées à l’affichage. Un choix purement visuel, propre à cet ordinateur :
 * la collecte, l’historique et les alertes ne changent pas. Une fenêtre est désignée par la source
 * et sa propre clé, pour qu’un même « 5 h » puisse être gardé sur une source et masqué sur une autre.
 */
export const windowId = (sourceKey: string, gaugeKey: string): string => `${sourceKey}|${gaugeKey}`;

export function visibleGauges(source: QuotaSource, hidden: ReadonlySet<string>): QuotaGauge[] {
  return source.gauges.filter((g) => !hidden.has(windowId(source.key, g.key)));
}

/** Fenêtres de cette source actuellement masquées (une fenêtre disparue ne compte pas). */
export function hiddenCount(source: QuotaSource, hidden: ReadonlySet<string>): number {
  return source.gauges.length - visibleGauges(source, hidden).length;
}

/** La source telle qu’elle s’affiche : seules ses fenêtres visibles restent. */
export function withVisibleGauges(source: QuotaSource, hidden: ReadonlySet<string>): QuotaSource {
  const gauges = visibleGauges(source, hidden);
  return gauges.length === source.gauges.length ? source : { ...source, gauges };
}

/** Toutes les fenêtres mesurées sont masquées : rien de chiffré à montrer pour cette source. */
export function allHidden(source: QuotaSource, hidden: ReadonlySet<string>): boolean {
  return source.gauges.length > 0 && visibleGauges(source, hidden).length === 0;
}

/**
 * Libellé d’une fenêtre dans le choix : sa durée, et son identifiant quand deux fenêtres de la
 * source ont la même durée (« 7 jours · gemini », « 7 jours · 3p »).
 */
export function windowChoices(source: QuotaSource): { id: string; label: string; detail: string | null }[] {
  const same = (g: QuotaGauge) => source.gauges.filter((o) => o.minutes === g.minutes);
  return source.gauges.map((g) => {
    const twins = same(g);
    // Le bucket distingue les fenêtres Antigravity ; chez Claude toutes partagent « claude », le nom de fenêtre tranche.
    const byBucket = twins.filter((o) => o.bucket === g.bucket).length === 1;
    return {
      id: windowId(source.key, g.key),
      label: windowLength(g.minutes),
      detail: twins.length > 1 ? (byBucket ? bucketName(g.provider, g.bucket) : g.window) : null,
    };
  });
}
