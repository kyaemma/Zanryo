<script lang="ts">
  import type { Health, QuotaGauge } from '$lib/model';
  import { describeGauge } from '$lib/gauge';
  import { percent } from '$lib/format';
  import Icon from './Icon.svelte';

  let { gauge, health, now, emptyText = 'Aucun quota reçu pour l’instant' }: { gauge: QuotaGauge | null; health: Health; now: number; emptyText?: string } = $props();

  const R = 45;
  const C = 2 * Math.PI * R;
  const id = $props.id();

  const v = $derived(describeGauge(gauge, health, now));
</script>

<figure class="gauge {v.level}" class:stale={v.stale} class:empty={v.left === null} aria-label={v.aria}>
  <div class="ring">
    <svg viewBox="0 0 108 108" aria-hidden="true">
      <defs>
        <linearGradient {id} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stop-color="var(--a)" />
          <stop offset="1" stop-color="var(--b)" />
        </linearGradient>
      </defs>
      <circle class="track" cx="54" cy="54" r={R} />
      {#if v.left !== null && v.left > 0}
        <circle class="arc" cx="54" cy="54" r={R} stroke="url(#{id})" stroke-dasharray="{(v.left / 100) * C} {C}" transform="rotate(-90 54 54)" />
      {/if}
    </svg>
    <div class="center">
      {#if v.left !== null}
        <span class="num">{percent(v.left)}<small>%</small></span>
        <span class="unit">{v.left === 0 ? 'épuisé' : 'restant'}</span>
      {:else}
        <span class="num dash">—</span>
        <span class="unit">sans mesure</span>
      {/if}
    </div>
    {#if v.stale}
      <span class="badge" title="Mesure périmée : la valeur affichée est la dernière connue"><Icon name="warn" size={13} /></span>
    {/if}
  </div>

  <figcaption>
    {#if gauge}
      <strong>{v.length}</strong>
      <span class="cap mono">{gauge.bucket} · {gauge.window}</span>
      <span class="reset" class:past={v.reset?.past}>{v.reset?.text}</span>
      {#if v.reset?.at}<span class="at">{v.reset.at}</span>{/if}
      {#if v.staleNote}<span class="warn">{v.staleNote}</span>{/if}
      {#if gauge.note}<span class="warn selectable">{gauge.note}</span>{/if}
    {:else}
      <strong>Aucune fenêtre</strong>
      <span class="reset">{emptyText}</span>
    {/if}
  </figcaption>
</figure>

<style>
  /* Mêmes teintes que les barres : celles du fournisseur, sauf niveaux d’alerte et mesure périmée. */
  .gauge {
    --a: var(--pa, var(--rose));
    --b: var(--pb, var(--berry));
    margin: 0;
    width: 282px;
    display: flex;
    align-items: center;
    gap: 18px;
  }
  .gauge.low {
    --a: var(--low-a, #f8c38e);
    --b: var(--low-b, #e8708a);
  }
  .gauge.critical {
    --a: var(--crit-a, #ffb09a);
    --b: var(--crit-b, #ee4f6f);
  }
  .gauge.stale {
    --a: var(--stale-a, #cdb3a4);
    --b: var(--stale-b, #8d6f86);
  }
  .ring {
    position: relative;
    flex: none;
    width: 104px;
    height: 104px;
  }
  svg {
    width: 100%;
    height: 100%;
    overflow: visible;
  }
  circle {
    fill: none;
    stroke-width: 7;
  }
  .track {
    stroke: var(--track, rgba(255, 214, 235, 0.09));
  }
  .empty .track {
    stroke: var(--track-dash, rgba(255, 214, 235, 0.22));
    stroke-dasharray: 2 7;
    stroke-linecap: round;
  }
  .arc {
    stroke-linecap: round;
    filter: drop-shadow(0 0 7px color-mix(in srgb, var(--b) 55%, transparent));
    animation: sweep 1s var(--ease) both;
  }
  .stale .arc {
    opacity: 0.6;
    filter: none;
  }
  .center {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 1px;
  }
  .num {
    font: 300 26px/1 var(--font-display);
    letter-spacing: -0.03em;
    font-variant-numeric: tabular-nums;
  }
  .num small {
    font-size: 14px;
    font-weight: 400;
    margin-left: 1px;
    color: var(--text-2);
  }
  .num.dash {
    color: var(--text-3);
  }
  .critical .num {
    color: var(--crit-num, #ffc1c9);
  }
  .stale .num {
    color: var(--text-2);
  }
  .unit {
    font-size: 11px;
    letter-spacing: 0.06em;
    color: var(--text-3);
  }
  .badge {
    position: absolute;
    top: 2px;
    right: 2px;
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    color: var(--warn);
    background: var(--chip, rgba(26, 10, 32, 0.92));
    border: 1px solid color-mix(in srgb, var(--warn) 45%, transparent);
  }
  figcaption {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    font-size: 12px;
    color: var(--text-2);
  }
  figcaption strong {
    font-size: 17px;
    font-weight: 400;
    font-family: var(--font-display);
    color: var(--text);
  }
  .cap {
    color: var(--text-3);
    font-size: 11px;
  }
  .reset {
    margin-top: 4px;
  }
  .reset.past {
    color: var(--warn);
  }
  .at {
    color: var(--text-3);
    font-size: 11.5px;
  }
  .warn {
    margin-top: 4px;
    color: var(--warn);
    font-size: 11.5px;
  }
  @keyframes sweep {
    from {
      stroke-dasharray: 0 400;
    }
  }
</style>
