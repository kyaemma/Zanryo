<script lang="ts">
  import { healthHint, healthLabel, type Health } from '$lib/model';

  let { health }: { health: Health } = $props();
</script>

<span class="chip {health}" title={healthHint[health]}><i aria-hidden="true"></i>{healthLabel[health]}</span>

<style>
  /* Pastille d’état : vert à jour, ambre données anciennes, rouge en échec, gris en attente ou désactivé. */
  .chip {
    --c: var(--idle);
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
  /* Tout va bien : l'indicateur se fait discret pour que les états à traiter ressortent. */
  .fresh {
    --c: var(--ok);
    border-color: transparent;
    background: transparent;
  }
  .stale {
    --c: var(--warn);
  }
  .error {
    --c: var(--bad);
  }
  .missing,
  .disabled {
    --c: var(--text-3);
    border-color: var(--line);
    background: transparent;
  }
  .missing i {
    border: 1.5px dashed var(--c);
    background: none;
  }
  .disabled i {
    background: var(--idle);
  }
</style>
