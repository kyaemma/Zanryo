<script lang="ts">
  import { onMount } from 'svelte';
  import { app } from '$lib/store.svelte';
  import { intro } from '$lib/intro.svelte';
  import { onboarding } from '$lib/onboarding.svelte';
  import { tr } from '$lib/i18n.svelte';

  // Les contrôles n’existent que sous Tauri ; l’aperçu navigateur n’affiche que l’identité.
  type Win = Awaited<ReturnType<typeof load>>;
  const load = async () => (await import('@tauri-apps/api/window')).getCurrentWindow();

  let win = $state<Win>();
  let maximized = $state(false);

  onMount(() => {
    if (!app.native) return;
    let off: (() => void) | undefined;
    let disposed = false;
    void load().then(async (w) => {
      if (disposed) return;
      win = w;
      maximized = await w.isMaximized();
      const stop = await w.onResized(async () => (maximized = await w.isMaximized()));
      if (disposed) stop();
      else off = stop;
    });
    return () => {
      disposed = true;
      off?.();
    };
  });
</script>

<div class="bar" data-tauri-drag-region>
  {#if !onboarding.active}
  <div class="brand" class:veiled={intro.veiled} aria-hidden="true">
    <span class="sign">残量</span>
    <span class="name">Zanryo</span>
  </div>
  {/if}

  {#if win}
    <div class="controls">
      <button type="button" aria-label={tr('Réduire', 'Minimize')} title={tr('Réduire', 'Minimize')} onclick={() => win?.minimize()}>
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><path d="M0 5.5h10" stroke="currentColor" stroke-width="1" /></svg>
      </button>
      <button type="button" aria-label={maximized ? tr('Restaurer', 'Restore') : tr('Agrandir', 'Maximize')} title={maximized ? tr('Restaurer', 'Restore') : tr('Agrandir', 'Maximize')} onclick={() => win?.toggleMaximize()}>
        {#if maximized}
          <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true">
            <path d="M2.5 2.5V.5h7v7h-2" />
            <rect x=".5" y="2.5" width="7" height="7" />
          </svg>
        {:else}
          <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><rect x=".5" y=".5" width="9" height="9" /></svg>
        {/if}
      </button>
      <button type="button" class="close" aria-label={tr('Fermer', 'Close')} title={tr('Fermer', 'Close')} onclick={() => win?.close()}>
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><path d="M0 0l10 10M10 0L0 10" stroke="currentColor" stroke-width="1" /></svg>
      </button>
    </div>
  {/if}
</div>

<style>
  .bar {
    position: relative;
    z-index: 5;
    flex: none;
    height: 40px;
    display: flex;
    align-items: stretch;
    justify-content: space-between;
  }
  /* 残量 ZANRYO : les deux éléments partagent la même ligne de base, quelle que soit leur police. */
  .brand {
    align-self: center;
    display: flex;
    align-items: baseline;
    gap: 11px;
    padding-left: 18px;
    pointer-events: none;
    transition:
      opacity 0.9s ease-out 0.1s,
      filter 0.9s ease-out 0.1s;
  }
  /* Pendant l’ouverture, le symbole est seul à l’écran ; l’en-tête se pose ensuite, en fondu. */
  .brand.veiled {
    opacity: 0;
    filter: blur(3px);
    transition: none;
  }
  .name {
    font: 600 12px/1 var(--font-display);
    letter-spacing: 0.2em;
    text-transform: uppercase;
    color: var(--text);
  }
  /* Petite signature : le mot japonais pour « ce qui reste », discrète et à peine teintée. */
  .sign {
    font: 400 11px/1 var(--font-kanji);
    letter-spacing: 0.22em;
    margin-right: -0.11em;
    color: color-mix(in srgb, var(--accent) 16%, var(--text-3));
    opacity: 0.85;
  }

  /* Chaque contrôle occupe toute la hauteur de la barre : la surface qui s’éclaire au survol est
     exactement la surface cliquable, jusqu’au bord de la fenêtre. */
  .controls {
    display: flex;
    margin-left: auto;
    align-items: stretch;
    height: 100%;
  }
  .controls button {
    appearance: none;
    border: 0;
    margin: 0;
    padding: 0;
    background: transparent;
    width: 48px;
    height: 100%;
    display: grid;
    place-items: center;
    color: var(--text);
    cursor: default;
    transition: background-color 0.12s;
  }
  .controls svg {
    opacity: 0.72;
    transition: opacity 0.12s;
  }
  .controls button:hover {
    background: color-mix(in srgb, var(--text) 10%, transparent);
  }
  .controls button:active {
    background: color-mix(in srgb, var(--text) 6%, transparent);
  }
  .controls button:hover svg,
  .controls button:focus-visible svg {
    opacity: 1;
  }
  /* Rouge de fermeture : l’état « destructif » du système, pas l’accent. */
  .controls button.close:hover {
    background: #c42b1c;
  }
  .controls button.close:active {
    background: #a8281b;
  }
  .controls button:focus-visible {
    outline: 1px solid var(--accent);
    outline-offset: -4px;
    border-radius: 0;
  }
</style>
