<script lang="ts">
  import type { Health, QuotaGauge } from '$lib/model';
  import { describeGauge } from '$lib/gauge';
  import { percent } from '$lib/format';
  import Icon from './Icon.svelte';

  let { gauge, health, now, emptyText = 'Aucun quota reçu pour l’instant' }: { gauge: QuotaGauge | null; health: Health; now: number; emptyText?: string } = $props();

  const v = $derived(describeGauge(gauge, health, now));
</script>

<figure class="gauge {v.level}" class:stale={v.stale} class:empty={v.left === null} aria-label={v.aria}>
  <div class="head">
    <div class="id">
      {#if gauge}
        <strong>{v.length}</strong>
        <span class="cap mono">{gauge.bucket} · {gauge.window}</span>
      {:else}
        <strong>Aucune fenêtre</strong>
      {/if}
    </div>
    <div class="val">
      {#if v.left !== null}
        <span class="num">{percent(v.left)}<small>%</small></span>
        <span class="unit">{v.left === 0 ? 'épuisé' : 'restant'}</span>
      {:else}
        <span class="num dash">—</span>
        <span class="unit">sans mesure</span>
      {/if}
    </div>
  </div>

  <div class="track" aria-hidden="true">
    {#if v.left !== null}
      <div class="fill" style:--w="{v.left}%"></div>
    {/if}
  </div>

  <div class="foot">
    {#if gauge && v.reset}
      <span class="reset" class:past={v.reset.past}>{v.reset.text}</span>
      {#if v.reset.at}<span class="at">{v.reset.at}</span>{/if}
    {:else}
      <span class="reset">{emptyText}</span>
    {/if}
  </div>
  {#if v.staleNote}
    <p class="warn"><Icon name="warn" size={13} />{v.staleNote}</p>
  {/if}
  {#if gauge?.note}<p class="warn selectable"><Icon name="warn" size={13} />{gauge.note}</p>{/if}
</figure>

<style>
  .gauge {
    --a: var(--rose);
    --b: var(--berry);
    margin: 0;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 9px;
  }
  .gauge.low {
    --a: #f8c38e;
    --b: #e8708a;
  }
  .gauge.critical {
    --a: #ffb09a;
    --b: #ee4f6f;
  }
  .gauge.stale {
    --a: #cdb3a4;
    --b: #8d6f86;
  }

  .head {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 14px;
  }
  .id {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .id strong {
    font: 400 16px/1.25 var(--font-display);
    color: var(--text);
  }
  .cap {
    font-size: 11px;
    color: var(--text-3);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .val {
    display: flex;
    align-items: baseline;
    gap: 7px;
    flex: none;
  }
  .num {
    font: 300 30px/1 var(--font-display);
    letter-spacing: -0.035em;
    font-variant-numeric: tabular-nums;
  }
  .num small {
    font-size: 15px;
    font-weight: 400;
    margin-left: 1px;
    color: var(--text-2);
  }
  .num.dash {
    color: var(--text-3);
  }
  .critical .num {
    color: #ffc1c9;
  }
  .stale .num {
    color: var(--text-2);
  }
  .unit {
    font-size: 11.5px;
    letter-spacing: 0.04em;
    color: var(--text-3);
  }

  .track {
    position: relative;
    height: 6px;
    border-radius: 3px;
    background: rgba(255, 214, 235, 0.09);
    box-shadow: inset 0 0 0 1px rgba(255, 214, 235, 0.05);
  }
  .empty .track {
    background: none;
    box-shadow: none;
    border-top: 1.5px dashed rgba(255, 214, 235, 0.26);
    height: 0;
    margin-block: 3px;
    border-radius: 0;
  }
  .fill {
    position: absolute;
    inset: 0 auto 0 0;
    width: var(--w);
    min-width: 0;
    border-radius: 3px;
    background: linear-gradient(90deg, color-mix(in srgb, var(--b) 78%, #3a1b45), var(--b) 55%, var(--a));
    box-shadow:
      0 0 14px -2px color-mix(in srgb, var(--b) 60%, transparent),
      inset 0 1px 0 rgba(255, 255, 255, 0.28);
    transform-origin: left center;
    transition: width 0.9s var(--ease);
    animation: grow 1.1s var(--ease) both;
  }
  /* Extrémité lumineuse : on lit d’un coup d’œil où s’arrête le quota. */
  .fill::after {
    content: '';
    position: absolute;
    right: 0;
    top: -2px;
    bottom: -2px;
    width: 2px;
    border-radius: 1px;
    background: #fff;
    opacity: 0.85;
    box-shadow: 0 0 8px 1px color-mix(in srgb, var(--a) 80%, transparent);
  }
  .stale .fill {
    opacity: 0.6;
    box-shadow: none;
  }
  .stale .fill::after {
    opacity: 0.4;
    box-shadow: none;
  }

  .foot {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 10px;
    font-size: 12px;
    color: var(--text-2);
  }
  .reset.past {
    color: var(--warn);
  }
  .at {
    color: var(--text-3);
  }
  .warn {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--warn);
    font-size: 11.5px;
  }
  .warn :global(svg) {
    flex: none;
  }

  @keyframes grow {
    from {
      transform: scaleX(0);
      opacity: 0.4;
    }
  }
</style>
