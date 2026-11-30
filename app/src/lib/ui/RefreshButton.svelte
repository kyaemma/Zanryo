<script lang="ts">
  import Icon from './Icon.svelte';
  import { tr } from '$lib/i18n.svelte';

  /**
   * Bouton d’actualisation : le chargement est réel (`busy` suit l’appel natif) et le résultat reste
   * lisible un instant (`flash`). `hint` précise la portée de l’action ; il est aussi lu par les
   * technologies d’assistance.
   */
  let {
    label,
    busyLabel,
    doneLabel,
    busy = false,
    flash,
    disabled = false,
    quiet = false,
    small = false,
    hint,
    onclick,
  }: {
    label: string;
    busyLabel: string;
    doneLabel?: string;
    busy?: boolean;
    flash?: 'ok' | 'bad';
    disabled?: boolean;
    quiet?: boolean;
    small?: boolean;
    hint?: string;
    onclick: () => void;
  } = $props();

  const hintId = $props.id();
  const showDone = $derived(!busy && flash === 'ok');
  const showFailed = $derived(!busy && flash === 'bad');
  const doneText = $derived(doneLabel ?? tr('Terminé', 'Done'));
  const status = $derived(busy ? busyLabel : showDone ? doneText : showFailed ? tr('Échec de l’actualisation', 'Refresh failed') : '');
</script>

<button
  class="btn refresh"
  class:quiet
  class:small
  class:ok={showDone}
  class:bad={showFailed}
  type="button"
  disabled={disabled || busy}
  aria-busy={busy}
  aria-describedby={hint ? hintId : undefined}
  title={hint}
  {onclick}
>
  <span class="ico" class:spin={busy}>
    <Icon name={showDone ? 'check' : showFailed ? 'warn' : 'refresh'} size={small ? 14 : 15} />
  </span>
  {busy ? busyLabel : showDone ? doneText : showFailed ? tr('Échec', 'Failed') : label}
</button>
{#if hint}<span id={hintId} class="sr">{hint}</span>{/if}
<span class="sr" role="status" aria-live="polite">{status}</span>

<style>
  .refresh {
    min-width: 0;
  }
  /* Le résultat reprend les couleurs d’état de Zanryo, jamais l’accent. */
  .refresh.ok {
    color: var(--ok);
    border-color: color-mix(in srgb, var(--ok) 40%, var(--line-2));
  }
  .refresh.bad {
    color: var(--bad);
    border-color: color-mix(in srgb, var(--bad) 45%, var(--line-2));
  }
  .refresh.quiet.ok,
  .refresh.quiet.bad {
    border-color: transparent;
  }
  /* Une occupation n’est pas un état grisé : le bouton reste lisible et le texte dit ce qui se passe. */
  .refresh:disabled[aria-busy='true'] {
    opacity: 1;
    cursor: progress;
    color: var(--text-2);
  }
  .ico {
    display: inline-flex;
  }
  .ico.spin {
    animation: spin 1.1s linear infinite;
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
