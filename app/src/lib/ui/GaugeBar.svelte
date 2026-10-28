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
  /*
   * Teinte de la barre : celle du fournisseur (--p0/--pb/--pa/--pc, posées par la carte), sinon le
   * dégradé rose de Zanryo. Les niveaux bas, critique et périmé gardent leurs couleurs d’alerte, que
   * la carte peut adapter à son fond (--low-a, --crit-a…).
   */
  .gauge {
    --f0: var(--p0, #b53972);
    --b: var(--pb, var(--berry));
    --a: var(--pa, var(--rose));
    --cap: var(--pc, #fff);
    margin: 0;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 7px;
  }
  .gauge.low {
    --f0: color-mix(in srgb, var(--b) 78%, #3a1b45);
    --a: var(--low-a, #f8c38e);
    --b: var(--low-b, #e8708a);
    --cap: var(--cap-alert, #fff);
  }
  .gauge.critical {
    --f0: color-mix(in srgb, var(--b) 78%, #3a1b45);
    --a: var(--crit-a, #ffb09a);
    --b: var(--crit-b, #ee4f6f);
    --cap: var(--cap-alert, #fff);
  }
  .gauge.stale {
    --f0: color-mix(in srgb, var(--b) 78%, #3a1b45);
    --a: var(--stale-a, #cdb3a4);
    --b: var(--stale-b, #8d6f86);
    --cap: var(--cap-alert, #fff);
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
    font: 400 15px/1.25 var(--font-display);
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
    font: 300 27px/1 var(--font-display);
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
    color: var(--crit-num, #ffc1c9);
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
    background: var(--track, rgba(255, 214, 235, 0.09));
    box-shadow: inset 0 0 0 1px var(--track-edge, rgba(255, 214, 235, 0.05));
  }
  .empty .track {
    background: none;
    box-shadow: none;
    border-top: 1.5px dashed var(--track-dash, rgba(255, 214, 235, 0.26));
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
    background: linear-gradient(90deg, var(--f0), var(--b) 55%, var(--a));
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
    background: var(--cap);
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

  /*
   * Carte large : chaque jauge devient une ligne. À gauche la fenêtre, au milieu la barre et sa
   * réinitialisation, à droite le pourcentage restant ; les colonnes s’alignent d’une ligne à l’autre.
   */
  @container card (min-width: 560px) {
    .gauge {
      display: grid;
      grid-template-columns: minmax(120px, 190px) minmax(0, 1fr) 132px;
      column-gap: 22px;
      row-gap: 5px;
      align-items: center;
    }
    .head {
      display: contents;
    }
    .id {
      grid-column: 1;
      grid-row: 1 / span 2;
      align-self: start;
    }
    .track {
      grid-column: 2;
      grid-row: 1;
    }
    .val {
      grid-column: 3;
      grid-row: 1;
      justify-self: end;
    }
    .foot {
      grid-column: 2 / -1;
      grid-row: 2;
    }
    .warn {
      grid-column: 2 / -1;
    }
  }

  @keyframes grow {
    from {
      transform: scaleX(0);
      opacity: 0.4;
    }
  }
</style>
