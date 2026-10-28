<script lang="ts">
  import { providerOf } from '$lib/providers';

  let { provider, size = 38 }: { provider: string; size?: number } = $props();

  const p = $derived(providerOf(provider));
</script>

<span
  class="mark"
  role="img"
  aria-label={p.name}
  title={`${p.name} · ${p.maker}`}
  style:--pv-bg={p.badge}
  style:--pv-edge={p.edge}
  style:--pv-ink={p.ink}
  style:width="{size}px"
  style:height="{size}px"
>
  {#if p.glyph}
    <svg width={Math.round(size * 0.58)} height={Math.round(size * 0.58)} viewBox="0 0 24 24" aria-hidden="true">
      <path d={p.glyph} fill="currentColor" fill-rule={p.rule} clip-rule={p.rule} />
    </svg>
  {:else}
    <b aria-hidden="true">{p.name.charAt(0)}</b>
  {/if}
</span>

<style>
  .mark {
    flex: none;
    display: grid;
    place-items: center;
    border-radius: 9px;
    background: var(--pv-bg);
    color: var(--pv-ink);
    box-shadow:
      inset 0 0 0 1px var(--pv-edge),
      0 6px 16px -8px rgba(0, 0, 0, 0.7);
  }
  b {
    font: 600 17px/1 var(--font-display);
  }
</style>
