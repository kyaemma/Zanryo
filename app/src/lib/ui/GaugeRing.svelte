<script lang="ts">
  import type { Health, QuotaGauge } from '$lib/model';
  import { bucketName, describeGauge } from '$lib/gauge';
  import { tr } from '$lib/i18n.svelte';
  import { percent } from '$lib/format';
  import Icon from './Icon.svelte';

  let { gauge, health, now, emptyText, detail = false }: { gauge: QuotaGauge | null; health: Health; now: number; emptyText?: string; detail?: boolean } = $props();

  const R = 45;
  const C = 2 * Math.PI * R;

  const v = $derived(describeGauge(gauge, health, now));
</script>

<figure class="gauge {v.level}" class:stale={v.stale} class:empty={v.left === null} aria-label={v.aria}>
  <div class="ring">
    <svg viewBox="0 0 108 108" aria-hidden="true">
      <circle class="track" cx="54" cy="54" r={R} />
      {#if v.left !== null}<circle class="inner" cx="54" cy="54" r={R - 9} />{/if}
      {#if v.left !== null && v.left > 0}
        <circle class="arc" cx="54" cy="54" r={R} stroke-dasharray="{(v.left / 100) * C} {C}" transform="rotate(-90 54 54)" />
      {/if}
    </svg>
    <div class="center">
      {#if v.left !== null}
        <span class="num">{percent(v.left)}<small>%</small></span>
        <span class="unit">{gauge?.used === 100 && !v.stale ? tr('épuisé', 'used up') : v.stale ? tr('dernier restant', 'last known left') : tr('restant', 'left')}</span>
      {:else}
        <span class="num dash">—</span>
        <span class="unit">{tr('sans mesure', 'not measured')}</span>
      {/if}
    </div>
    {#if v.stale}
      <span class="badge" title={tr('Données anciennes : la valeur affichée est la dernière connue', 'Stale data: the value shown is the last known one')}><Icon name="warn" size={13} /></span>
    {/if}
  </div>

  <figcaption>
    {#if gauge}
      <strong>{v.length}</strong>
      {#if detail}{@const name = bucketName(gauge.provider, gauge.bucket)}<span class="cap" class:mono={name === gauge.bucket}>{name}</span>{/if}
      <span class="reset" class:past={v.reset?.past}>{v.reset?.text}</span>
      {#if v.reset?.at}<span class="at">{v.reset.at}</span>{/if}
      {#if v.staleNote}<span class="warn">{v.staleNote}</span>{/if}
      {#if gauge.note}<span class="warn selectable">{gauge.note}</span>{/if}
    {:else}
      <strong>{tr('Aucune fenêtre', 'No window')}</strong>
      <span class="reset">{emptyText ?? tr('Aucun quota reçu pour l’instant', 'No quota received yet')}</span>
    {/if}
  </figcaption>
</figure>

<style>
  /* Mêmes teintes que les barres : celles du fournisseur, puis les couleurs d’état. */
  /* Occupe toute sa colonne : filet à gauche (rogné en début de ligne par la grille), anneau puis légende. */
  .gauge {
    --fill: var(--tone, var(--text-2));
    margin: 0;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 20px;
    padding: 2px 20px 2px 24px;
    border-left: 1px solid var(--line);
  }
  .gauge.low {
    --fill: var(--warn);
  }
  .gauge.critical {
    --fill: var(--bad);
  }
  .gauge.stale {
    --fill: var(--idle);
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
    stroke-width: 6;
  }
  .track {
    stroke: var(--field);
  }
  /* Repère fin à l’intérieur de l’anneau : donne du relief sans effet lumineux. */
  .inner {
    stroke: var(--line);
    stroke-width: 1;
  }
  .empty .track {
    stroke: var(--line-2);
    stroke-dasharray: 2 7;
    stroke-linecap: round;
  }
  .arc {
    stroke: var(--fill);
    stroke-linecap: round;
    animation: sweep 0.7s var(--ease) both;
  }
  .stale .arc {
    opacity: 0.55;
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
    font: 600 26px/1 var(--font-display);
    letter-spacing: -0.03em;
    font-variant-numeric: tabular-nums;
  }
  .num small {
    font-size: 14px;
    font-weight: 500;
    margin-left: 1px;
    color: var(--text-2);
  }
  .num.dash {
    color: var(--text-3);
    font-weight: 400;
  }
  .low .num {
    color: var(--warn);
  }
  .critical .num {
    color: var(--bad);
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
    background: var(--surface);
    border: 1px solid color-mix(in srgb, var(--warn) 45%, transparent);
  }
  figcaption {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    font-size: 12.5px;
    color: var(--text-2);
  }
  figcaption strong {
    font: 600 17px/1.2 var(--font-display);
    letter-spacing: -0.01em;
    color: var(--text);
    padding-bottom: 6px;
    margin-bottom: 2px;
    border-bottom: 1px solid var(--line);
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
