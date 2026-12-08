import type { Snapshot } from './backend';
import { collectionIssue } from './diagnostics';
import { tr } from './i18n.svelte';

/**
 * Les cinq états visibles d’une source, qui qualifient la fraîcheur des chiffres et rien d’autre :
 * qu’une collecte soit activée ou qu’un Hub soit connecté ne prouve pas que les mesures sont récentes.
 * Une absence de mesure n’est jamais 0 %.
 */
export type Health = 'fresh' | 'stale' | 'missing' | 'error' | 'disabled';
export type Origin = 'local' | 'hub' | 'client';

export interface QuotaGauge {
  key: string;
  /** Fournisseur de la source : il donne le sens de `bucket` et d’une échéance absente. */
  provider: string;
  minutes: number;
  bucket: string;
  window: string;
  used: number;
  resetsAt: string | null;
  stale: boolean;
  collectedAt: string;
  note: string | null;
}

export interface QuotaSource {
  key: string;
  id: string;
  /** Nom affiché : libellé de la source locale, ou alias local d’une source du Hub s’il existe. */
  label: string;
  /** Libellé d’origine du Hub quand un alias le remplace, sinon `null`. */
  hubLabel: string | null;
  origin: Origin;
  provider: string;
  health: Health;
  observedAt: string | null;
  lastAttempt: string | null;
  error: string | null;
  gauges: QuotaGauge[];
  collecting: boolean;
  provenance?: string;
}

export const healthLabel: Record<Health, string> = {
  get fresh() { return tr('À jour', 'Up to date'); },
  get stale() { return tr('Données anciennes', 'Stale data'); },
  get missing() { return tr('En attente', 'Waiting'); },
  get error() { return tr('Collecte échouée', 'Collection failed'); },
  get disabled() { return tr('Désactivée', 'Disabled'); },
};

/** Phrase complète pour les technologies d’assistance et les info-bulles. */
export const healthHint: Record<Health, string> = {
  get fresh() { return tr('Mesure récente, dans les délais attendus', 'Recent reading, within the expected time'); },
  get stale() { return tr('Dernière mesure ancienne ou non confirmée : les chiffres peuvent avoir changé', 'Last reading is old or not confirmed: the figures may have changed'); },
  get missing() { return tr('En attente d’une première mesure', 'Waiting for a first reading'); },
  get error() { return tr('La dernière lecture a échoué', 'The last reading failed'); },
  get disabled() { return tr('Collecte désactivée', 'Collection disabled'); },
};

/** Sources locales Desktop : lues telles quelles depuis le snapshot. */
export function localSources(snapshot: Snapshot): QuotaSource[] {
  return snapshot.sources.map((view) => {
    const latest = view.latest;
    const provider = view.source.provider ?? 'codex';
    const gauges: QuotaGauge[] = (latest?.windows ?? []).map((w) => ({
      key: `${w.bucket}/${w.window}`,
      provider,
      minutes: w.window_minutes ?? 0,
      bucket: w.bucket,
      window: w.window,
      used: w.used_percent,
      resetsAt: w.resets_at ?? null,
      stale: view.freshness === 'stale',
      collectedAt: latest!.observed_at,
      note: null,
    }));
    let health: Health;
    if (!view.source.enabled) health = 'disabled';
    else if (view.error) health = 'error';
    else if (view.freshness === 'missing') health = 'missing';
    else health = view.freshness;
    return {
      key: `local:${view.source.id}`,
      id: view.source.id,
      label: view.source.label,
      hubLabel: null,
      origin: 'local',
      provider,
      health,
      observedAt: latest?.observed_at ?? null,
      lastAttempt: view.last_attempt,
      error: view.error,
      gauges,
      collecting: view.collecting,
      provenance: latest?.provenance,
    };
  });
}

/** Sources vues par le Hub. `origin: hub` = collecte autonome ; `client` = relevé poussé par un Desktop. */
export function remoteSources(snapshot: Snapshot): QuotaSource[] {
  const { remote } = snapshot;
  // Les alias sont rattachés à l’identifiant de la source du Hub, jamais à son libellé ni à un fournisseur.
  const aliases = new Map((snapshot.hub_aliases ?? []).map((a) => [a.source_id, a.label]));
  return remote.sources.map((source) => {
    const alias = aliases.get(source.id);
    const windows = remote.latest.filter((w) => w.source === source.id);
    const notes = new Set(source.error ? [source.error] : []);
    const gauges: QuotaGauge[] = windows.map((w) => ({
      key: JSON.stringify([w.source, w.account ?? '', w.kind, w.bucket, w.window]),
      provider: source.provider,
      minutes: w.window_minutes ?? 0,
      bucket: w.bucket,
      window: w.window,
      used: w.used,
      resetsAt: w.resets_at ?? null,
      stale: w.status === 'stale' || !!source.error || !!remote.error,
      collectedAt: w.collected_at,
      note: !w.error || notes.has(w.error) ? null : (notes.add(w.error), collectionIssue(w.error).title),
    }));
    const observedAt = gauges.reduce<string | null>((max, g) => (max && Date.parse(max) >= Date.parse(g.collectedAt) ? max : g.collectedAt), source.last_observed);
    let health: Health;
    if (source.enabled === false) health = 'disabled';
    else if (source.error) health = 'error';
    else if (gauges.length === 0) health = 'missing';
    else if (gauges.some((g) => g.stale)) health = 'stale';
    else health = 'fresh';
    return {
      key: `${source.origin}:${source.id}`,
      id: source.id,
      label: alias ?? source.label,
      hubLabel: alias !== undefined && alias !== source.label ? source.label : null,
      origin: source.origin === 'hub' ? 'hub' : 'client',
      provider: source.provider,
      health,
      observedAt,
      lastAttempt: source.last_attempt,
      error: source.error,
      gauges,
      collecting: false,
    };
  });
}

/**
 * Sources du Hub montrées dans Zanryo. Les relevés que ce Desktop envoie au Hub (même identité qu’une
 * source locale) doublent ses cartes locales : jamais montrés. Ceux d’autres ordinateurs ne le sont
 * que si l’utilisatrice l’a demandé.
 */
export function shownRemote(snapshot: Snapshot, otherDesktops: boolean): QuotaSource[] {
  const own = new Set(snapshot.sources.map((view) => view.identity).filter((id): id is string => !!id));
  return remoteSources(snapshot).filter((s) => s.origin === 'hub' || (otherDesktops && !own.has(s.id)));
}

export function hubConfigured(snapshot: Snapshot): boolean {
  return snapshot.config.hub.enabled && snapshot.config.hub.url !== '' && snapshot.has_hub_key;
}

/** Résumé de l’aperçu : nombre réel de sources, jamais de fenêtres de quota. */
export interface Tally {
  /** Sources dont la collecte ou la lecture est active (toutes sauf les désactivées). */
  tracked: number;
  fresh: number;
  stale: number;
  missing: number;
  error: number;
  disabled: number;
}

export function tally(sources: QuotaSource[]): Tally {
  const t: Tally = { tracked: 0, fresh: 0, stale: 0, missing: 0, error: 0, disabled: 0 };
  for (const s of sources) {
    t[s.health]++;
    if (s.health !== 'disabled') t.tracked++;
  }
  return t;
}

/** `one` et `many` sont déjà traduits par l’appelant : tr('…', '…') pour chaque forme. */
const count = (n: number, one: string, many: string) => `${n} ${n > 1 ? many : one}`;

export interface SummaryLine {
  /** « Toutes les sources sont à jour », ou « 2 sources à vérifier » dès qu’une source n’est pas fraîche. */
  headline: string;
  /** Couleur du rond global : vert tout frais, rouge au moins une anomalie, aucun s’il n’y a rien à suivre. */
  tone: 'ok' | 'bad' | 'none';
  /** Toutes les sources suivies sont à jour : aucune anomalie à détailler. */
  allFresh: boolean;
  /** Détail des états non nominaux (jamais « à jour ») ; les sources désactivées y figurent à part. */
  parts: { health: Health; text: string }[];
}

/**
 * Résumé global de fraîcheur. `short` : version brève pour le tray. Une source ancienne, en attente ou
 * en erreur compte toujours comme « à vérifier » ; une source désactivée n’est pas suivie, elle est
 * seulement mentionnée.
 */
export function summaryLine(t: Tally, short = false): SummaryLine {
  const allFresh = t.tracked > 0 && t.fresh === t.tracked;
  const toCheck = t.stale + t.missing + t.error;
  const headline = allFresh
    ? short
      ? tr('Tout est à jour', 'All up to date')
      : tr('Toutes les sources sont à jour', 'All sources are up to date')
    : toCheck > 0
      ? count(toCheck, tr('source à vérifier', 'source to check'), tr('sources à vérifier', 'sources to check'))
      : t.disabled > 0
        ? tr('Aucune source suivie', 'No source tracked')
        : tr('Rien à suivre pour l’instant', 'Nothing to track for now');
  const parts: SummaryLine['parts'] = [];
  if (t.stale) parts.push({ health: 'stale', text: tr(`${t.stale} avec données anciennes`, `${t.stale} with stale data`) });
  if (t.missing) parts.push({ health: 'missing', text: tr(`${t.missing} en attente`, `${t.missing} waiting`) });
  if (t.error) parts.push({ health: 'error', text: tr(`${t.error} en erreur`, `${t.error} in error`) });
  if (t.disabled) parts.push({ health: 'disabled', text: count(t.disabled, tr('désactivée', 'disabled'), tr('désactivées', 'disabled')) });
  return { headline, tone: allFresh ? 'ok' : toCheck > 0 ? 'bad' : 'none', allFresh, parts };
}

export type HubState = 'connected' | 'down' | 'off';

export function hubState(snapshot: Snapshot): HubState {
  if (!hubConfigured(snapshot)) return 'off';
  return snapshot.remote.error ? 'down' : 'connected';
}

/** Pied de navigation : ce qui est activé, sans suggérer que les chiffres sont récents. */
export function railStatus(snapshot: Snapshot): { local: string; hub: string; hubState: HubState } {
  const enabled = snapshot.sources.filter((s) => s.source.enabled).length;
  const paused = snapshot.sources.length - enabled;
  const local =
    enabled === 0
      ? snapshot.sources.length === 0
        ? '' // Rien à dire : la ligne disparaît du pied de navigation.
        : count(paused, tr('source locale en pause', 'local source paused'), tr('sources locales en pause', 'local sources paused'))
      : count(enabled, tr('source locale', 'local source'), tr('sources locales', 'local sources')) + (paused ? tr(` · ${paused} en pause`, ` · ${paused} paused`) : '');
  const state = hubState(snapshot);
  return {
    local,
    hub: state === 'down' ? tr('Hub injoignable', 'Hub unreachable') : state === 'connected' ? tr('Hub connecté', 'Hub connected') : tr('Hub non connecté', 'Hub not connected'),
    hubState: state,
  };
}
