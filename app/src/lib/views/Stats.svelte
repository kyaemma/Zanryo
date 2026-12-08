<script lang="ts">
  import { untrack } from 'svelte';
  import { app } from '$lib/store.svelte';
  import { tr } from '$lib/i18n.svelte';
  import { clock, percent, plural, span, windowLength, ago } from '$lib/format';
  import { bucketName, remaining } from '$lib/gauge';
  import { hubConfigured, localSources, shownRemote, type QuotaSource } from '$lib/model';
  import { prefs } from '$lib/prefs.svelte';
  import { providerOf } from '$lib/providers';
  import { stats } from '$lib/stats.svelte';
  import {
    RANGES,
    availableRanges,
    buildSeries,
    defaultRange,
    domainFor,
    findGaps,
    findResets,
    inDomain,
    summarize,
    valueOf,
    compareReadings,
    type RangeId,
  } from '$lib/stats';
  import type { View } from '$lib/nav';
  import Icon from '$lib/ui/Icon.svelte';
  import ProviderMark from '$lib/ui/ProviderMark.svelte';
  import RefreshButton from '$lib/ui/RefreshButton.svelte';
  import StatusChip from '$lib/ui/StatusChip.svelte';
  import TrendChart from '$lib/ui/TrendChart.svelte';

  let { go }: { go: (view: View) => void } = $props();

  const snapshot = $derived(app.snapshot!);
  const hubReady = $derived(hubConfigured(snapshot));
  const sources = $derived<QuotaSource[]>([...localSources(snapshot), ...(hubReady ? shownRemote(snapshot, prefs.otherDesktops) : [])]);
  const selected = $derived(sources.find((s) => s.key === stats.sourceKey) ?? sources[0] ?? null);
  const selectedKey = $derived(selected?.key ?? null);
  // Une nouvelle mesure de la source déclenche une relecture ; le simple passage du temps, non.
  const stamp = $derived(selected?.observedAt ?? null);
  let reference = $state<number | null>(null);
  let revisionSeen = -1;

  $effect(() => {
    const key = selectedKey;
    void stamp;
    const revision = snapshot.hub_revision;
    if (!key) return;
    untrack(() => {
      if (revisionSeen !== revision) { stats.invalidate(); revisionSeen = revision; }
      const source = sources.find((s) => s.key === key);
      if (source) void stats.load(source);
    });
  });

  const ready = $derived(selected !== null && stats.loadedKey === selected.key && stats.history !== null);
  const history = $derived(ready ? stats.history : null);
  const series = $derived(history ? buildSeries(history.points) : []);
  const active = $derived(series.find((s) => s.key === stats.seriesKey) ?? series[0] ?? null);

  const available = $derived(active ? availableRanges(active.points, app.now) : []);
  const range = $derived<RangeId>(stats.range && available.includes(stats.range) ? stats.range : defaultRange(available));
  const domain = $derived<[number, number]>(active ? domainFor(range, active.points, app.now) : [app.now - 3_600_000, app.now]);
  const shown = $derived(active ? inDomain(active.points, domain) : []);
  const intervalMs = $derived(selected?.origin === 'local' ? snapshot.config.interval_minutes * 60_000 : undefined);
  const gaps = $derived(active ? findGaps(active.points, app.now, intervalMs) : []);
  const resets = $derived(active ? findResets(active.points) : []);
  const summary = $derived(active ? summarize(active.points, shown, app.now) : null);
  const comparison = $derived(compareReadings(shown, reference, gaps, resets));
  $effect(() => { void active?.key; void range; reference = null; });
  const tone = $derived(providerOf(selected?.provider ?? '').tone);
  const trailing = $derived(gaps.find((g) => g.trailing) ?? null);

  const origin = (s: QuotaSource) => (s.origin === 'local' ? tr('Cet ordinateur', 'This computer') : s.origin === 'hub' ? 'Hub' : tr('Via un Desktop', 'Via a Desktop'));
  // Le Hub étiquette chaque mesure d’un alias de compte, même avec un seul compte : il n’est utile à
  // lire que lorsqu’une source en a eu plusieurs, pour distinguer des séries qu’on ne doit pas mêler.
  const multiAccount = $derived(new Set(series.map((s) => s.account)).size > 1);
  const accountOf = (s: { account: string }) => (multiAccount ? (s.account ? s.account.slice(0, 6) : tr('sans alias', 'no alias')) : '');
  const pool = (s: { bucket: string }) => bucketName(selected?.provider ?? '', s.bucket);
  const seriesName = (s: { minutes: number; bucket: string; window: string; account: string }) =>
    tr(
      `Fenêtre de ${windowLength(s.minutes)}${accountOf(s) ? `, compte ${accountOf(s)}` : ''} (${pool(s)} · ${s.window})`,
      `Window of ${windowLength(s.minutes)}${accountOf(s) ? `, account ${accountOf(s)}` : ''} (${pool(s)} · ${s.window})`,
    );
  const rangeLabel = (id: RangeId) => RANGES.find((r) => r.id === id)?.label ?? tr('Tout', 'All');
  const sameProvider = $derived(!!selected && sources.some((s) => s.key !== selected.key && s.provider === selected.provider));
  const iso = (t: number) => new Date(t).toISOString();

  /** Navigation aux flèches dans un groupe d’options (une seule est dans l’ordre de tabulation). */
  function arrows(event: KeyboardEvent, count: number, current: number, pick: (index: number) => void) {
    const next = event.key === 'ArrowRight' || event.key === 'ArrowDown' ? current + 1 : event.key === 'ArrowLeft' || event.key === 'ArrowUp' ? current - 1 : null;
    if (next === null || count < 2) return;
    event.preventDefault();
    const index = (next + count) % count;
    const group = (event.currentTarget as HTMLElement).parentElement;
    pick(index);
    queueMicrotask(() => group?.querySelectorAll<HTMLElement>('[role=radio]')[index]?.focus());
  }

  const reload = () => (selected ? stats.load(selected) : Promise.resolve());
  const rows = $derived(shown.slice(-100).reverse());
</script>

<div class="stack page">
  <header class="stack tight">
    <span class="eyebrow">{tr('Statistiques', 'Statistics')}</span>
    <h1>{tr('L’historique de vos quotas', 'Your quota history')}</h1>
    <p class="muted lede">
      {tr('Uniquement des mesures réellement relevées : un trou de collecte reste un trou, et les comptes ne sont jamais additionnés.', 'Only readings actually taken: a collection gap stays a gap, and accounts are never added together.')}
    </p>
  </header>

  {#if sources.length === 0}
    <section class="panel flat empty">
      <h2>{tr('Rien à analyser pour l’instant', 'Nothing to analyse yet')}</h2>
      <p class="muted small">{tr('Les statistiques se construisent à partir des mesures d’une source locale ou d’un Hub connecté.', 'Statistics are built from the readings of a local source or a connected Hub.')}</p>
      <div class="row wrap">
        <button class="btn primary" type="button" onclick={() => go('sources')}><Icon name="plus" size={15} />{tr('Ajouter une source locale', 'Add a local source')}</button>
        <button class="btn quiet" type="button" onclick={() => go('hub')}>{tr('Connecter un Hub', 'Connect a Hub')}</button>
      </div>
    </section>
  {:else}
    <section class="filters" aria-label={tr('Filtres', 'Filters')}>
      <div class="group">
        <span class="label" id="lbl-source">{tr('Source', 'Source')}</span>
        <div class="choices" role="radiogroup" aria-labelledby="lbl-source">
          {#each sources as s, i (s.key)}
            {@const on = selected?.key === s.key}
            <button
              class="choice"
              class:on
              type="button"
              role="radio"
              aria-checked={on}
              tabindex={on ? 0 : -1}
              onclick={() => stats.select(s.key)}
              onkeydown={(e) => arrows(e, sources.length, i, (n) => stats.select(sources[n].key))}
            >
              <ProviderMark provider={s.provider} size={22} />
              <span class="stack-t">
                <span class="name">{s.label}</span>
                <span class="tag">{origin(s)}</span>
              </span>
            </button>
          {/each}
        </div>
      </div>

      {#if series.length > 0}
        <div class="group">
          <span class="label" id="lbl-window">{tr('Fenêtre de quota', 'Quota window')}</span>
          <div class="choices" role="radiogroup" aria-labelledby="lbl-window">
            {#each series as s, i (s.key)}
              {@const on = active?.key === s.key}
              {@const last = s.points[s.points.length - 1]}
              <button
                class="choice window"
                class:on
                type="button"
                role="radio"
                aria-checked={on}
                aria-label={`${seriesName(s)}`}
                tabindex={on ? 0 : -1}
                onclick={() => (stats.seriesKey = s.key)}
                onkeydown={(e) => arrows(e, series.length, i, (n) => (stats.seriesKey = series[n].key))}
              >
                <span class="stack-t">
                  <span class="name">{windowLength(s.minutes)}{#if accountOf(s)}<span class="acct">{tr(' · compte ', ' · account ')}{accountOf(s)}</span>{/if}</span>
                  <span class="tag mono">{pool(s)} · {s.window}</span>
                </span>
                {#if last}<span class="val">{percent(remaining(last.used) ?? 0)}<small>%</small></span>{/if}
              </button>
            {/each}
          </div>
        </div>
      {/if}
    </section>

    {#if sameProvider}
      <p class="faint small note">
        <Icon name="info" size={14} />
        {tr('Plusieurs sources du même fournisseur peuvent suivre le même abonnement : Zanryo ne les additionne ni ne les compare entre elles.', 'Several sources from the same provider may track the same subscription: Zanryo neither adds them up nor compares them.')}
      </p>
    {/if}
    {#if multiAccount}
      <p class="faint small note">
        <Icon name="info" size={14} />
        {tr('Plusieurs comptes ont été mesurés sur cette source : chaque compte a sa propre série, sans cumul.', 'Several accounts were measured on this source: each account has its own series, never added together.')}
      </p>
    {/if}

    {#if stats.phase === 'loading' || (!ready && stats.phase === 'idle')}
      <section class="panel state" aria-busy="true">
        <p class="muted"><Icon name="refresh" size={15} />{tr(' Lecture de l’historique…', ' Reading history…')}</p>
      </section>
    {:else if stats.phase === 'error'}
      <section class="panel stack state">
        <p class="callout bad selectable" role="alert"><Icon name="warn" size={16} /><span>{stats.error}</span></p>
        <div class="row">
          <button class="btn" type="button" onclick={reload}><Icon name="refresh" size={15} />{tr('Réessayer', 'Retry')}</button>
          {#if selected && selected.origin !== 'local'}<span class="faint small">{tr('Le Hub doit être joignable pour lire son historique.', 'The Hub must be reachable to read its history.')}</span>{/if}
        </div>
      </section>
    {:else if !active || !history}
      <section class="panel flat empty">
        <h2>{tr('Aucune mesure enregistrée pour cette source', 'No reading recorded for this source')}</h2>
        <p class="muted small">
          {#if selected?.origin === 'local'}
            {tr('L’historique se crée à chaque collecte réussie. Il restera vide tant que la source n’a pas produit de mesure vérifiée.', 'History is created on each successful collection. It stays empty until the source has produced a verified reading.')}
          {:else}
            {tr('Le Hub n’a renvoyé aucune mesure pour cette source. Une source tout juste créée ou pas encore autorisée n’en a pas.', 'The Hub returned no reading for this source. A source just created, or not yet authorised, has none.')}
          {/if}
        </p>
      </section>
    {:else}
      <section class="panel stack main" aria-labelledby="chart-title">
        <div class="head">
          <div class="stack tight">
            <h2 id="chart-title">{selected?.label} · {windowLength(active.minutes)}</h2>
            <p class="faint small">
              {origin(selected!)} · {providerOf(selected!.provider).name} · {active.kind === 'subscription' ? tr('Abonnement', 'Subscription') : active.kind === 'api' ? 'API' : tr(`Type : ${active.kind}`, `Type: ${active.kind}`)}
              {#if accountOf(active)}· {tr('compte', 'account')} {accountOf(active)}{/if}
            </p>
          </div>
          <div class="controls">
            {#if selected}<StatusChip health={trailing && selected.health === 'fresh' ? 'stale' : selected.health} />{/if}
            <div class="seg" role="radiogroup" aria-label={tr('Plage de temps', 'Time range')}>
              {#each available as id, i (id)}
                <button
                  type="button"
                  role="radio"
                  aria-checked={range === id}
                  class:on={range === id}
                  tabindex={range === id ? 0 : -1}
                  title={id === 'all' && shown.length ? tr(`Tout l’historique disponible (${span(app.now - active.points[0].t)})`, `All available history (${span(app.now - active.points[0].t)})`) : undefined}
                  onclick={() => (stats.range = id)}
                  onkeydown={(e) => arrows(e, available.length, i, (n) => (stats.range = available[n]))}>{id === 'all' ? tr('Tout', 'All') : rangeLabel(id)}</button
                >
              {/each}
            </div>
            <div class="seg" role="radiogroup" aria-label={tr('Valeur affichée', 'Displayed value')}>
              {#each [['remaining', tr('Restant', 'Remaining')], ['used', tr('Utilisé', 'Used')]] as const as [id, text], i (id)}
                <button
                  type="button"
                  role="radio"
                  aria-checked={stats.metric === id}
                  class:on={stats.metric === id}
                  tabindex={stats.metric === id ? 0 : -1}
                  onclick={() => (stats.metric = id)}
                  onkeydown={(e) => arrows(e, 2, i, (n) => (stats.metric = n === 0 ? 'remaining' : 'used'))}>{text}</button
                >
              {/each}
            </div>
            <RefreshButton
              quiet
              small
              label={selected?.origin === 'local' ? tr('Relire', 'Reload') : tr('Relire le Hub', 'Reload Hub')}
              busyLabel={tr('Lecture…', 'Reading…')}
              busy={stats.loading}
              hint={selected?.origin === 'local' ? tr('Relit l’historique conservé sur cet ordinateur.', 'Reloads the history kept on this computer.') : tr('Relit l’historique du Hub (au plus 500 fenêtres) ; ne déclenche aucune collecte.', 'Reloads the Hub history (500 windows at most); does not trigger any collection.')}
              onclick={reload}
            />
          </div>
        </div>

        {#if stats.error}
          <p class="callout warn selectable" role="alert"><Icon name="warn" size={16} /><span>{stats.error}{tr(' Les dernières mesures lues restent affichées.', ' The last readings stay shown.')}</span></p>
        {/if}

        <TrendChart
          onpick={(point) => reference = point.t}
          pinned={reference}
          points={shown}
          {domain}
          metric={stats.metric}
          {gaps}
          {resets}
          {tone}
          now={app.now}
          label={tr(
            `${selected?.label}, fenêtre de ${windowLength(active.minutes)} : ${stats.metric === 'used' ? 'quota utilisé' : 'quota restant'} en pourcentage`,
            `${selected?.label}, ${windowLength(active.minutes)} window: ${stats.metric === 'used' ? 'quota used' : 'quota remaining'} in percent`,
          )}
        />

        <div class="comparison">
          <div><span class="eyebrow">{tr('D’un relevé à l’autre', 'From one reading to the next')}</span>
            {#if comparison}
              <p class="difference">{comparison.delta > 0 ? '+' : ''}{percent(comparison.delta)} <small>{tr('points de quota utilisé', 'points of quota used')}</small></p>
              <p class="faint small">{percent(comparison.first.used)} % {tr('le', 'on')} {clock(iso(comparison.first.t))} → {percent(comparison.last.used)} % {tr('le', 'on')} {clock(iso(comparison.last.t))}</p>
              <p class="faint small">{comparison.reset ? tr('Une baisse ou une échéance sépare ces relevés. ', 'A drop or a reset falls between these readings. ') : ''}{comparison.gap ? tr('Des mesures manquent entre ces relevés. ', 'Some readings are missing between these readings. ') : ''}{tr('Écart observé, pas une consommation cumulée.', 'Observed difference, not a cumulative consumption.')}</p>
            {:else}<p class="muted small">{tr('Choisissez un relevé antérieur au dernier pour les comparer.', 'Choose a reading earlier than the last one to compare them.')}</p>{/if}
          </div>
          {#if reference !== null}<button class="btn quiet small" type="button" onclick={() => reference = null}>{tr('Deux derniers relevés', 'Last two readings')}</button>{/if}
        </div>
        <p class="faint small">{tr('Clic ou Entrée sur le graphique : choisir le relevé de départ. Les flèches parcourent les mesures, Début et Fin vont aux extrémités.', 'Click or Enter on the chart: choose the starting reading. Arrow keys move through readings, Home and End go to the ends.')}</p>

        {#if summary}
          <dl class="tiles">
            <div>
              <dt>{stats.metric === 'used' ? tr('Utilisé', 'Used') : tr('Restant', 'Remaining')}{tr(' à la dernière mesure', ' at the last reading')}</dt>
              <dd>
                {percent(valueOf(summary.lastUsed ?? 0, stats.metric))}<small>%</small>
              </dd>
              <dd class="sub">
                {tr('mesuré', 'measured')} {ago(iso(active.points[active.points.length - 1].t), app.now)}
                {#if trailing}<span class="warn">{tr(' · données anciennes', ' · Stale data')}</span>{/if}
              </dd>
            </div>
            <div>
              <dt>{tr('Consommation maximale', 'Peak usage')}</dt>
              <dd>
                {#if summary.peakUsed !== null}{percent(summary.peakUsed)}<small>{tr('% utilisé', '% used')}</small>{:else}—{/if}
              </dd>
              <dd class="sub">{summary.peakAt ? tr(`le ${clock(iso(summary.peakAt))}`, `on ${clock(iso(summary.peakAt))}`) : tr('aucune mesure sur la période', 'no reading in this period')}</dd>
            </div>
            <div>
              <dt>{tr('Mesures sur la période', 'Readings in this period')}</dt>
              <dd>{summary.count}</dd>
              <dd class="sub">{tr('sur ', 'of ')}{plural(active.points.length, tr('mesure disponible', 'reading available'), tr('mesures disponibles', 'readings available'))}</dd>
            </div>
            <div>
              <dt>{tr('Réinitialisation', 'Reset')}</dt>
              {#if summary.nextReset}
                <dd class="when">{clock(iso(summary.nextReset))}</dd>
                <dd class="sub">{tr('prévue d’après la dernière mesure', 'expected from the last reading')}</dd>
              {:else if summary.lastReset}
                <dd class="when">{clock(iso(summary.lastReset.at))}</dd>
                <dd class="sub">
                  {summary.lastReset.kind === 'scheduled' ? tr('prévue', 'scheduled') : tr('baisse constatée', 'drop observed')}{summary.lastReset.confirmed ? tr(', confirmée par une mesure', ', confirmed by a reading') : tr(', non confirmée', ', not confirmed')}
                </dd>
              {:else}
                <dd class="when">{tr('inconnue', 'unknown')}</dd>
                <dd class="sub">{tr('aucune échéance annoncée', 'no reset announced')}</dd>
              {/if}
            </div>
          </dl>
        {/if}

        <p class="faint small coverage">
          {#if selected?.origin === 'local'}
            {tr('Historique local : ', 'Local history: ')}{plural(active.points.length, tr('mesure', 'reading'), tr('mesures', 'readings'))}{tr(' pour cette fenêtre, du ', ' for this window, from ')}{clock(iso(active.points[0].t))}{tr(' au', ' to')}
            {clock(iso(active.points[active.points.length - 1].t))}{tr('. L’App conserve 30 jours et 1 000 mesures au plus.', '. The app keeps 30 days and at most 1,000 readings.')}
            {#if history.truncated}{tr('Cette limite est atteinte : les mesures les plus anciennes ont été retirées.', 'This limit is reached: the oldest readings have been removed.')}{/if}
          {:else}
            {tr('Historique du Hub : ', 'Hub history: ')}{plural(history.points.length, tr('fenêtre renvoyée', 'window returned'), tr('fenêtres renvoyées', 'windows returned'))}{tr(', du ', ', from ')}{clock(history.points[0].collected_at)}
            {tr('au ', 'to ')}{clock(history.points[history.points.length - 1].collected_at)}.
            {#if history.truncated}
              {tr('Le Hub limite chaque lecture à ', 'The Hub limits each read to ')}{history.limit}{tr(' fenêtres, sans pagination : les mesures plus anciennes existent peut-être, mais ne sont pas', ' windows, with no pagination: older readings may exist but are not')}
              {tr('disponibles ici. Cet historique ne représente donc pas une période complète.', 'available here. This history therefore does not cover a full period.')}
            {/if}
          {/if}
        </p>

        <details class="table">
          <summary>{tr('Voir les mesures', 'Show readings')} ({rows.length}{shown.length > rows.length ? tr(` dernières sur ${shown.length}`, ` latest of ${shown.length}`) : ''})</summary>
          <div class="scroll">
            <table>
              <caption class="sr">{tr(`Mesures de la fenêtre de ${windowLength(active.minutes)}, de la plus récente à la plus ancienne`, `Readings for the ${windowLength(active.minutes)} window, newest first`)}</caption>
              <thead><tr><th scope="col">{tr('Date', 'Date')}</th><th scope="col">{tr('Restant', 'Remaining')}</th><th scope="col">{tr('Utilisé', 'Used')}</th><th scope="col">{tr('Réinitialisation prévue', 'Expected reset')}</th></tr></thead>
              <tbody>
                {#each rows as p (p.t)}
                  <tr>
                    <th scope="row">{clock(iso(p.t))}</th>
                    <td>{percent(remaining(p.used) ?? 0)} %</td>
                    <td>{percent(p.used)} %</td>
                    <td>{p.resetsAt ? clock(iso(p.resetsAt)) : tr('inconnue', 'unknown')}</td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        </details>
      </section>
    {/if}
  {/if}
</div>

<style>
  .comparison { display: flex; justify-content: space-between; gap: 18px; align-items: center; padding: 16px 18px; border: 1px solid var(--line); border-radius: var(--radius-sm); background: var(--field); }
  .difference { font: 600 24px var(--font-display); margin: 6px 0; }
  .difference small { font: 400 12px var(--font-ui); color: var(--text-2); }
  .page {
    gap: 20px;
  }
  .tight {
    gap: 4px;
  }
  .lede {
    max-width: 66ch;
  }
  .empty {
    display: flex;
    flex-direction: column;
    gap: 10px;
    max-width: 640px;
  }
  .state {
    min-height: 120px;
    justify-content: center;
  }
  .state p {
    display: flex;
    align-items: center;
    gap: 9px;
  }
  .filters {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .group {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .label {
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.12em;
    text-transform: uppercase;
    color: var(--text-3);
  }
  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .choice {
    appearance: none;
    display: inline-flex;
    align-items: center;
    gap: 10px;
    padding: 8px 14px 8px 10px;
    min-width: 0;
    max-width: 100%;
    border-radius: var(--radius-sm);
    border: 1px solid var(--line);
    background: var(--surface);
    color: var(--text-2);
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition:
      border-color 0.14s,
      background 0.14s,
      color 0.14s;
  }
  .choice.window {
    padding-left: 14px;
  }
  .choice:hover {
    border-color: var(--line-2);
    color: var(--text);
  }
  /* Choix actif : surface relevée et filet d'accent, comme la navigation — jamais un remplissage rose. */
  .choice.on {
    color: var(--text);
    background: var(--surface-2);
    border-color: var(--line-2);
    box-shadow: inset 0 -2px 0 var(--accent);
  }
  .stack-t {
    display: flex;
    flex-direction: column;
    min-width: 0;
    line-height: 1.25;
  }
  .name {
    font-weight: 600;
    font-size: 13.5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .acct {
    font-weight: 400;
    color: var(--text-3);
  }
  .tag {
    font-size: 11.5px;
    color: var(--text-3);
  }
  .tag.mono {
    font-size: 11px;
  }
  .val {
    font: 600 16px/1 var(--font-display);
    font-variant-numeric: tabular-nums;
    color: var(--text);
    margin-left: 6px;
  }
  .val small {
    font-size: 11px;
    font-weight: 500;
    color: var(--text-2);
  }
  .note {
    display: flex;
    gap: 8px;
    align-items: flex-start;
    max-width: 78ch;
  }
  .note :global(svg) {
    flex: none;
    margin-top: 2px;
  }
  .main {
    gap: 18px;
    padding-bottom: 18px;
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: flex-start;
    gap: 12px 20px;
  }
  .controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
  }
  .seg {
    display: inline-flex;
    padding: 2px;
    gap: 2px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--line);
    background: var(--field);
  }
  .seg button {
    appearance: none;
    border: 0;
    background: none;
    cursor: pointer;
    font: 600 12.5px/1 var(--font-ui);
    color: var(--text-2);
    padding: 7px 11px;
    border-radius: 4px;
    transition:
      color 0.14s,
      background 0.14s;
  }
  .seg button:hover {
    color: var(--text);
  }
  .seg button.on {
    color: var(--text);
    background: var(--surface-2);
    box-shadow: inset 0 -2px 0 var(--accent);
  }
  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(170px, 1fr));
    gap: 10px;
    margin: 0;
  }
  .tiles > div {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding: 12px 14px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--line);
    background: var(--field);
    min-width: 0;
  }
  dt {
    font-size: 11.5px;
    color: var(--text-3);
  }
  dd {
    margin: 0;
    font: 600 22px/1.15 var(--font-display);
    font-variant-numeric: tabular-nums;
    letter-spacing: -0.02em;
  }
  dd small {
    font-size: 12px;
    font-weight: 500;
    color: var(--text-2);
    margin-left: 2px;
  }
  dd.when {
    font-size: 15px;
    letter-spacing: 0;
  }
  dd.sub {
    font: 400 12px/1.35 var(--font-ui);
    letter-spacing: 0;
    color: var(--text-3);
  }
  .warn {
    color: var(--warn);
  }
  .coverage {
    max-width: 86ch;
  }
  .table summary {
    cursor: pointer;
    font-size: 12.5px;
    color: var(--text-2);
    padding: 4px 0;
  }
  .table summary:hover {
    color: var(--text);
  }
  .scroll {
    max-height: 300px;
    overflow: auto;
    margin-top: 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 12.5px;
    font-variant-numeric: tabular-nums;
  }
  th,
  td {
    text-align: left;
    padding: 7px 12px;
    border-bottom: 1px solid var(--line);
    font-weight: 400;
    color: var(--text-2);
  }
  thead th {
    position: sticky;
    top: 0;
    background: var(--surface);
    color: var(--text-3);
    font-weight: 600;
  }
  tbody th {
    color: var(--text);
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
  @media (max-width: 760px) {
    .head {
      flex-direction: column;
    }
  }
</style>
