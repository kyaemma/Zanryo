<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { QuotaSource } from '$lib/model';
  import { ago } from '$lib/format';
  import Gauge from './Gauge.svelte';
  import Icon from './Icon.svelte';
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
</script>

<section class="panel source" class:dim={source.health === 'disabled'} aria-label={source.label}>
  <header>
    <div class="grow">
      <h3 class="selectable">{source.label}</h3>
      <p class="meta">
        <span>{originNote}</span>
        <span aria-hidden="true">·</span>
        <span>{source.provider === 'codex' ? 'Codex' : source.provider}</span>
        {#if source.observedAt}
          <span aria-hidden="true">·</span>
          <span>mesure {ago(source.observedAt, now)}</span>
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
    <div class="gauges">
      {#each source.gauges as gauge (gauge.key)}
        <Gauge {gauge} health={source.health} {now} />
      {/each}
    </div>
  {:else if source.health === 'disabled'}
    <p class="empty muted small">Source désactivée et sans mesure conservée.</p>
  {:else if !source.error}
    <div class="gauges">
      <Gauge
        gauge={null}
        health={source.health}
        {now}
        emptyText={source.origin === 'local' ? 'Aucun quota lu : rien n’est affiché plutôt qu’un faux 0 %.' : 'Le Hub n’a pas encore reçu de mesure.'}
      />
    </div>
  {/if}

  {@render footer?.()}
</section>

<style>
  .source {
    display: flex;
    flex-direction: column;
    gap: 18px;
  }
  .dim {
    opacity: 0.78;
  }
  header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
  }
  h3 {
    font: 400 18px/1.3 var(--font-display);
    letter-spacing: -0.005em;
    overflow-wrap: anywhere;
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    font-size: 12.5px;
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
    gap: 22px 34px;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
