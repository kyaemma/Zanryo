<script lang="ts">
  import type { Snippet } from 'svelte';
  import Dialog from './Dialog.svelte';
  import { tr } from '$lib/i18n.svelte';

  let {
    open = $bindable(false),
    title,
    confirmLabel,
    danger = false,
    busy = false,
    onconfirm,
    children,
  }: {
    open?: boolean;
    title: string;
    confirmLabel: string;
    danger?: boolean;
    busy?: boolean;
    onconfirm: () => unknown;
    children: Snippet;
  } = $props();
</script>

<Dialog bind:open {title}>
  <div class="stack body">{@render children()}</div>
  <div class="row actions">
    <button class="btn" type="button" onclick={() => (open = false)}>{tr('Annuler', 'Cancel')}</button>
    <button
      class="btn"
      class:primary={!danger}
      class:danger
      class:solid={danger}
      type="button"
      disabled={busy}
      onclick={async () => {
        await onconfirm();
        open = false;
      }}
    >
      {confirmLabel}
    </button>
  </div>
</Dialog>

<style>
  .body {
    gap: 10px;
    font-size: 13.5px;
    color: var(--text-2);
  }
  .actions {
    justify-content: flex-end;
    padding-top: 4px;
  }
</style>
