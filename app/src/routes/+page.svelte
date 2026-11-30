<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { backend } from '$lib/backend';
  import { app } from '$lib/store.svelte';
  import { hubFlows } from '$lib/hubFlow.svelte';
  import { tr } from '$lib/i18n.svelte';
  import { railStatus } from '$lib/model';
  import { onboarding } from '$lib/onboarding.svelte';
  import { intro } from '$lib/intro.svelte';
  import type { View } from '$lib/nav';
  import Backdrop from '$lib/ui/Backdrop.svelte';
  import CloseNotice from '$lib/ui/CloseNotice.svelte';
  import RenameDialog from '$lib/ui/RenameDialog.svelte';
  import Icon, { type IconName } from '$lib/ui/Icon.svelte';
  import TitleBar from '$lib/ui/TitleBar.svelte';
  import Toasts from '$lib/ui/Toasts.svelte';
  import Hub from '$lib/views/Hub.svelte';
  import Onboarding from '$lib/views/Onboarding.svelte';
  import Overview from '$lib/views/Overview.svelte';
  import Settings from '$lib/views/Settings.svelte';
  import Sources from '$lib/views/Sources.svelte';
  import Stats from '$lib/views/Stats.svelte';
  import Notifications from '$lib/views/Notifications.svelte';
  import Activity from '$lib/views/Activity.svelte';

  let view = $state<View>('overview');

  // L’ordre fixe aussi les raccourcis Ctrl+1 à Ctrl+6.
  // Labels en $derived : ils suivent un changement de langue.
  const items = $derived<{ id: View; label: string; icon: IconName; group?: string }[]>([
    { id: 'overview', label: tr('Aperçu', 'Overview'), icon: 'overview', group: tr('Quotas', 'Quotas') },
    { id: 'stats', label: tr('Statistiques', 'Statistics'), icon: 'chart' },
    { id: 'activity', label: tr('Activité', 'Activity'), icon: 'activity' },
    { id: 'sources', label: tr('Sources', 'Sources'), icon: 'sources' },
    { id: 'hub', label: 'Hub', icon: 'hub', group: tr('Connexion', 'Connection') },
    { id: 'notifications', label: tr('Notifications', 'Notifications'), icon: 'bell' },
    { id: 'settings', label: tr('Réglages', 'Settings'), icon: 'settings' },
  ]);
  const main = $derived(items.slice(0, -1));
  const shortcuts: View[] = ['overview', 'stats', 'sources', 'hub', 'notifications', 'settings', 'activity'];
  const settings = $derived(items[items.length - 1]);

  const snapshot = $derived(app.snapshot);
  $effect(() => {
    const revision = snapshot?.hub_context_revision;
    untrack(() => hubFlows.reset(revision));
  });
  // Ce que le pied de navigation dit : ce qui est activé, pas si les chiffres sont récents.
  const status = $derived(snapshot ? railStatus(snapshot) : null);

  let stage = $state<HTMLElement>();
  function go(next: View) {
    view = next;
    stage?.scrollTo({ top: 0 });
  }

  // Décidé avant le premier rendu du snapshot, pour ne jamais laisser entrevoir l’interface habituelle.
  $effect.pre(() => {
    if (snapshot) onboarding.decide(snapshot);
  });

  // La séquence d’ouverture démarre dès que la vue de départ est connue (parcours initial ou aperçu),
  // pour que le symbole se pose directement là où il restera.
  $effect(() => {
    if (snapshot || app.loadError) intro.start();
  });

  function shortcut(event: KeyboardEvent) {
    if (intro.blocking) {
      intro.skip();
      return;
    }
    if (onboarding.active) return;
    if (!event.ctrlKey || event.altKey || event.shiftKey) return;
    const index = Number(event.code.match(/^(?:Digit|Numpad)([1-7])$/)?.[1] ?? event.key) - 1;
    if (index >= 0 && index < items.length) {
      event.preventDefault();
      go(shortcuts[index]);
    }
  }

  onMount(() => {
    const stopIntro = intro.arm();
    const stopApp = app.start();
    // « Tous les réglages » depuis la zone de notification : la fenêtre s’ouvre sur la bonne page.
    let disposed = false;
    let unlisten: (() => void) | undefined;
    backend
      .onNavigate((next) => {
        intro.skip();
        if (!onboarding.active) go(next);
      })
      .then((off) => (disposed ? off() : (unlisten = off)))
      .catch(() => {});
    return () => {
      disposed = true;
      unlisten?.();
      stopIntro();
      stopApp();
    };
  });
</script>

<svelte:window onkeydown={shortcut} onpointerdown={() => intro.skip()} />

<div class="shell">
  <Backdrop view={onboarding.active ? 'onboarding' : view} />
  <TitleBar />

  <!-- Pendant le tracé d’ouverture, l’interface est masquée et inerte ; elle se révèle puis devient active. -->
  <div class="layer" class:veiled={intro.blocking} inert={intro.blocking}>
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
          title={`${item.label} (Ctrl+${shortcuts.indexOf(item.id) + 1})`}
          onclick={() => go(item.id)}
        >
          <Icon name={item.icon} size={18} />
          <span>{item.label}</span>
        </button>
      </li>
    {/snippet}

    {#if snapshot || app.loadError}
    <nav class="rail" aria-label={tr('Navigation principale', 'Main navigation')}>
      <ul class="main">
        {#each main as item (item.id)}
          {@render entry(item)}
        {/each}
      </ul>

      <div class="bottom">
        <ul>
          {@render entry(settings)}
        </ul>
      {#if status}
        <div class="status" aria-label={tr('Sources suivies et connexion', 'Tracked sources and connection')}>
          {#if status.local}<p title={status.local}><Icon name="sources" size={14} /><span>{status.local}</span></p>{/if}
          <p class={status.hubState} title={status.hub}><Icon name="hub" size={14} /><span>{status.hub}</span></p>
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
              <span>{snapshot.storage_error}{tr(' Les données existantes sont conservées.', ' Existing data is kept.')}</span>
            </p>
          {/if}
          {#key view}
            <div class="view">
              {#if view === 'overview'}
                <Overview {go} />
              {:else if view === 'stats'}
                <Stats {go} />
              {:else if view === 'sources'}
                <Sources {go} />
              {:else if view === 'hub'}
                <Hub {go} />
              {:else if view === 'notifications'}
                <Notifications {go} />
              {:else if view === 'activity'}
                <Activity {go} />
              {:else}
                <Settings />
              {/if}
            </div>
          {/key}
        {:else if app.loadError}
          <div class="panel unavailable stack">
            <span class="eyebrow">{app.native ? tr('Backend indisponible', 'Backend unavailable') : tr('Aperçu navigateur', 'Browser preview')}</span>
            <h1>{app.native ? tr('Impossible de lire les données', 'Cannot read the data') : tr('Ouvrez Zanryo dans l’application', 'Open Zanryo in the app')}</h1>
            <p class="muted selectable">{app.loadError}</p>
            {#if !app.native}
              <p class="faint small">
                {tr('Cette page n’affiche volontairement aucune donnée fictive : lancez ', 'This page deliberately shows no fake data: run ')}<span class="mono">bun run tauri dev</span>{tr(' ou l’application installée pour voir vos vrais quotas.', ' or the installed app to see your real quotas.')}
              </p>
            {:else}
              <div class="row"><button class="btn primary" type="button" onclick={() => app.reload()}><Icon name="refresh" size={15} />{tr('Réessayer', 'Retry')}</button></div>
            {/if}
          </div>
        {:else}
          <p class="muted loading"><Icon name="refresh" size={16} />{tr(' Connexion au backend natif…', ' Connecting to the native backend…')}</p>
        {/if}
      </div>
    </main>
  </div>
  {/if}
  </div>

  <RenameDialog />
  <CloseNotice />
  <Toasts />
</div>

<style>
  .shell {
    position: relative;
    height: 100vh;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--bg);
  }
  /* Couche de l’interface : au-dessus du fond, révélée en fondu à la fin de la séquence d’ouverture. */
  .layer {
    position: relative;
    z-index: 1;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    transition: opacity 0.7s ease-out 0.05s;
  }
  .layer.veiled {
    opacity: 0;
    transition: none;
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
    width: 220px;
    padding: 14px 12px 14px;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 20px;
    /* Presque opaque : le fond affleure à peine sous la navigation, qui reste parfaitement lisible. */
    background: color-mix(in srgb, var(--rail) 88%, transparent);
    border-right: 1px solid var(--line);
  }
  .rail ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  /* Intitulés de groupe : une hiérarchie discrète au-dessus des entrées. */
  .group {
    margin: 18px 0 6px;
    padding: 0 12px;
    font-size: 10.5px;
    font-weight: 600;
    letter-spacing: 0.14em;
    text-transform: uppercase;
    color: var(--text-3);
  }
  .main > li:first-child .group {
    margin-top: 0;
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
    transition:
      color 0.14s,
      background 0.14s;
  }
  .rail button :global(svg) {
    flex: none;
    color: var(--text-3);
    transition: color 0.14s;
  }
  .rail button:hover {
    color: var(--text);
    background: color-mix(in srgb, var(--text) 6%, transparent);
  }
  .rail button:hover :global(svg) {
    color: var(--text-2);
  }
  .rail button:active {
    background: color-mix(in srgb, var(--text) 9%, transparent);
  }
  /* Entrée active : surface plus claire et fine barre d’accent, la seule couleur du rail. */
  .rail button.current {
    color: var(--text);
    font-weight: 600;
    background: var(--surface);
  }
  .rail button::before {
    content: '';
    position: absolute;
    left: 0;
    top: 9px;
    bottom: 9px;
    width: 2px;
    border-radius: 2px;
    background: var(--accent);
    opacity: 0;
    transition: opacity 0.14s;
  }
  .rail button.current::before {
    opacity: 1;
  }
  .rail button.current :global(svg) {
    color: var(--accent);
  }
  /* Icône de réglages : un cran de 45° au survol et à l’activation, sans rien de continu. */
  .rail button :global(.gear) {
    transform-box: fill-box;
    transform-origin: center;
    transition: transform 0.5s var(--ease);
  }
  .rail button:hover :global(.gear),
  .rail button.current :global(.gear) {
    transform: rotate(45deg);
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
    border-top: 1px solid var(--line);
    font-size: 12px;
    color: var(--text-2);
  }
  /* Deux lignes de texte avec une mini-icône : ni point répété, ni vert permanent. */
  .status p {
    display: flex;
    align-items: center;
    gap: 9px;
    min-width: 0;
  }
  .status p :global(svg) {
    flex: none;
    color: var(--text-3);
  }
  .status span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .status p.off {
    color: var(--text-3);
  }
  .status p.down {
    color: var(--warn);
  }
  .status p.down :global(svg) {
    color: var(--warn);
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
    padding: 28px 40px 48px;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }
  /* Entrée d’une vue : un fondu bref, rien de plus. */
  .view {
    animation: view-in 0.2s ease-out backwards;
  }
  @keyframes view-in {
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
      width: 64px;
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
      margin: 10px 8px 8px;
      height: 1px;
      padding: 0;
      background: var(--line);
    }
    .main > li:first-child .group {
      display: none;
    }
    .status {
      align-items: center;
      padding: 14px 0 0;
    }
    .content {
      padding: 22px 20px 40px;
    }
  }
</style>
