<script lang="ts">
  import { app } from '$lib/store.svelte';
  import { hubConfigured } from '$lib/model';
  import type { HubTab } from '$lib/nav';
  import HubAlerts from './HubAlerts.svelte';
  import HubConnection from './HubConnection.svelte';
  import HubSources from './HubSources.svelte';

  const snapshot = $derived(app.snapshot!);
  const ready = $derived(hubConfigured(snapshot));
  const down = $derived(ready && !!snapshot.remote.error);

  let tab = $state<HubTab>('connection');
  const tabs: { id: HubTab; label: string }[] = [
    { id: 'connection', label: 'Connexion' },
    { id: 'sources', label: 'Sources du Hub' },
    { id: 'alerts', label: 'Alertes' },
  ];

  function onkey(event: KeyboardEvent) {
    const i = tabs.findIndex((t) => t.id === tab);
    const next = event.key === 'ArrowRight' ? i + 1 : event.key === 'ArrowLeft' ? i - 1 : null;
    if (next === null) return;
    event.preventDefault();
    tab = tabs[(next + tabs.length) % tabs.length].id;
    document.getElementById(`tab-${tab}`)?.focus();
  }
</script>

<div class="stack page">
  <header class="stack" style="gap: 4px">
    <span class="eyebrow">Hub</span>
    <h1>Votre Hub, si vous en avez un</h1>
    <p class="muted lede">
      Un Hub auto-hébergé collecte de son côté et vous alerte même PC éteint. Zanryo Desktop reste pleinement utilisable sans lui.
      <span class="state" class:on={ready && !down} class:down>{down ? 'Hub injoignable' : ready ? 'Hub connecté' : 'Hub non connecté'}</span>
    </p>
  </header>

  <div class="tabs" role="tablist" aria-label="Sections du Hub" tabindex="-1" onkeydown={onkey}>
    {#each tabs as t (t.id)}
      <button
        role="tab"
        id={`tab-${t.id}`}
        type="button"
        aria-selected={tab === t.id}
        aria-controls="hub-panel"
        tabindex={tab === t.id ? 0 : -1}
        class:active={tab === t.id}
        onclick={() => (tab = t.id)}>{t.label}</button
      >
    {/each}
  </div>

  <div id="hub-panel" role="tabpanel" aria-labelledby={`tab-${tab}`}>
    {#if tab === 'connection'}
      <HubConnection />
    {:else if tab === 'sources'}
      <HubSources goto={(t) => (tab = t)} />
    {:else}
      <HubAlerts goto={(t) => (tab = t)} />
    {/if}
  </div>
</div>

<style>
  .page {
    gap: 22px;
  }
  .lede {
    max-width: 66ch;
  }
  .state {
    margin-left: 8px;
    color: var(--text-3);
    white-space: nowrap;
  }
  .state.on {
    color: var(--ok);
  }
  .state.down {
    color: var(--warn);
  }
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
    font: 600 13px/1 var(--font-ui);
    color: var(--text-2);
    padding: 9px 16px;
    border-radius: 4px;
    white-space: nowrap;
    transition:
      color 0.14s,
      background 0.14s;
  }
  .tabs button:hover {
    color: var(--text);
  }
  /* Onglet courant : surface relevée et filet d’accent dessous. */
  .tabs button.active {
    color: var(--text);
    background: var(--surface-2);
    box-shadow: inset 0 -2px 0 var(--accent);
  }
  .tabs button:focus-visible {
    outline-offset: 1px;
  }
</style>
