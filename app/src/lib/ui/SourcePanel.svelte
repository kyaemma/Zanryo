<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { QuotaSource } from '$lib/model';
  import { ago } from '$lib/format';
  import { prefs } from '$lib/prefs.svelte';
  import { providerOf } from '$lib/providers';
  import Gauge from './Gauge.svelte';
  import Icon from './Icon.svelte';
  import ProviderMark from './ProviderMark.svelte';
  import StatusChip from './StatusChip.svelte';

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
  // Essai « surface » : seule une carte dont le fournisseur définit une version claire en change.
  const paper = $derived(prefs.look === 'surface' && provider.paper !== null);
  const tone = $derived(paper && provider.paper ? provider.paper : provider.bar);
</script>

<section class="panel source" class:dim={source.health === 'disabled'} class:paper aria-label={source.label}>
  <header>
    <ProviderMark provider={source.provider} size={34} />
    <div class="grow">
      <h3 class="selectable">{source.label}</h3>
      <p class="meta">
        <span>{originNote}</span>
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
      <StatusChip health={source.health} />
      {@render actions?.()}
    </div>
  </header>

  {#if source.error}
    <p class="callout {source.health === 'error' ? 'bad' : 'warn'} selectable" role="alert">
      <Icon name="warn" size={16} />
      <span>{source.error}</span>
    </p>
  {/if}

  {#if source.gauges.length > 0}
    <div class="gauges" class:bars={prefs.gauge === 'bars'} style:--p0={tone.from} style:--pb={tone.mid} style:--pa={tone.to} style:--pc={tone.cap}>
      {#each source.gauges as gauge (gauge.key)}
        <Gauge {gauge} health={source.health} {now} />
      {/each}
    </div>
  {:else if source.health === 'disabled'}
    <p class="empty muted small">Source désactivée et sans mesure conservée.</p>
  {:else if !source.error}
    <div class="gauges" class:bars={prefs.gauge === 'bars'} style:--p0={tone.from} style:--pb={tone.mid} style:--pa={tone.to} style:--pc={tone.cap}>
      <Gauge
        gauge={null}
        health={source.health}
        {now}
        emptyText={source.origin === 'local' ? 'Aucun quota lu : rien n’est affiché plutôt qu’un faux 0 %.' : 'Le Hub n’a pas encore reçu de mesure.'}
      />
    </div>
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
  /*
   * Surface claire (essai) : blanc cassé neutre, texte encre. Les couleurs de texte, de contour et
   * d’état sont redéfinies ici, donc tout ce que contient la carte suit sans règle propre.
   */
  .source.paper {
    --text: #1b1421;
    --text-2: #4a3f53;
    --text-3: #6b5f75;
    --edge: rgba(44, 24, 56, 0.12);
    --edge-hi: rgba(44, 24, 56, 0.26);
    --rose: #a82963;
    --ok: #17724f;
    --warn: #915408;
    --bad: #b0233c;
    --track: rgba(44, 24, 56, 0.1);
    --track-edge: rgba(44, 24, 56, 0.05);
    --track-dash: rgba(44, 24, 56, 0.28);
    --chip: rgba(255, 255, 255, 0.96);
    --low-a: #f2b45e;
    --low-b: #d8812c;
    --crit-a: #ee8f6c;
    --crit-b: #c4283f;
    --crit-num: #b0233c;
    --stale-a: #b9afba;
    --stale-b: #8b7e8a;
    --cap-alert: #1b1421;
    color: var(--text);
    /* Blanc cassé légèrement translucide : le flou du verre laisse deviner le fond aubergine. */
    background: linear-gradient(
      168deg,
      rgba(252, 251, 249, var(--paper-a, 0.88)) 0%,
      rgba(243, 240, 238, var(--paper-a, 0.88)) 62%,
      rgba(235, 231, 230, var(--paper-a, 0.88)) 100%
    );
    border-color: rgba(255, 255, 255, 0.6);
    box-shadow:
      0 28px 52px -28px rgba(0, 0, 0, 0.9),
      0 2px 6px -2px rgba(0, 0, 0, 0.4),
      inset 0 1px 0 #fff;
  }
  .paper :global(.btn:not(.quiet)) {
    background: rgba(44, 24, 56, 0.045);
  }
  .paper :global(.btn:hover:not(:disabled)),
  .paper :global(.btn.quiet:hover:not(:disabled)) {
    background: rgba(44, 24, 56, 0.09);
    border-color: var(--edge-hi);
  }
  .paper :global(.callout) {
    background: rgba(44, 24, 56, 0.045);
  }
  .paper :global(.callout.warn) {
    border-color: rgba(145, 84, 8, 0.35);
    background: rgba(145, 84, 8, 0.07);
  }
  .paper :global(.callout.bad) {
    border-color: rgba(176, 35, 60, 0.35);
    background: rgba(176, 35, 60, 0.07);
    color: #7e1a2d;
  }
  .dim {
    opacity: 0.78;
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
    font: 400 17px/1.3 var(--font-display);
    letter-spacing: -0.005em;
    overflow-wrap: anywhere;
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
    color: var(--rose);
  }
  .busy :global(svg) {
    animation: spin 1.1s linear infinite;
  }
  .gauges {
    display: flex;
    flex-wrap: wrap;
    gap: 18px 34px;
    padding-top: 14px;
    border-top: 1px solid var(--edge);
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
