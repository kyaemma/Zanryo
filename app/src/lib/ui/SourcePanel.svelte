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
  import StatusChip from './StatusChip.svelte';
  import SourceIssue from './SourceIssue.svelte';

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
      {#if source.collecting}<span class="busy"><Icon name="refresh" size={14} />Collecte…</span>{/if}
      <!-- Un statut n’apparaît que lorsqu’il y a quelque chose à signaler ; l’aperçu résume la fraîcheur globale. -->
      {#if source.health !== 'fresh'}<StatusChip health={source.health} />{/if}
      {@render actions?.()}
    </div>
  </header>

  {#if source.error}
    <SourceIssue error={source.error} />
  {/if}

  {#if source.gauges.length > 0}
    <div class="gauges" class:bars={prefs.gauge === 'bars'} style:--tone={provider.tone}>
      {#each source.gauges as gauge (gauge.key)}
        <Gauge {gauge} health={source.health} {now} />
      {/each}
    </div>
  {:else if source.health === 'disabled'}
    <p class="empty muted small">Source désactivée et sans mesure conservée.</p>
  {:else if !source.error}
    <div class="gauges" class:bars={prefs.gauge === 'bars'} style:--tone={provider.tone}>
      <Gauge
        gauge={null}
        health={source.health}
        {now}
        emptyText={source.origin === 'local' ? 'Aucun quota lu : rien n’est affiché plutôt qu’un faux 0 %.' : 'Le Hub n’a pas encore reçu de mesure.'}
      />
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
  h3 {
    font: 600 16px/1.3 var(--font-display);
    overflow-wrap: anywhere;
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
  .gauges.bars {
    flex-direction: column;
    flex-wrap: nowrap;
    gap: 16px;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
