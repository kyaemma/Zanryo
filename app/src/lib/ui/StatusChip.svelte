<script lang="ts">
  import { healthLabel, type Health } from '$lib/model';

  let { health }: { health: Health } = $props();
</script>

<span class="chip {health}"><i aria-hidden="true"></i>{healthLabel[health]}</span>

<style>
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-2);
    white-space: nowrap;
  }
  i {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--c);
    box-shadow: 0 0 9px color-mix(in srgb, var(--c) 70%, transparent);
  }
  .fresh {
    --c: var(--ok);
    color: var(--ok);
  }
  .stale {
    --c: var(--warn);
    color: var(--warn);
  }
  .error {
    --c: var(--bad);
    color: var(--bad);
  }
  .missing {
    --c: transparent;
  }
  .missing i {
    border: 1.5px dashed var(--text-3);
    box-shadow: none;
    background: none;
  }
  .disabled {
    --c: var(--text-3);
    color: var(--text-3);
  }
  .disabled i {
    box-shadow: none;
  }
</style>
