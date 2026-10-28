<script lang="ts">
  import { onMount } from 'svelte';
  import { app } from '$lib/store.svelte';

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
  <div class="brand" aria-hidden="true">
    <span class="mark">残</span>
    <span class="name">Zanryo</span>
  </div>

  {#if win}
    <div class="controls">
      <button type="button" aria-label="Réduire" title="Réduire" onclick={() => win?.minimize()}>
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><path d="M0 5.5h10" stroke="currentColor" stroke-width="1" /></svg>
      </button>
      <button type="button" aria-label={maximized ? 'Restaurer' : 'Agrandir'} title={maximized ? 'Restaurer' : 'Agrandir'} onclick={() => win?.toggleMaximize()}>
        {#if maximized}
          <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true">
            <path d="M2.5 2.5V.5h7v7h-2" />
            <rect x=".5" y="2.5" width="7" height="7" />
          </svg>
        {:else}
          <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true"><rect x=".5" y=".5" width="9" height="9" /></svg>
        {/if}
      </button>
      <button type="button" class="close" aria-label="Fermer" title="Fermer" onclick={() => win?.close()}>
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
  .brand {
    display: flex;
    align-items: center;
    gap: 9px;
    padding-left: 18px;
    pointer-events: none;
  }
  .mark {
    font: 400 17px/1 var(--font-kanji);
    background: linear-gradient(135deg, var(--rose), var(--berry));
    -webkit-background-clip: text;
    background-clip: text;
    color: transparent;
  }
  .name {
    font: 400 12.5px/1 var(--font-display);
    letter-spacing: 0.22em;
    text-transform: uppercase;
    color: var(--text-2);
  }

  /* Chaque contrôle occupe toute la hauteur de la barre : la surface qui s’éclaire au survol est
     exactement la surface cliquable, jusqu’au bord de la fenêtre. */
  .controls {
    display: flex;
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
    color: #fff;
    cursor: default;
    transition: background-color 0.14s;
  }
  .controls svg {
    opacity: 0.78;
    transition: opacity 0.14s;
  }
  .controls button:hover {
    background: rgba(255, 232, 245, 0.14);
  }
  .controls button:active {
    background: rgba(255, 232, 245, 0.08);
  }
  .controls button:hover svg,
  .controls button:focus-visible svg {
    opacity: 1;
  }
  .controls button.close:hover {
    background: linear-gradient(180deg, #ff8d9d, #e4546d);
  }
  .controls button.close:active {
    background: #c9435a;
  }
  .controls button:focus-visible {
    outline: 1px solid var(--rose);
    outline-offset: -4px;
    border-radius: 0;
    background: rgba(255, 232, 245, 0.1);
  }
</style>
