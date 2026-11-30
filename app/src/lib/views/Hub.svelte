<script lang="ts">
  import { app } from '$lib/store.svelte';
  import { hubConfigured } from '$lib/model';
  import { tr } from '$lib/i18n.svelte';
  import type { HubTab, View } from '$lib/nav';
  import Icon from '$lib/ui/Icon.svelte';
  import HubAlerts from './HubAlerts.svelte';
  import HubConnection from './HubConnection.svelte';

  let { go }: { go: (view: View) => void } = $props();

  const snapshot = $derived(app.snapshot!);
  const ready = $derived(hubConfigured(snapshot));
  const down = $derived(ready && !!snapshot.remote.error);

  // Un Hub qui répond n’a plus besoin de sa connexion en premier : on ouvre sur ses alertes.
  let tab = $state<HubTab>(hubConfigured(app.snapshot!) ? 'alerts' : 'connection');
  const tabs = $derived<{ id: HubTab; label: string }[]>([
    { id: 'alerts', label: tr('Alertes', 'Alerts') },
    { id: 'connection', label: tr('Connexion', 'Connection') },
  ]);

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
    <h1>{tr('Votre Hub', 'Your Hub')}</h1>
    <p class="muted lede">
      {tr('Un Hub auto-hébergé collecte de son côté et vous alerte même PC éteint. Zanryo Desktop reste pleinement utilisable sans lui.', 'A self-hosted Hub collects on its own side and alerts you even when the PC is off. Zanryo Desktop stays fully usable without it.')}
      <span class="state" class:on={ready && !down} class:down>{down ? tr('Hub injoignable', 'Hub unreachable') : ready ? tr('Hub connecté', 'Hub connected') : tr('Hub non connecté', 'Hub not connected')}</span>
    </p>
    {#if ready}
      <div class="row"><button class="btn small" type="button" onclick={() => go('sources')}><Icon name="sources" size={14} />{tr('Sources du Hub', 'Hub sources')}</button></div>
    {/if}
  </header>

  <div class="tabs" role="tablist" aria-label={tr('Sections du Hub', 'Hub sections')} tabindex="-1" onkeydown={onkey}>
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
