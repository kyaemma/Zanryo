<script lang="ts">
  import type { SummaryLine } from '$lib/model';

  /** Unique indicateur global de fraîcheur : un rond (vert tout à jour, rouge à vérifier) et une phrase. */
  let { line }: { line: SummaryLine } = $props();
</script>

<span class="global">
  <i class="dot {line.tone}" aria-hidden="true"></i>
  <strong>{line.headline}</strong>
  {#each line.parts as part (part.health)}
    <span class="part {part.health}">{part.text}</span>
  {/each}
</span>

<style>
  .global {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 10px;
  }
  strong {
    color: var(--text);
    font-weight: 600;
  }
  .dot {
    align-self: center;
    flex: none;
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: var(--c);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--c) 18%, transparent);
  }
  .dot.ok {
    --c: var(--ok);
  }
  .dot.bad {
    --c: var(--bad);
  }
  .dot.none {
    --c: var(--idle);
    background: none;
    border: 1.5px solid var(--idle);
    box-shadow: none;
  }
  .part {
    color: var(--text-2);
  }
  .part::before {
    content: '·';
    margin-right: 10px;
    color: var(--text-3);
  }
  .part.stale {
    color: var(--warn);
  }
  .part.error {
    color: var(--bad);
  }
</style>
