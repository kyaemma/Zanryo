<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from './Icon.svelte';
  import Stepper from './Stepper.svelte';

  /**
   * Cadre commun des étapes de première configuration : progression, titre, corps, erreur lisible
   * et pied de page avec Retour à gauche, actions à droite. `plain` : le corps porte sa propre carte.
   */
  let {
    steps,
    current,
    title,
    lead,
    error = '',
    plain = false,
    stickyFooter = true,
    back,
    children,
    actions,
  }: {
    steps: string[];
    current: number;
    title: string;
    lead?: string;
    error?: string;
    plain?: boolean;
    stickyFooter?: boolean;
    back?: { label: string; run: () => void; disabled?: boolean };
    children: Snippet;
    actions?: Snippet;
  } = $props();
</script>

<section class="frame" aria-labelledby="ob-title">
  <Stepper {steps} {current} />

  <div class="head">
    <h1 id="ob-title">{title}</h1>
    {#if lead}<p class="muted">{lead}</p>{/if}
  </div>

  <div class={plain ? 'plain' : 'panel body stack'}>
    {@render children()}
  </div>

  {#if error}
    <p class="callout bad selectable" role="alert">
      <Icon name="warn" size={16} />
      <span>{error}</span>
    </p>
  {/if}

  <footer class:sticky={stickyFooter}>
    {#if back}
      <button class="btn quiet back" type="button" disabled={back.disabled} onclick={back.run}>
        <Icon name="chevron" size={14} />{back.label}
      </button>
    {:else}
      <span></span>
    {/if}
    <div class="row">{@render actions?.()}</div>
  </footer>
</section>

<style>
  .frame {
    width: min(560px, 100%);
    display: flex;
    flex-direction: column;
    gap: 20px;
  }
  .head {
    display: flex;
    flex-direction: column;
    gap: 8px;
    text-align: center;
  }
  .head h1 {
    font-size: 25px;
  }
  .head p {
    max-width: 48ch;
    margin-inline: auto;
  }
  .body {
    padding: 22px 24px;
    gap: 18px;
  }
  .plain {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  /* Les actions restent atteignables quand la fenêtre est basse : le pied suit le bas de la zone. */
  footer {
    z-index: 1;
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px 12px;
    padding-block: 10px;
  }
  footer.sticky { position: sticky; bottom: 0; }
  footer .row {
    flex-wrap: wrap;
    justify-content: flex-end;
  }
  .back :global(svg) {
    transform: rotate(180deg);
  }
  @media (max-height: 680px) {
    .frame {
      gap: 14px;
    }
    .head {
      gap: 4px;
    }
    .head h1 {
      font-size: 21px;
    }
    .body {
      padding: 16px 18px;
      gap: 14px;
    }
  }
</style>
