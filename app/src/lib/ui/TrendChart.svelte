<script lang="ts">
  import { clock, percent } from '$lib/format';
  import { remaining } from '$lib/gauge';
  import { tr } from '$lib/i18n.svelte';
  import { nearestIndex, niceTicks, tickLabel, valueOf, type Gap, type ResetMark, type SeriesPoint } from '$lib/stats';

  /**
   * Courbe d’une seule fenêtre de quota : uniquement les mesures relevées, reliées entre elles sauf à
   * travers un trou de collecte. L’échelle va toujours de 0 à 100 % pour ne rien exagérer.
   */
  let {
    points,
    domain,
    metric,
    gaps,
    resets,
    tone,
    label,
    now,
    onpick,
    pinned = null,
  }: {
    points: SeriesPoint[];
    domain: [number, number];
    metric: 'remaining' | 'used';
    gaps: Gap[];
    resets: ResetMark[];
    tone: string;
    label: string;
    now: number;
    onpick?: (point: SeriesPoint) => void;
    pinned?: number | null;
  } = $props();

  const H = 264;
  const M = { l: 42, r: 14, t: 14, b: 28 };

  let width = $state(720);
  let active = $state<number | null>(null);
  let focused = $state(false);

  const [t0, t1] = $derived(domain);
  const innerW = $derived(Math.max(10, width - M.l - M.r));
  const innerH = H - M.t - M.b;
  const x = (t: number) => M.l + ((t - t0) / (t1 - t0 || 1)) * innerW;
  const y = (v: number) => M.t + (1 - v / 100) * innerH;
  const value = (p: SeriesPoint) => valueOf(p.used, metric);

  const ticksX = $derived(niceTicks(t0, t1, width < 520 ? 4 : 6));
  const ticksY = [0, 25, 50, 75, 100];

  /** Une mesure est reliée à la précédente tant qu’aucun trou ne les sépare. */
  const segments = $derived.by(() => {
    const cut = new Set(gaps.filter((g) => !g.trailing).map((g) => `${g.from}:${g.to}`));
    const out: SeriesPoint[][] = [];
    for (const p of points) {
      const last = out[out.length - 1];
      const prev = last?.[last.length - 1];
      if (last && prev && !cut.has(`${prev.t}:${p.t}`) && !resets.some(r => r.at > prev.t && r.at <= p.t)) last.push(p);
      else out.push([p]);
    }
    return out;
  });
  const line = (seg: SeriesPoint[]) => seg.map((p, i) => `${i ? 'L' : 'M'}${x(p.t).toFixed(1)} ${y(value(p)).toFixed(1)}`).join(' ');
  /** Un repère par mesure tant que le graphique reste lisible ; des points trop serrés se confondraient en un trait épais. */
  const dots = $derived.by(() => {
    const out: SeriesPoint[] = [];
    let lastX = -Infinity;
    for (const p of points) {
      const px = x(p.t);
      if (px - lastX >= 9) {
        out.push(p);
        lastX = px;
      }
    }
    return out;
  });

  const visibleGaps = $derived(gaps.filter((g) => g.to > t0 && g.from < t1).map((g) => ({ ...g, from: Math.max(g.from, t0), to: Math.min(g.to, t1) })));
  const visibleResets = $derived(resets.filter((r) => r.at >= t0 && r.at <= t1));

  const current = $derived(active !== null ? (points[active] ?? null) : null);
  const span = $derived(t1 - t0);

  function describe(p: SeriesPoint): string {
    const rest = remaining(p.used);
    const when = clock(new Date(p.t).toISOString());
    return tr(`${when} : ${percent(rest ?? 0)} % restant, ${percent(p.used)} % utilisé`, `${when}: ${percent(rest ?? 0)} % left, ${percent(p.used)} % used`);
  }

  function move(event: PointerEvent) {
    const box = (event.currentTarget as SVGRectElement).getBoundingClientRect();
    const t = t0 + ((event.clientX - box.left) / (box.width || 1)) * (t1 - t0);
    const index = nearestIndex(points, t);
    active = index < 0 ? null : index;
  }
  function key(event: KeyboardEvent) {
    if (points.length === 0) return;
    const last = points.length - 1;
    const at = active ?? last;
    if (event.key === 'Enter' || event.key === ' ') { event.preventDefault(); onpick?.(points[at]); return; }
    const next =
      event.key === 'ArrowLeft' ? Math.max(0, at - 1)
      : event.key === 'ArrowRight' ? Math.min(last, at + 1)
      : event.key === 'Home' ? 0
      : event.key === 'End' ? last
      : event.key === 'PageUp' ? Math.max(0, at - 10)
      : event.key === 'PageDown' ? Math.min(last, at + 10)
      : null;
    if (event.key === 'Escape') {
      active = null;
      return;
    }
    if (next === null) return;
    event.preventDefault();
    active = next;
  }

  const tipLeft = $derived(current ? x(current.t) : 0);
  const flip = $derived(tipLeft > width - 200);
  // Près du haut du graphique, l'infobulle passe sous le point pour ne pas masquer les contrôles.
  const below = $derived(current ? y(value(current)) < 130 : false);
  const hatch = $props.id();
</script>

<div class="chart" bind:clientWidth={width} style:--tone={tone}>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div
    class="plot"
    role="application"
    tabindex="0"
    aria-label={tr(`${label}. Flèches gauche et droite : parcourir les ${points.length} mesures.`, `${label}. Left and right arrows: browse the ${points.length} readings.`)}
    onkeydown={key}
    onfocus={() => {
      focused = true;
      active ??= points.length - 1;
    }}
    onblur={() => {
      focused = false;
      active = null;
    }}
  >
    <svg {width} height={H} viewBox={`0 0 ${width} ${H}`} aria-hidden="true" focusable="false">
      <defs>
        <pattern id={`${hatch}-gap`} width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
          <line x1="0" y1="0" x2="0" y2="6" stroke="var(--text-3)" stroke-width="1" opacity="0.22" />
        </pattern>
        <pattern id={`${hatch}-old`} width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
          <line x1="0" y1="0" x2="0" y2="6" stroke="var(--warn)" stroke-width="1" opacity="0.5" />
        </pattern>
      </defs>

      {#each ticksY as v (v)}
        <line class="grid" x1={M.l} x2={width - M.r} y1={y(v)} y2={y(v)} />
        <text class="axis" x={M.l - 8} y={y(v)} text-anchor="end" dominant-baseline="middle">{v} %</text>
      {/each}
      {#each ticksX as t (t)}
        <line class="grid v" x1={x(t)} x2={x(t)} y1={M.t} y2={H - M.b} />
        <text class="axis" x={x(t)} y={H - 8} text-anchor="middle">{tickLabel(t, span)}</text>
      {/each}

      {#each visibleGaps as g (g.from)}
        <rect class="gap" class:old={g.trailing} x={x(g.from)} y={M.t} width={Math.max(1, x(g.to) - x(g.from))} height={innerH} fill={`url(#${hatch}-${g.trailing ? 'old' : 'gap'})`} />
      {/each}

      {#each visibleResets as r (r.at + r.kind)}
        <line class="reset" class:soft={!r.confirmed} x1={x(r.at)} x2={x(r.at)} y1={M.t} y2={H - M.b} />
      {/each}

      {#each segments as seg, i (i)}
        {#if seg.length > 1}
          <path class="line" d={line(seg)} />
        {/if}
      {/each}
      {#each dots as p (p.t)}
        <circle class="dot" cx={x(p.t)} cy={y(value(p))} r="2.5" />
      {/each}

      {#if current}
        <line class="cross" x1={x(current.t)} x2={x(current.t)} y1={M.t} y2={H - M.b} />
        <circle class="pick" cx={x(current.t)} cy={y(value(current))} r="5" />
      {/if}

      {#if pinned !== null && pinned >= t0 && pinned <= t1}<line class="reference" x1={x(pinned)} x2={x(pinned)} y1={M.t} y2={H - M.b} />{/if}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <rect class="hit" x={M.l} y={M.t} width={innerW} height={innerH} fill="transparent" onpointermove={move} onclick={() => { if (current) onpick?.(current); }} onpointerleave={() => !focused && (active = null)} role="presentation" />
    </svg>

    {#if points.length === 0}
      <p class="none">{tr('Aucune mesure sur cette période.', 'No readings in this period.')}</p>
    {/if}

    {#if current}
      <div class="tip" class:flip class:below style:left="{tipLeft}px" style:top="{below ? y(value(current)) + 12 : y(value(current)) - 12}px" role="presentation">
        <strong>{percent(value(current))}<small>%</small></strong>
        <span class="what">{metric === 'used' ? tr('utilisé', 'used') : tr('restant', 'left')}</span>
        <span class="when">{clock(new Date(current.t).toISOString())}</span>
        <span class="alt">{percent(metric === 'used' ? (remaining(current.used) ?? 0) : current.used)} % {metric === 'used' ? tr('restant', 'left') : tr('utilisé', 'used')}</span>
        {#if current.resetsAt}<span class="alt">{tr('Réinitialisation prévue', 'Resets at')} {clock(new Date(current.resetsAt).toISOString())}</span>{/if}
      </div>
    {/if}
  </div>

  <p class="sr" role="status" aria-live="polite">{current ? describe(current) : ''}</p>
  <p class="legend faint small" aria-hidden="true">
    <span><i class="swatch line"></i>{tr('Mesure relevée', 'Reading taken')}</span>
    <span><i class="swatch gap"></i>{tr('Pas de mesure', 'No reading')}</span>
    {#if visibleGaps.some((g) => g.trailing)}<span><i class="swatch old"></i>{tr('Depuis la dernière mesure', 'Since the last reading')}</span>{/if}
    {#if visibleResets.length}<span><i class="swatch reset"></i>{tr('Échéance ou baisse relevée', 'Reset or drop recorded')}</span>{/if}
  </p>
</div>

<style>
  .chart {
    position: relative;
    width: 100%;
    min-width: 0;
  }
  .plot {
    position: relative;
    border-radius: var(--radius-sm);
    outline-offset: 2px;
  }
  svg {
    display: block;
    width: 100%;
    overflow: visible;
  }
  .grid {
    stroke: var(--line);
    stroke-width: 1;
  }
  .grid.v {
    stroke-dasharray: 2 4;
    opacity: 0.6;
  }
  .axis {
    fill: var(--text-3);
    font: 400 11px var(--font-ui);
    font-variant-numeric: tabular-nums;
  }
  .line {
    fill: none;
    stroke: var(--tone);
    stroke-width: 2;
    stroke-dasharray: 3 3;
    stroke-linejoin: round;
    stroke-linecap: round;
  }
  .reference { stroke: var(--accent); stroke-width: 1.5; stroke-dasharray: 3 3; }
  .dot {
    fill: var(--surface);
    stroke: var(--tone);
    stroke-width: 1.5;
  }
  .gap {
    stroke: var(--line-2);
    stroke-width: 1;
    stroke-dasharray: 3 3;
  }
  .gap.old {
    stroke: color-mix(in srgb, var(--warn) 55%, transparent);
  }
  .reset {
    stroke: var(--text-2);
    stroke-width: 1;
    stroke-dasharray: 5 3;
    opacity: 0.8;
  }
  .reset.soft {
    opacity: 0.45;
    stroke-dasharray: 2 4;
  }
  .cross {
    stroke: var(--text-2);
    stroke-width: 1;
  }
  .pick {
    fill: var(--tone);
    stroke: var(--bg);
    stroke-width: 2;
  }
  .hit {
    cursor: crosshair;
  }
  .none {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    color: var(--text-3);
    font-size: 13px;
    pointer-events: none;
  }
  .tip {
    position: absolute;
    z-index: 2;
    transform: translate(14px, -100%);
    min-width: 150px;
    padding: 9px 12px 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--line-2);
    background: var(--surface-2);
    box-shadow: 0 8px 22px -8px rgba(0, 0, 0, 0.7);
    display: grid;
    grid-template-columns: auto 1fr;
    align-items: baseline;
    column-gap: 6px;
    row-gap: 1px;
    font-size: 12px;
    color: var(--text-2);
    pointer-events: none;
  }
  .tip.flip {
    transform: translate(calc(-100% - 14px), -100%);
  }
  .tip.below {
    transform: translate(14px, 0);
  }
  .tip.below.flip {
    transform: translate(calc(-100% - 14px), 0);
  }
  .tip strong {
    font: 600 20px/1.1 var(--font-display);
    color: var(--text);
    font-variant-numeric: tabular-nums;
  }
  .tip strong small {
    font-size: 12px;
    font-weight: 500;
    color: var(--text-2);
    margin-left: 1px;
  }
  .tip .when,
  .tip .alt {
    grid-column: 1 / -1;
  }
  .tip .when {
    margin-top: 3px;
    color: var(--text);
  }
  .tip .alt {
    color: var(--text-3);
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 18px;
    margin-top: 8px;
    padding-left: 42px;
  }
  .legend span {
    display: inline-flex;
    align-items: center;
    gap: 7px;
  }
  .swatch {
    display: inline-block;
    width: 16px;
    height: 0;
    border-top: 2px solid var(--tone);
  }
  .swatch.gap,
  .swatch.old {
    height: 8px;
    border: 1px dashed var(--line-2);
    background: repeating-linear-gradient(45deg, color-mix(in srgb, var(--text-3) 35%, transparent) 0 1px, transparent 1px 5px);
  }
  .swatch.old {
    border-color: color-mix(in srgb, var(--warn) 55%, transparent);
    background: repeating-linear-gradient(45deg, color-mix(in srgb, var(--warn) 50%, transparent) 0 1px, transparent 1px 5px);
  }
  .swatch.reset {
    border-top: 1px dashed var(--text-2);
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
</style>
