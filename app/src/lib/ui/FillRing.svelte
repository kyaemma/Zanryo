<script lang="ts">
  import { Tween } from 'svelte/motion';
  import { cubicOut } from 'svelte/easing';
  import type { Health, QuotaGauge } from '$lib/model';
  import { describeGauge } from '$lib/gauge';
  import { tr } from '$lib/i18n.svelte';

  /**
   * Anneau compact d’une fenêtre de quota. `ghost` : lecture en cours, sans chiffre. `fill` : l’anneau
   * part de zéro et le chiffre monte jusqu’à la valeur, pour la toute première mesure d’une source.
   */
  let {
    gauge = null,
    health = 'fresh',
    now,
    size = 72,
    mode = 'still',
    caption = true,
  }: { gauge?: QuotaGauge | null; health?: Health; now: number; size?: number; mode?: 'still' | 'fill' | 'ghost'; caption?: boolean } = $props();

  const v = $derived(describeGauge(gauge, health, now));
  const stroke = $derived(size >= 60 ? 6 : 4);
  const r = $derived(size / 2 - stroke / 2 - 1);
  const c = $derived(2 * Math.PI * r);
  const reduced = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
  const shown = new Tween(0, { duration: reduced ? 0 : 1250, easing: cubicOut });
  $effect(() => {
    const target = v.left ?? 0;
    // Laisse l’anneau vide apparaître avant de le remplir.
    if (mode === 'fill') requestAnimationFrame(() => shown.set(target));
    else shown.set(target, { duration: 0 });
  });
</script>

<figure class="fill {v.level}" class:stale={v.stale} aria-label={mode === 'ghost' ? tr('Lecture en cours', 'Reading in progress') : v.aria}>
  <span class="ring" style:width="{size}px" style:height="{size}px">
    <svg width={size} height={size} viewBox="0 0 {size} {size}" aria-hidden="true">
      <circle class="track" cx={size / 2} cy={size / 2} {r} stroke-width={stroke} />
      {#if mode === 'ghost'}
        <circle class="ghost" cx={size / 2} cy={size / 2} {r} stroke-width={stroke} stroke-dasharray="{c * 0.18} {c}" />
      {:else if v.left !== null && shown.current > 0}
        <circle class="arc" cx={size / 2} cy={size / 2} {r} stroke-width={stroke} stroke-dasharray="{(shown.current / 100) * c} {c}" transform="rotate(-90 {size / 2} {size / 2})" />
      {/if}
    </svg>
    {#if mode !== 'ghost' && size >= 56}
      <span class="num">{v.left === null ? '—' : Math.round(shown.current)}<small>{v.left === null ? '' : '%'}</small></span>
    {/if}
  </span>
  {#if caption}
    <figcaption>
      {#if mode === 'ghost'}
        <span class="bone"></span><span class="bone short"></span>
      {:else}
        {#if size < 56}<b class="pct">{v.left === null ? '—' : `${Math.round(shown.current)} %`}</b>{/if}
        <strong>{v.length || tr('Fenêtre', 'Window')}</strong>
        {#if size >= 56 && v.reset}<span>{v.reset.text}</span>{/if}
      {/if}
    </figcaption>
  {/if}
</figure>

<style>
  .fill {
    --fill: var(--tone, var(--text-2));
    margin: 0;
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }
  .fill.low {
    --fill: var(--warn);
  }
  .fill.critical {
    --fill: var(--bad);
  }
  .fill.stale {
    --fill: var(--idle);
  }
  .ring {
    position: relative;
    flex: none;
    display: block;
  }
  svg {
    display: block;
  }
  .track {
    fill: none;
    stroke: var(--line);
  }
  .arc {
    fill: none;
    stroke: var(--fill);
    stroke-linecap: round;
  }
  .ghost {
    fill: none;
    stroke: var(--line-2);
    stroke-linecap: round;
    transform-origin: center;
    animation: turn 1.3s linear infinite;
  }
  @keyframes turn {
    to {
      transform: rotate(360deg);
    }
  }
  .num {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    font: 600 16px/1 var(--font-display);
    font-variant-numeric: tabular-nums;
    grid-auto-flow: column;
    align-content: center;
    justify-content: center;
  }
  .num small {
    font-size: 10px;
    color: var(--text-3);
    margin-left: 1px;
    align-self: start;
    margin-top: 2px;
  }
  figcaption {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    font-size: 12px;
    color: var(--text-3);
  }
  figcaption strong {
    font-size: 13px;
    font-weight: 600;
    color: var(--text-2);
    white-space: nowrap;
  }
  .pct {
    font: 600 13px/1.1 var(--font-display);
    color: var(--text);
    font-variant-numeric: tabular-nums;
  }
  .bone {
    display: block;
    width: 70px;
    height: 9px;
    border-radius: 4px;
    background: var(--surface-2);
  }
  .bone.short {
    width: 46px;
    height: 7px;
  }
  @media (prefers-reduced-motion: reduce) {
    .ghost {
      animation: none;
    }
  }
</style>
