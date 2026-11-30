<script lang="ts">
  import { app } from '$lib/store.svelte';
  import Icon from './Icon.svelte';
  import { tr } from '$lib/i18n.svelte';

  /** Code d’appareil en grand, copiable d’un clic. Le retour « Copié » ne déplace rien autour. */
  let { code }: { code: string } = $props();
  let copied = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;

  async function copy() {
    try {
      await navigator.clipboard.writeText(code);
    } catch {
      // Presse-papiers asynchrone refusé : copie classique par une zone de texte invisible.
      const area = document.createElement('textarea');
      area.value = code;
      area.style.position = 'fixed';
      area.style.opacity = '0';
      document.body.append(area);
      area.select();
      const ok = document.execCommand('copy');
      area.remove();
      if (!ok)
        return app.fail(tr('Copie impossible : sélectionnez le code pour le copier.', 'Copy failed: select the code to copy it.'));
    }
    copied = true;
    clearTimeout(timer);
    timer = setTimeout(() => (copied = false), 1600);
  }
  $effect(() => () => clearTimeout(timer));
</script>

<div class="code" class:copied>
  <b class="mono selectable" aria-label={`Code ${code.split('').join(' ')}`}>{code}</b>
  <button class="btn small copy" type="button" onclick={copy} aria-label={tr(`Copier le code ${code}`, `Copy code ${code}`)}>
    <span class="swap" aria-hidden="true">
      <span class="face" class:out={copied}><Icon name="copy" size={14} />{tr('Copier', 'Copy')}</span>
      <span class="face ok" class:out={!copied}><Icon name="check" size={14} />{tr('Copié', 'Copied')}</span>
    </span>
  </button>
  <span class="sr" role="status">{copied ? tr('Code copié', 'Code copied') : ''}</span>
</div>

<style>
  .code {
    display: inline-flex;
    align-items: center;
    gap: 14px;
    padding: 7px 7px 7px 18px;
    border: 1px solid var(--line-2);
    border-radius: var(--radius);
    background: var(--field);
    transition: border-color 0.2s;
    max-width: 100%;
  }
  .code.copied {
    border-color: color-mix(in srgb, var(--ok) 55%, var(--line-2));
  }
  b {
    font: 600 24px/1 var(--font-mono);
    letter-spacing: 0.14em;
    white-space: nowrap;
  }
  /* Les deux libellés occupent la même case : le bouton garde sa largeur. */
  .swap {
    display: grid;
  }
  .face {
    grid-area: 1 / 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 7px;
    transition:
      opacity 0.16s,
      transform 0.2s var(--ease);
  }
  .face.out {
    opacity: 0;
    transform: translateY(4px);
  }
  .face.ok {
    color: var(--ok);
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
</style>
