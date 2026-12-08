<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { QuotaSource } from '$lib/model';
  import { ago } from '$lib/format';
  import { prefs } from '$lib/prefs.svelte';
  import { renamer } from '$lib/rename.svelte';
  import { providerOf } from '$lib/providers';
  import Gauge from './Gauge.svelte';
  import Icon from './Icon.svelte';
  import ProviderMark from './ProviderMark.svelte';
  import RemoveSource from './RemoveSource.svelte';
  import StageChip from './StageChip.svelte';
  import SourceStatus from './SourceStatus.svelte';
  import { stageOf } from '$lib/sourceState';
  import { visibleGauges } from '$lib/visibility';
  import Dialog from './Dialog.svelte';
  import WindowPicker from './WindowPicker.svelte';
  import { tr } from '$lib/i18n.svelte';

  let {
    source,
    now,
    actions,
    footer,
  }: { source: QuotaSource; now: number; actions?: Snippet; footer?: Snippet } = $props();

  // L’origine se lit sur l’icône posée contre le logo ; le texte reste pour l’infobulle et les lecteurs d’écran.
  const originNote = $derived(
    source.origin === 'local'
      ? tr('Cet ordinateur', 'This computer')
      : source.origin === 'hub'
        ? tr('Collectée par le Hub', 'Collected by the Hub')
        : tr('Autre ordinateur, via le Hub', 'Another computer, via the Hub'),
  );
  const provider = $derived(providerOf(source.provider));
  const stage = $derived(stageOf(source));
  // Fenêtres choisies dans « Fenêtres affichées » : un tri visuel, la collecte et les alertes n’en savent rien.
  const shown = $derived(visibleGauges(source, prefs.hiddenSet));
  const hiddenN = $derived(source.gauges.length - shown.length);
  let picking = $state(false);
  // L’identifiant d’une fenêtre n’est montré que s’il distingue deux fenêtres de même durée.
  const shared = $derived.by(() => {
    const seen = new Map<number, number>();
    for (const g of shown) seen.set(g.minutes, (seen.get(g.minutes) ?? 0) + 1);
    return new Set([...seen].filter(([, n]) => n > 1).map(([m]) => m));
  });
</script>

<section class="panel source" class:dim={source.health === 'disabled'} aria-label={source.label}>
  <header>
    <span class="markwrap" title={originNote}>
      <ProviderMark provider={source.provider} size={34} />
      <span class="origin" class:hub={source.origin !== 'local'} aria-hidden="true">
        <Icon name={source.origin === 'local' ? 'desktop' : 'hub'} size={11} />
      </span>
    </span>
    <div class="grow">
      <h3>
        <span class="selectable">{source.label}</span>
        <button
          class="rename"
          type="button"
          aria-label={tr(`Renommer ${source.label}`, `Rename ${source.label}`)}
          title={source.origin === 'local' ? tr('Renommer la source', 'Rename source') : tr('Nom d’affichage (local à cet ordinateur)', 'Display name (local to this computer)')}
          onclick={() => renamer.start(source)}
        >
          <Icon name="edit" size={13} />
        </button>
      </h3>
      <p class="meta">
        <!-- Un statut n’apparaît que lorsqu’il y a quelque chose à signaler ; l’aperçu résume la fraîcheur globale. -->
        {#if stage.kind !== 'ok'}<StageChip {stage} />{/if}
        {#if source.origin === 'client'}<span>{tr('Autre ordinateur', 'Another computer')}</span><span aria-hidden="true">·</span>{:else}<span class="sr-only">{originNote}</span>{/if}
        {#if source.hubLabel}
          <span title={tr('Libellé d’origine sur le Hub', 'Original label on the Hub')}>{tr(`Hub : « ${source.hubLabel} »`, `Hub: “${source.hubLabel}”`)}</span>
          <span aria-hidden="true">·</span>
        {/if}
        <span>{source.observedAt ? tr(`mesure ${ago(source.observedAt, now)}`, `measured ${ago(source.observedAt, now)}`) : tr('aucune mesure', 'no reading yet')}</span>
        {#if footer}
          <span aria-hidden="true">·</span>
          {@render footer()}
        {/if}
      </p>
    </div>
    <div class="row">
      {#if source.collecting && stage.kind !== 'reading'}<span class="busy"><Icon name="refresh" size={14} />{tr('Collecte…', 'Collecting…')}</span>{/if}
      {#if source.gauges.length > 0}
        <!-- Un filtre actif reste signalé : l’œil coloré ne se cache pas. -->
        <span class="contextual" class:pinned={hiddenN > 0}>
          <button
            class="btn quiet small"
            class:filtered={hiddenN > 0}
            type="button"
            aria-label={tr(`Fenêtres affichées pour ${source.label}`, `Windows shown for ${source.label}`)}
            title={tr('Fenêtres affichées', 'Windows shown')}
            onclick={() => (picking = true)}
          >
            <Icon name="eye" size={15} />
          </button>
        </span>
      {/if}
      {@render actions?.()}
      <span class="contextual"><RemoveSource {source} /></span>
    </div>
  </header>

  <SourceStatus {source} {stage} />

  {#if shown.length > 0}
    <div class="gauges" class:bars={prefs.gauge === 'bars'} class:kept={stage.kept && !!source.error} style:--tone={provider.tone}>
      {#each shown as gauge (gauge.key)}
        <Gauge {gauge} health={source.health} {now} detail={shared.has(gauge.minutes)} />
      {/each}
    </div>
  {/if}
  {#if hiddenN > 0}
    <p class="masked" class:alone={shown.length === 0}>
      <Icon name="eye" size={13} />
      {shown.length === 0
        ? tr('Toutes les fenêtres sont masquées', 'All windows are hidden')
        : hiddenN === 1
          ? tr('1 fenêtre masquée', '1 window hidden')
          : tr(`${hiddenN} fenêtres masquées`, `${hiddenN} windows hidden`)}
      <button class="link" type="button" onclick={() => prefs.showAllWindows(source.key)}>{tr('Tout afficher', 'Show all')}</button>
    </p>
  {/if}

  <Dialog bind:open={picking} title={tr('Fenêtres affichées', 'Windows shown')}>
    <div class="stack">
      <p class="faint small">
        {tr(
          `Choisissez les fenêtres de « ${source.label} » à garder sur cet ordinateur. C’est un réglage d’affichage : la collecte, les statistiques et les alertes restent inchangées.`,
          `Choose the windows of “${source.label}” to keep on this computer. This only changes the display: collection, statistics and alerts stay the same.`
        )}
      </p>
      <WindowPicker {source} />
      <div class="row picker-actions">
        <span class="grow"></span>
        <button class="btn primary" type="button" onclick={() => (picking = false)}>{tr('Terminé', 'Done')}</button>
      </div>
    </div>
  </Dialog>

  {#if source.provenance}
    <details class="faint small"><summary>{tr('Origine de la mesure', 'Measurement origin')}</summary><p class="selectable">{source.provenance}</p></details>
  {/if}
</section>

<style>
  /* Compacte : la carte est un conteneur nommé, ses jauges passent en lignes dès qu’elle est large. */
  .source {
    container: card / inline-size;
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 16px 20px 18px;
  }
  .dim {
    opacity: 0.8;
  }
  /* Titre et statut sur une ligne, provenance dessous sur toute la largeur : pas de retour à la ligne parasite. */
  header {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    column-gap: 12px;
    row-gap: 1px;
    align-items: center;
  }
  .markwrap {
    grid-row: 1 / span 2;
    position: relative;
    display: grid;
  }
  /* Origine de la source : un petit écusson contre le logo, ordinateur ou Hub. */
  .origin {
    position: absolute;
    right: -6px;
    bottom: -6px;
    width: 19px;
    height: 19px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: var(--surface-2);
    color: var(--text-2);
    box-shadow:
      0 0 0 2px var(--surface),
      inset 0 0 0 1px var(--line-2);
  }
  .origin.hub {
    color: var(--accent-hi);
    background: color-mix(in srgb, var(--accent) 18%, var(--surface-2));
    box-shadow:
      0 0 0 2px var(--surface),
      inset 0 0 0 1px var(--accent-line);
  }
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
  header > .grow {
    display: contents;
  }
  header h3 {
    grid-column: 2;
    grid-row: 1;
    align-self: end;
  }
  header .meta {
    grid-column: 2 / -1;
    grid-row: 2;
  }
  header > .row {
    grid-column: 3;
    grid-row: 1;
    justify-content: flex-end;
  }
  /* Le crayon reste collé au nom : une pastille d’état large ne doit pas le renvoyer à la ligne. */
  h3 {
    display: flex;
    align-items: center;
    min-width: 0;
    font: 600 16px/1.3 var(--font-display);
  }
  h3 > span {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .rename {
    flex: none;
  }
  /* Le crayon n'apparaît qu'au survol de la carte ou au focus clavier, mais reste toujours atteignable. */
  .rename {
    appearance: none;
    border: 0;
    background: none;
    padding: 4px;
    margin-left: 2px;
    vertical-align: -2px;
    border-radius: 4px;
    color: var(--text-3);
    cursor: pointer;
    opacity: 0;
    transition:
      opacity 0.14s,
      color 0.14s;
  }
  .source:hover .rename,
  .rename:focus-visible {
    opacity: 1;
  }
  .rename:hover {
    color: var(--text);
  }
  @media (hover: none) {
    .rename {
      opacity: 0.7;
    }
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--text-3);
  }
  .busy {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--text-2);
  }
  .busy :global(svg) {
    animation: spin 1.1s linear infinite;
  }
  .gauges {
    display: flex;
    flex-wrap: wrap;
    gap: 18px 34px;
    padding-top: 14px;
    border-top: 1px solid var(--line);
  }
  .filtered {
    color: var(--accent-hi);
  }
  /* Œil et corbeille, comme le crayon : visibles au survol de la carte ou dès que le clavier y entre. */
  .contextual {
    display: contents;
  }
  .contextual:not(.pinned) > :global(button) {
    opacity: 0;
    transition: opacity 0.14s;
  }
  .source:hover .contextual > :global(button),
  .source:focus-within .contextual > :global(button) {
    opacity: 1;
  }
  @media (hover: none) {
    .contextual:not(.pinned) > :global(button) {
      opacity: 1;
    }
  }
  .masked {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    font-size: 12px;
    color: var(--text-3);
  }
  .masked.alone {
    padding-top: 14px;
    border-top: 1px solid var(--line);
  }
  .masked .link {
    appearance: none;
    border: 0;
    background: none;
    padding: 0;
    font: inherit;
    color: var(--accent);
    cursor: pointer;
  }
  .masked .link:hover {
    color: var(--accent-hi);
  }
  .picker-actions {
    padding-top: 4px;
  }
  /* Ancienne mesure conservée après un échec : visible, mais en retrait. */
  .gauges.kept {
    opacity: 0.72;
  }
  .gauges.bars {
    flex-direction: column;
    flex-wrap: nowrap;
    gap: 16px;
  }
  .gauges:not(.bars) {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(250px, 1fr));
    gap: 18px 0;
    margin-left: -25px;
    padding-left: 0;
    clip-path: inset(0 0 0 25px);
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
