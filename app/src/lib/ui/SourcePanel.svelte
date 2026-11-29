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
  import StageChip from './StageChip.svelte';
  import SourceStatus from './SourceStatus.svelte';
  import { stageOf } from '$lib/sourceState';

  let {
    source,
    now,
    actions,
    footer,
  }: { source: QuotaSource; now: number; actions?: Snippet; footer?: Snippet } = $props();

  const originNote = $derived(
    source.origin === 'local'
      ? 'Cet ordinateur'
      : source.origin === 'hub'
        ? 'Collectée par le Hub'
        : 'Synchronisée depuis un Desktop',
  );
  const provider = $derived(providerOf(source.provider));
  const stage = $derived(stageOf(source));
  // L’identifiant d’une fenêtre n’est montré que s’il distingue deux fenêtres de même durée.
  const shared = $derived.by(() => {
    const seen = new Map<number, number>();
    for (const g of source.gauges) seen.set(g.minutes, (seen.get(g.minutes) ?? 0) + 1);
    return new Set([...seen].filter(([, n]) => n > 1).map(([m]) => m));
  });
</script>

<section class="panel source" class:dim={source.health === 'disabled'} aria-label={source.label}>
  <header>
    <ProviderMark provider={source.provider} size={34} />
    <div class="grow">
      <h3>
        <span class="selectable">{source.label}</span>
        <button
          class="rename"
          type="button"
          aria-label={`Renommer ${source.label}`}
          title={source.origin === 'local' ? 'Renommer la source' : 'Nom d’affichage (local à cet ordinateur)'}
          onclick={() => renamer.start(source)}
        >
          <Icon name="edit" size={13} />
        </button>
      </h3>
      <p class="meta">
        <!-- Un statut n’apparaît que lorsqu’il y a quelque chose à signaler ; l’aperçu résume la fraîcheur globale. -->
        {#if stage.kind !== 'ok'}<StageChip {stage} />{/if}
        <span>{originNote}</span>
        {#if source.hubLabel}
          <span aria-hidden="true">·</span>
          <span title="Libellé d’origine sur le Hub">Hub : « {source.hubLabel} »</span>
        {/if}
        {#if source.observedAt}
          <span aria-hidden="true">·</span>
          <span>mesure {ago(source.observedAt, now)}</span>
        {/if}
        {#if footer}
          <span aria-hidden="true">·</span>
          {@render footer()}
        {/if}
      </p>
    </div>
    <div class="row">
      {#if source.collecting && stage.kind !== 'reading'}<span class="busy"><Icon name="refresh" size={14} />Collecte…</span>{/if}
      {@render actions?.()}
    </div>
  </header>

  <SourceStatus {source} {stage} />

  {#if source.gauges.length > 0}
    <div class="gauges" class:bars={prefs.gauge === 'bars'} class:kept={stage.kept && !!source.error} style:--tone={provider.tone}>
      {#each source.gauges as gauge (gauge.key)}
        <Gauge {gauge} health={source.health} {now} detail={shared.has(gauge.minutes)} />
      {/each}
    </div>
  {/if}

  {#if source.provenance}
    <details class="faint small"><summary>Origine de la mesure</summary><p class="selectable">{source.provenance}</p></details>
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
  header > :global(.mark) {
    grid-row: 1 / span 2;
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
