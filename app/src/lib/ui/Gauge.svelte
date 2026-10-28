<script lang="ts">
  import type { Health, QuotaGauge } from '$lib/model';
  import { ago, clock, percent, span, windowLength } from '$lib/format';
  import Icon from './Icon.svelte';

  let { gauge, health, now, emptyText = 'Aucun quota reçu pour l’instant' }: { gauge: QuotaGauge | null; health: Health; now: number; emptyText?: string } = $props();

  const R = 45;
  const C = 2 * Math.PI * R;
  const id = $props.id();

  const used = $derived(gauge ? Math.min(100, Math.max(0, gauge.used)) : null);
  const stale = $derived(gauge !== null && (gauge.stale || health === 'stale' || health === 'disabled'));
  const level = $derived(used === null ? 'none' : used >= 90 ? 'high' : used >= 70 ? 'mid' : 'low');
  const reset = $derived.by(() => {
    if (!gauge) return null;
    if (!gauge.resetsAt) return { text: 'Réinitialisation inconnue', past: false, at: null };
    const delta = Date.parse(gauge.resetsAt) - now;
    if (delta <= 0) return { text: `Réinitialisée ${ago(gauge.resetsAt, now)}`, past: true, at: null };
    return { text: `Réinitialisation dans ${span(delta)}`, past: false, at: clock(gauge.resetsAt) };
  });
  const aria = $derived(
    gauge === null
      ? 'Aucune mesure disponible'
      : `Fenêtre de ${windowLength(gauge.minutes)} : ${percent(gauge.used)} % utilisé${stale ? ', mesure périmée' : ''}`,
  );
</script>

<figure class="gauge {level}" class:stale class:empty={gauge === null} aria-label={aria}>
  <div class="ring">
    <svg viewBox="0 0 108 108" aria-hidden="true">
      <defs>
        <linearGradient {id} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stop-color="var(--a)" />
          <stop offset="1" stop-color="var(--b)" />
        </linearGradient>
      </defs>
      <circle class="track" cx="54" cy="54" r={R} />
      {#if used !== null}
        <circle class="arc" cx="54" cy="54" r={R} stroke="url(#{id})" stroke-dasharray="{(used / 100) * C} {C}" transform="rotate(-90 54 54)" />
      {/if}
    </svg>
    <div class="center">
      {#if used !== null}
        <span class="num">{percent(gauge!.used)}<small>%</small></span>
        <span class="unit">utilisé</span>
      {:else}
        <span class="num dash">—</span>
        <span class="unit">sans mesure</span>
      {/if}
    </div>
    {#if stale}
      <span class="badge" title="Mesure périmée : la valeur affichée est la dernière connue"><Icon name="warn" size={13} /></span>
    {/if}
  </div>

  <figcaption>
    {#if gauge}
      <strong>{windowLength(gauge.minutes)}</strong>
      <span class="cap mono">{gauge.bucket} · {gauge.window}</span>
      <span class="reset" class:past={reset?.past}>{reset?.text}</span>
      {#if reset?.at}<span class="at">{reset.at}</span>{/if}
      {#if stale}<span class="warn">{health === 'disabled' ? 'Désactivée · ' : 'Périmée · '}mesurée {ago(gauge.collectedAt, now)}</span>{/if}
      {#if gauge.note}<span class="warn selectable">{gauge.note}</span>{/if}
    {:else}
      <strong>Aucune fenêtre</strong>
      <span class="reset">{emptyText}</span>
    {/if}
  </figcaption>
</figure>

<style>
  .gauge {
    --a: var(--rose);
    --b: var(--berry);
    margin: 0;
    width: 282px;
    display: flex;
    align-items: center;
    gap: 18px;
  }
  .gauge.mid {
    --a: #f8c38e;
    --b: #e8708a;
  }
  .gauge.high {
    --a: #ffb09a;
    --b: #ee4f6f;
  }
  .gauge.stale {
    --a: #cdb3a4;
    --b: #8d6f86;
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
    stroke: rgba(255, 214, 235, 0.09);
  }
  .empty .track {
    stroke: rgba(255, 214, 235, 0.22);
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
    background: rgba(26, 10, 32, 0.92);
    border: 1px solid rgba(244, 189, 110, 0.4);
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
