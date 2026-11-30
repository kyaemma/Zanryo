<script lang="ts">
  import { app } from '$lib/store.svelte';
  import { hubConfigured, remoteSources } from '$lib/model';
  import { hubFlows } from '$lib/hubFlow.svelte';
  import { tr } from '$lib/i18n.svelte';
  import type { View } from '$lib/nav';
  import Icon from '$lib/ui/Icon.svelte';
  import HubSources from './HubSources.svelte';
  import SourceRow from './SourceRow.svelte';
  import SourceSetup from './SourceSetup.svelte';

  /** Toutes les sources, en deux onglets : celles du Hub d’abord quand il est connecté. */
  let { go }: { go: (view: View) => void } = $props();
  const snapshot = $derived(app.snapshot!);
  const ready = $derived(hubConfigured(snapshot));
  const hubCount = $derived(remoteSources(snapshot).filter((s) => s.origin === 'hub').length + hubFlows.items.filter((f) => !remoteSources(snapshot).some((s) => s.id === f.id)).length);

  type Tab = 'hub' | 'local';
  // Un parcours Hub en cours ramène sur son onglet, même si le Hub est momentanément injoignable.
  let tab = $state<Tab>(hubConfigured(app.snapshot!) || hubFlows.items.length > 0 ? 'hub' : 'local');
  const tabs = $derived<{ id: Tab; label: string; count: number }[]>([
    { id: 'hub', label: tr('Mon Hub', 'My Hub'), count: hubCount },
    { id: 'local', label: tr('Cet ordinateur', 'This computer'), count: snapshot.sources.length },
  ]);

  // Sans source locale, l’ajout est la seule chose à faire : le panneau est ouvert d’emblée.
  let adding = $state(false);
  const open = $derived(adding || snapshot.sources.length === 0);

  function onkey(event: KeyboardEvent) {
    if (event.key !== 'ArrowRight' && event.key !== 'ArrowLeft') return;
    event.preventDefault();
    tab = tab === 'hub' ? 'local' : 'hub';
    document.getElementById(`sources-tab-${tab}`)?.focus();
  }
</script>

<div class="stack page">
  <header class="head">
    <div class="stack" style="gap: 4px">
      <span class="eyebrow">Sources</span>
      <h1>{tr('Vos sources', 'Your sources')}</h1>
    </div>
    {#if tab === 'local' && snapshot.sources.length > 0}
      <button class="btn" type="button" aria-expanded={open} onclick={() => (adding = !adding)}>
        <Icon name={open ? 'close' : 'plus'} size={15} />{open ? tr('Fermer', 'Close') : tr('Ajouter une source', 'Add a source')}
      </button>
    {/if}
  </header>

  <div class="tabs" role="tablist" aria-label={tr('Origine des sources', 'Source origin')} tabindex="-1" onkeydown={onkey}>
    {#each tabs as t (t.id)}
      <button
        role="tab"
        id={`sources-tab-${t.id}`}
        type="button"
        aria-selected={tab === t.id}
        aria-controls="sources-panel"
        tabindex={tab === t.id ? 0 : -1}
        class:active={tab === t.id}
        onclick={() => (tab = t.id)}
      >
        <Icon name={t.id === 'hub' ? 'hub' : 'desktop'} size={15} />{t.label}
        {#if t.id === 'hub' && !ready}<small>{tr('non connecté', 'not connected')}</small>{:else}<small>{t.count}</small>{/if}
      </button>
    {/each}
  </div>

  <div id="sources-panel" class="stack panel-body" role="tabpanel" aria-labelledby={`sources-tab-${tab}`}>
    {#if tab === 'hub'}
      <HubSources connect={() => go('hub')} />
    {:else}
      <p class="muted lede">{tr('Lues sur ce PC avec vos CLI déjà connectées, tant que Zanryo tourne (même réduit dans la zone de notification).', 'Read on this PC with your CLIs already signed in, while Zanryo runs (even minimized to the notification area).')}</p>
      {#if open}
        <!-- Seul un ajout local referme le panneau. -->
        <SourceSetup target="local" added={(_, where) => { if (where === 'local') adding = false; }} toHub={() => (tab = 'hub')} />
      {/if}
      {#each snapshot.sources as view (view.source.id)}
        <SourceRow {view} />
      {/each}
    {/if}
  </div>
</div>

<style>
  .page { gap: 18px; }
  .panel-body { gap: 18px; }
  .head { display: flex; align-items: flex-end; justify-content: space-between; gap: 18px; flex-wrap: wrap; }
  .lede { max-width: 62ch; margin: 0; }
  .tabs {
    display: inline-flex;
    align-self: flex-start;
    gap: 2px;
    padding: 3px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--line);
    background: var(--field);
    max-width: 100%;
    overflow-x: auto;
  }
  .tabs button {
    appearance: none;
    border: 0;
    background: none;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font: 600 13px/1 var(--font-ui);
    color: var(--text-2);
    padding: 9px 16px;
    border-radius: 4px;
    white-space: nowrap;
    transition: color 0.14s, background 0.14s;
  }
  .tabs button:hover { color: var(--text); }
  .tabs button.active { color: var(--text); background: var(--surface-2); box-shadow: inset 0 -2px 0 var(--accent); }
  .tabs small { font-weight: 500; color: var(--text-3); font-variant-numeric: tabular-nums; }
  .tabs button:focus-visible { outline-offset: 1px; }
</style>
