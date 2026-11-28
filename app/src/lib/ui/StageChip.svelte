<script lang="ts">
  import type { Stage } from '$lib/sourceState';

  /** Pastille d’état précise d’une source : dit où ça bloque, sans confondre enregistrement et collecte. */
  let { stage }: { stage: Pick<Stage, 'tone' | 'label' | 'kind'> } = $props();
</script>

<span class="chip {stage.tone}" class:busy={stage.kind === 'reading'}><i aria-hidden="true"></i>{stage.label}</span>

<style>
  .chip {
    --c: var(--text-3);
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 3px 10px 3px 8px;
    border-radius: 999px;
    border: 1px solid color-mix(in srgb, var(--c) 34%, transparent);
    background: color-mix(in srgb, var(--c) 10%, transparent);
    font-size: 12px;
    font-weight: 600;
    line-height: 1.4;
    color: var(--c);
    white-space: nowrap;
  }
  i {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--c);
  }
  /* Tout va bien : l’indicateur se fait discret pour que les états à traiter ressortent. */
  .ok {
    --c: var(--ok);
    border-color: transparent;
    background: transparent;
  }
  .warn {
    --c: var(--warn);
  }
  .bad {
    --c: var(--bad);
  }
  .info {
    --c: var(--info);
  }
  .idle {
    border-color: var(--line);
    background: transparent;
  }
  .idle i {
    border: 1.5px dashed var(--c);
    background: none;
  }
  .busy i {
    animation: pulse 1.2s ease-in-out infinite;
  }
  @keyframes pulse {
    50% {
      opacity: 0.3;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .busy i {
      animation: none;
    }
  }
</style>
