<script lang="ts">
  import type { Health, QuotaGauge } from '$lib/model';
  import { bucketName, describeGauge } from '$lib/gauge';
  import { percent } from '$lib/format';
  import { tr } from '$lib/i18n.svelte';
  import Icon from './Icon.svelte';

  let { gauge, health, now, emptyText, detail = false }: { gauge: QuotaGauge | null; health: Health; now: number; emptyText?: string; detail?: boolean } = $props();

  const v = $derived(describeGauge(gauge, health, now));
</script>

<figure class="gauge {v.level}" class:stale={v.stale} class:empty={v.left === null} aria-label={v.aria}>
  <div class="head">
    <div class="id">
      {#if gauge}
        <strong>{v.length}</strong>
        {#if detail}{@const name = bucketName(gauge.provider, gauge.bucket)}<span class="cap" class:mono={name === gauge.bucket}>{name}</span>{/if}
      {:else}
        <strong>{tr('Aucune fenêtre', 'No window')}</strong>
      {/if}
    </div>
    <div class="val">
      {#if v.left !== null}
        <span class="num">{percent(v.left)}<small>%</small></span>
        <span class="unit">{gauge?.used === 100 && !v.stale ? tr('épuisé', 'used up') : v.stale ? tr('dernier restant', 'last known left') : tr('restant', 'left')}</span>
      {:else}
        <span class="num dash">—</span>
        <span class="unit">{tr('sans mesure', 'not measured')}</span>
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
      <span class="reset">{emptyText ?? tr('Aucun quota reçu pour l’instant', 'No quota received yet')}</span>
    {/if}
  </div>
  {#if v.staleNote}
    <p class="warn"><Icon name="warn" size={13} />{v.staleNote}</p>
  {/if}
  {#if gauge?.note}<p class="warn selectable"><Icon name="warn" size={13} />{gauge.note}</p>{/if}
</figure>

<style>
  /*
   * Remplissage : la teinte du fournisseur (--tone, posée par la carte) tant qu’il reste de la marge,
   * puis les couleurs d’état. Bas : ambre. Critique : rouge. Périmé ou désactivé : gris, atténué.
   */
  .gauge {
    --fill: var(--tone, var(--text-2));
    margin: 0;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 7px;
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
    font: 600 14.5px/1.25 var(--font-display);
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
    font: 600 30px/1 var(--font-display);
    letter-spacing: -0.03em;
    font-variant-numeric: tabular-nums;
  }
  .num small {
    font-size: 15px;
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
    font-size: 11.5px;
    letter-spacing: 0.04em;
    color: var(--text-3);
  }

  .track {
    position: relative;
    height: 8px;
    border-radius: 2px;
    background: var(--field);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .empty .track {
    background: none;
    box-shadow: none;
    border-top: 1.5px dashed var(--line-2);
    height: 0;
    margin-block: 4px;
    border-radius: 0;
  }
  .fill {
    position: absolute;
    inset: 1px auto 1px 1px;
    width: calc(var(--w) - 2px);
    max-width: calc(100% - 2px);
    border-radius: 1px;
    background: var(--fill);
    transform-origin: left center;
    transition: width 0.5s var(--ease);
    animation: grow 0.6s var(--ease) both;
  }
  .stale .fill {
    opacity: 0.55;
  }

  .foot {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 10px;
    font-size: 12.5px;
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
    }
  }
</style>
