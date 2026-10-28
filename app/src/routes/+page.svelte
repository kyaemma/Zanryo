<script lang="ts">
  import { onMount } from 'svelte';
  import { app } from '$lib/store.svelte';
  import { hubConfigured } from '$lib/model';
  import { onboarding } from '$lib/onboarding.svelte';
  import type { View } from '$lib/nav';
  import Ambient from '$lib/ui/Ambient.svelte';
  import Icon, { type IconName } from '$lib/ui/Icon.svelte';
  import TitleBar from '$lib/ui/TitleBar.svelte';
  import Toasts from '$lib/ui/Toasts.svelte';
  import Hub from '$lib/views/Hub.svelte';
  import Onboarding from '$lib/views/Onboarding.svelte';
  import Overview from '$lib/views/Overview.svelte';
  import Settings from '$lib/views/Settings.svelte';
  import Sources from '$lib/views/Sources.svelte';

  let view = $state<View>('overview');

  // L’ordre fixe aussi les raccourcis Ctrl+1 à Ctrl+4.
  const items: { id: View; label: string; icon: IconName; group?: string }[] = [
    { id: 'overview', label: 'Aperçu', icon: 'overview', group: 'Quotas' },
    { id: 'sources', label: 'Sources locales', icon: 'sources' },
    { id: 'hub', label: 'Hub', icon: 'hub', group: 'Connexion' },
    { id: 'settings', label: 'Réglages', icon: 'settings' },
  ];
  const main = items.slice(0, 3);
  const settings = items[3];

  const snapshot = $derived(app.snapshot);
  const hubOn = $derived(snapshot ? hubConfigured(snapshot) : false);
  const hubDown = $derived(hubOn && !!snapshot?.remote.error);
  const active = $derived(snapshot ? snapshot.sources.filter((s) => s.source.enabled).length : 0);

  let stage = $state<HTMLElement>();
  function go(next: View) {
    view = next;
    stage?.scrollTo({ top: 0 });
  }

  // Décidé avant le premier rendu du snapshot, pour ne jamais laisser entrevoir l’interface habituelle.
  $effect.pre(() => {
    if (snapshot) onboarding.decide(snapshot);
  });

  function shortcut(event: KeyboardEvent) {
    if (onboarding.active) return;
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
  <Ambient view={onboarding.active ? 'onboarding' : view} />
  <TitleBar />

  {#if snapshot && onboarding.active}
    <Onboarding finish={() => onboarding.finish()} />
  {:else}
  <div class="body">
    {#snippet entry(item: (typeof items)[number])}
      <li>
        {#if item.group}<p class="group" aria-hidden="true">{item.group}</p>{/if}
        <button
          type="button"
          class:current={view === item.id}
          aria-current={view === item.id ? 'page' : undefined}
          title={`${item.label} (Ctrl+${items.indexOf(item) + 1})`}
          onclick={() => go(item.id)}
        >
          <Icon name={item.icon} size={18} />
          <span>{item.label}</span>
        </button>
      </li>
    {/snippet}

    {#if snapshot || app.loadError}
    <nav class="rail" aria-label="Navigation principale">
      <ul class="main">
        {#each main as item (item.id)}
          {@render entry(item)}
        {/each}
      </ul>

      <div class="bottom">
        <ul>
          {@render entry(settings)}
        </ul>
      {#if snapshot}
        <div class="status" aria-label="État des connexions">
          <p><i class:on={active > 0}></i><span>{active > 0 ? `${active} source${active > 1 ? 's' : ''} locale${active > 1 ? 's' : ''} active${active > 1 ? 's' : ''}` : 'Aucune source active'}</span></p>
          <p><i class:on={hubOn && !hubDown} class:down={hubDown}></i><span>{hubDown ? 'Hub injoignable' : hubOn ? 'Hub connecté' : 'Hub non connecté'}</span></p>
        </div>
      {/if}
      </div>
    </nav>
    {/if}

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
            <div class="view">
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
  {/if}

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
    width: 224px;
    padding: 8px 14px 16px 14px;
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
    gap: 2px;
  }
  .rail .main {
    gap: 2px;
  }
  /* Intitulés de groupe : une hiérarchie discrète au-dessus des entrées. */
  .group {
    margin: 16px 0 6px;
    padding: 0 12px;
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.16em;
    text-transform: uppercase;
    color: var(--text-3);
  }
  .main > li:first-child .group {
    margin-top: 4px;
  }
  .rail button {
    appearance: none;
    width: 100%;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 12px;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text-2);
    font: 500 14px/1 var(--font-ui);
    text-align: left;
    cursor: pointer;
    position: relative;
    box-shadow: inset 0 0 0 1px transparent;
    transition:
      color 0.2s,
      background 0.28s var(--ease),
      box-shadow 0.28s var(--ease);
  }
  .rail button :global(svg) {
    flex: none;
    transition:
      color 0.2s,
      transform 0.28s var(--ease);
  }
  .rail button:hover {
    color: var(--text);
    background: rgba(255, 224, 240, 0.06);
  }
  .rail button:hover :global(svg) {
    transform: translateX(1px) scale(1.06);
  }
  .rail button:active {
    background: rgba(255, 224, 240, 0.1);
  }
  /* Entrée active : fond lumineux, contour fin, barre d’accent qui se déploie. */
  .rail button.current {
    color: #fff;
    font-weight: 600;
    background: linear-gradient(95deg, rgba(246, 185, 210, 0.2), rgba(216, 66, 127, 0.09));
    box-shadow:
      inset 0 0 0 1px rgba(246, 185, 210, 0.26),
      0 8px 20px -14px rgba(216, 66, 127, 0.9);
  }
  .rail button::before {
    content: '';
    position: absolute;
    left: 0;
    top: 9px;
    bottom: 9px;
    width: 3px;
    border-radius: 0 3px 3px 0;
    background: linear-gradient(var(--rose), var(--berry));
    box-shadow: 0 0 12px rgba(236, 134, 178, 0.8);
    transform: scaleY(0);
    transition: transform 0.32s var(--ease);
  }
  .rail button.current::before {
    transform: scaleY(1);
  }
  .rail button.current :global(svg) {
    color: var(--rose);
  }
  /* Icône de réglages : un cran de 45° au survol et à l’activation, sans rien de continu. */
  .rail button :global(.gear) {
    transform-box: fill-box;
    transform-origin: center;
    transition: transform 0.7s var(--ease);
  }
  .rail button:hover :global(.gear),
  .rail button.current :global(.gear) {
    transform: rotate(45deg);
  }
  @media (prefers-reduced-motion: reduce) {
    .rail button :global(.gear) {
      transition: none;
    }
  }
  .rail button:focus-visible {
    outline-offset: -2px;
  }
  .bottom {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .status {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 14px 12px 0;
    border-top: 1px solid var(--edge);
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
  /*
   * Entrée d’une vue. Un parent en opacité < 1 isole le backdrop-filter de ses enfants : les cartes
   * perdraient leur flou pendant le fondu puis le retrouveraient d’un coup. La vue ne fait donc
   * qu’un léger glissement (la transformation n’isole pas), et ce sont les cartes elles-mêmes qui
   * apparaissent en fondu. Pas de remplissage final : plus aucune animation une fois terminée.
   */
  .view {
    animation: view-in 0.38s var(--ease) backwards;
  }
  .view :global(.panel),
  .view :global(h1),
  .view :global(.eyebrow),
  .view :global(.lede) {
    animation: panel-in 0.34s var(--ease) backwards;
  }
  .view :global(.panel .panel) {
    animation: none;
  }
  @keyframes view-in {
    from {
      transform: translateY(8px);
    }
  }
  @keyframes panel-in {
    from {
      opacity: 0;
    }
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
    .group {
      font-size: 0;
      margin: 10px 8px 6px;
      height: 1px;
      padding: 0;
      background: var(--edge);
    }
    .status {
      align-items: center;
      padding: 14px 0 0;
    }
    .content {
      padding-inline: 8px 22px;
    }
  }
</style>
