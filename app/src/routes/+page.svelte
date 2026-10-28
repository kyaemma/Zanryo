<script lang="ts">
  import { fade } from 'svelte/transition';
  import { onMount } from 'svelte';
  import { app } from '$lib/store.svelte';
  import { dur } from '$lib/motion';
  import { hubConfigured } from '$lib/model';
  import type { View } from '$lib/nav';
  import Ambient from '$lib/ui/Ambient.svelte';
  import Icon, { type IconName } from '$lib/ui/Icon.svelte';
  import TitleBar from '$lib/ui/TitleBar.svelte';
  import Toasts from '$lib/ui/Toasts.svelte';
  import Hub from '$lib/views/Hub.svelte';
  import Overview from '$lib/views/Overview.svelte';
  import Settings from '$lib/views/Settings.svelte';
  import Sources from '$lib/views/Sources.svelte';

  let view = $state<View>('overview');

  const items: { id: View; label: string; icon: IconName }[] = [
    { id: 'overview', label: 'Aperçu', icon: 'overview' },
    { id: 'sources', label: 'Sources locales', icon: 'sources' },
    { id: 'hub', label: 'Hub', icon: 'hub' },
    { id: 'settings', label: 'Réglages', icon: 'settings' },
  ];

  const snapshot = $derived(app.snapshot);
  const hubOn = $derived(snapshot ? hubConfigured(snapshot) : false);
  const hubDown = $derived(hubOn && !!snapshot?.remote.error);
  const active = $derived(snapshot ? snapshot.sources.filter((s) => s.source.enabled).length : 0);

  let stage = $state<HTMLElement>();
  function go(next: View) {
    view = next;
    stage?.scrollTo({ top: 0 });
  }

  function shortcut(event: KeyboardEvent) {
    if (!event.ctrlKey || event.altKey || event.shiftKey) return;
    const index = Number(event.key) - 1;
    if (index >= 0 && index < items.length) {
      event.preventDefault();
      go(items[index].id);
    }
  }

  onMount(() => app.start());
</script>

<svelte:window onkeydown={shortcut} />

<div class="shell">
  <Ambient {view} />
  <TitleBar />

  <div class="body">
    <nav class="rail" aria-label="Navigation principale">
      <ul>
        {#each items as item, i (item.id)}
          <li>
            <button
              type="button"
              class:current={view === item.id}
              aria-current={view === item.id ? 'page' : undefined}
              title={`${item.label} (Ctrl+${i + 1})`}
              onclick={() => go(item.id)}
            >
              <Icon name={item.icon} size={19} />
              <span>{item.label}</span>
            </button>
          </li>
        {/each}
      </ul>

      {#if snapshot}
        <div class="status" aria-label="État des connexions">
          <p><i class:on={active > 0}></i><span>{active > 0 ? `${active} source${active > 1 ? 's' : ''} locale${active > 1 ? 's' : ''} active${active > 1 ? 's' : ''}` : 'Aucune source active'}</span></p>
          <p><i class:on={hubOn && !hubDown} class:down={hubDown}></i><span>{hubDown ? 'Hub injoignable' : hubOn ? 'Hub connecté' : 'Hub non connecté'}</span></p>
        </div>
      {/if}
    </nav>

    <main class="stage" bind:this={stage} tabindex="-1">
      <div class="content">
        {#if snapshot}
          {#if snapshot.storage_error}
            <p class="callout bad selectable banner" role="alert">
              <Icon name="warn" size={16} />
              <span>{snapshot.storage_error} Les données existantes sont conservées.</span>
            </p>
          {/if}
          {#key view}
            <div class="view" in:fade={{ duration: dur(260), delay: dur(60) }}>
              {#if view === 'overview'}
                <Overview {go} />
              {:else if view === 'sources'}
                <Sources />
              {:else if view === 'hub'}
                <Hub />
              {:else}
                <Settings />
              {/if}
            </div>
          {/key}
        {:else if app.loadError}
          <div class="panel unavailable stack">
            <span class="eyebrow">{app.native ? 'Backend indisponible' : 'Aperçu navigateur'}</span>
            <h1>{app.native ? 'Impossible de lire les données' : 'Ouvrez Zanryo dans l’application'}</h1>
            <p class="muted selectable">{app.loadError}</p>
            {#if !app.native}
              <p class="faint small">
                Cette page n’affiche volontairement aucune donnée fictive : lancez <span class="mono">bun run tauri dev</span> ou l’application installée pour voir vos vrais quotas.
              </p>
            {:else}
              <div class="row"><button class="btn primary" type="button" onclick={() => app.reload()}><Icon name="refresh" size={15} />Réessayer</button></div>
            {/if}
          </div>
        {:else}
          <p class="muted loading"><Icon name="refresh" size={16} /> Connexion au backend natif…</p>
        {/if}
      </div>
    </main>
  </div>

  <Toasts />
</div>

<style>
  .shell {
    position: relative;
    height: 100vh;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .body {
    position: relative;
    z-index: 1;
    flex: 1;
    min-height: 0;
    display: flex;
  }

  /* ——— Rail de navigation ——— */
  .rail {
    flex: none;
    width: 216px;
    padding: 10px 14px 18px 14px;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 20px;
  }
  .rail ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .rail button {
    appearance: none;
    width: 100%;
    display: flex;
    align-items: center;
    gap: 13px;
    padding: 11px 14px;
    border: 0;
    border-radius: 14px;
    background: transparent;
    color: var(--text-2);
    font: 500 14px/1 var(--font-ui);
    text-align: left;
    cursor: pointer;
    position: relative;
    transition:
      color 0.2s,
      background 0.3s var(--ease);
  }
  .rail button:hover {
    color: var(--text);
    background: rgba(255, 224, 240, 0.05);
  }
  .rail button.current {
    color: #fff;
    background: linear-gradient(100deg, rgba(246, 185, 210, 0.16), rgba(216, 66, 127, 0.07));
  }
  .rail button.current::before {
    content: '';
    position: absolute;
    left: -14px;
    top: 10px;
    bottom: 10px;
    width: 3px;
    border-radius: 0 3px 3px 0;
    background: linear-gradient(var(--rose), var(--berry));
    box-shadow: 0 0 12px rgba(236, 134, 178, 0.8);
  }
  .rail button.current :global(svg) {
    color: var(--rose);
  }
  .rail button:focus-visible {
    outline-offset: -2px;
  }
  .status {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 0 14px;
    font-size: 12px;
    color: var(--text-3);
  }
  .status p {
    display: flex;
    align-items: center;
    gap: 9px;
  }
  .status i {
    flex: none;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    border: 1.5px solid var(--text-3);
  }
  .status i.down {
    border-color: transparent;
    background: var(--warn);
    box-shadow: 0 0 8px var(--warn);
  }
  .status i.on {
    border-color: transparent;
    background: var(--ok);
    box-shadow: 0 0 8px var(--ok);
  }

  /* ——— Scène ——— */
  .stage {
    flex: 1;
    min-width: 0;
    overflow-y: auto;
    outline: none;
  }
  .content {
    max-width: 1000px;
    margin: 0 auto;
    padding: 12px 40px 48px 20px;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }
  .loading {
    display: flex;
    align-items: center;
    gap: 10px;
    padding-top: 40px;
  }
  .unavailable {
    max-width: 560px;
    margin-top: 40px;
    gap: 12px;
  }

  /* ——— Petites fenêtres : le rail se réduit aux icônes ——— */
  @media (max-width: 900px) {
    .rail {
      width: 68px;
      padding-inline: 10px;
    }
    .rail button {
      justify-content: center;
      padding-inline: 0;
    }
    .rail button span,
    .status span {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip-path: inset(50%);
      white-space: nowrap;
    }
    .rail button.current::before {
      left: -10px;
    }
    .status {
      align-items: center;
      padding: 0;
    }
    .content {
      padding-inline: 8px 22px;
    }
  }
</style>
