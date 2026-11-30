<script lang="ts">
  import type { Snippet } from 'svelte';
  import { tr } from '$lib/i18n.svelte';

  let {
    open = $bindable(false),
    title,
    wide = false,
    children,
    onclose,
  }: { open?: boolean; title: string; wide?: boolean; children: Snippet; onclose?: () => void } = $props();

  let el = $state<HTMLDialogElement>();
  const titleId = $props.id();

  $effect(() => {
    if (!el) return;
    if (open && !el.open) el.showModal();
    else if (!open && el.open) el.close();
  });

  function closed() {
    open = false;
    onclose?.();
  }
</script>

<dialog
  bind:this={el}
  class:wide
  aria-labelledby={titleId}
  autofocus
  onclose={closed}
  onclick={(e) => {
    if (e.target === el) el?.close();
  }}
>
  {#if open}
    <div class="sheet">
      <header>
        <h2 id={titleId}>{title}</h2>
        <button class="x" type="button" aria-label={tr('Fermer', 'Close')} onclick={() => el?.close()}>
          <svg width="14" height="14" viewBox="0 0 14 14" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" aria-hidden="true"><path d="M2 2l10 10M12 2L2 12" /></svg>
        </button>
      </header>
      {@render children()}
    </div>
  {/if}
</dialog>

<style>
  dialog {
    padding: 0;
    border: 1px solid var(--line-2);
    border-radius: 10px;
    color: var(--text);
    width: min(480px, calc(100vw - 40px));
    max-height: calc(100vh - 56px);
    background: var(--surface);
    box-shadow: 0 24px 60px -12px rgba(0, 0, 0, 0.8);
    overflow: auto;
  }
  dialog.wide {
    width: min(620px, calc(100vw - 40px));
  }
  dialog[open] {
    animation: rise 0.18s var(--ease);
  }
  dialog::backdrop {
    background: rgba(5, 5, 8, 0.7);
    animation: dim 0.18s ease;
  }
  .sheet {
    padding: 22px 24px 24px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  h2 {
    font: 600 18px/1.25 var(--font-display);
    letter-spacing: -0.01em;
  }
  .x {
    appearance: none;
    border: 0;
    background: none;
    color: var(--text-2);
    padding: 8px;
    margin: -8px;
    border-radius: var(--radius-sm);
    cursor: pointer;
    transition: color 0.14s;
  }
  .x:hover {
    color: var(--text);
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
  }
  @keyframes dim {
    from {
      opacity: 0;
    }
  }
</style>
