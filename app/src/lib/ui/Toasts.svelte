<script lang="ts">
  import { fly } from 'svelte/transition';
  import { app } from '$lib/store.svelte';
  import { dur } from '$lib/motion';
  import Icon from './Icon.svelte';
</script>

<div class="toasts">
  {#each app.toasts as toast (toast.id)}
    <div
      class="toast {toast.kind}"
      role={toast.kind === 'bad' ? 'alert' : 'status'}
      in:fly={{ y: 14, duration: dur(260) }}
      out:fly={{ x: 24, duration: dur(180) }}
    >
      <Icon name={toast.kind === 'bad' ? 'warn' : 'check'} size={17} />
      <p class="selectable">{toast.text}</p>
      <button type="button" aria-label="Masquer ce message" onclick={() => app.dismiss(toast.id)}><Icon name="close" size={14} /></button>
    </div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    z-index: 50;
    right: 22px;
    bottom: 20px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    width: min(400px, calc(100vw - 44px));
    pointer-events: none;
  }
  .toast {
    pointer-events: auto;
    display: flex;
    gap: 11px;
    align-items: flex-start;
    padding: 12px 12px 12px 14px;
    border-radius: var(--radius);
    font-size: 13px;
    background: rgba(36, 16, 46, 0.9);
    border: 1px solid var(--edge-hi);
    backdrop-filter: blur(24px);
    -webkit-backdrop-filter: blur(24px);
    box-shadow: 0 18px 40px -16px rgba(0, 0, 0, 0.8);
  }
  .toast :global(svg) {
    flex: none;
    margin-top: 1px;
  }
  .toast.ok :global(svg:first-child) {
    color: var(--ok);
  }
  .toast.bad {
    border-color: rgba(255, 132, 152, 0.5);
  }
  .toast.bad :global(svg:first-child) {
    color: var(--bad);
  }
  p {
    flex: 1;
    color: var(--text);
  }
  button {
    appearance: none;
    border: 0;
    background: none;
    color: var(--text-3);
    cursor: pointer;
    padding: 2px;
  }
  button:hover {
    color: var(--text);
  }
</style>
