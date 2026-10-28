<script lang="ts">
  /**
   * Décor commun à toutes les vues : 残量 immense, centré et immobile derrière le contenu. Seules
   * les lueurs bougent, très peu, d’une vue à l’autre ; le kanji respire à peine. Décoratif.
   */
  let { view }: { view: string } = $props();
</script>

<div class="ambient" data-view={view} aria-hidden="true">
  <div class="glow g1"></div>
  <div class="glow g2"></div>
  <div class="kanji">
    <span class="halo">残量</span>
    <span class="form">残量</span>
    <span class="edge">残量</span>
  </div>
  <div class="grain"></div>
</div>

<style>
  .ambient {
    position: fixed;
    inset: 0;
    z-index: 0;
    overflow: hidden;
    pointer-events: none;
    background:
      radial-gradient(120% 90% at 8% 0%, #2c1236 0%, transparent 55%),
      radial-gradient(90% 80% at 100% 100%, #3a1230 0%, transparent 60%),
      linear-gradient(180deg, var(--ink-1), var(--ink-0));
    /* Les lueurs se décalent de quelques points seulement entre les vues. */
    --g1x: 78%;
    --g1y: 20%;
    --g2x: 14%;
    --g2y: 84%;
  }
  .ambient[data-view='sources'] {
    --g1x: 72%;
    --g1y: 26%;
    --g2x: 19%;
    --g2y: 80%;
  }
  .ambient[data-view='hub'] {
    --g1x: 82%;
    --g1y: 32%;
    --g2x: 16%;
    --g2y: 76%;
  }
  .ambient[data-view='settings'] {
    --g1x: 74%;
    --g1y: 16%;
    --g2x: 22%;
    --g2y: 88%;
  }

  .glow {
    position: absolute;
    width: 62vmax;
    height: 62vmax;
    border-radius: 50%;
    filter: blur(70px);
    transition:
      left 2.4s var(--ease),
      top 2.4s var(--ease);
    transform: translate(-50%, -50%);
  }
  .g1 {
    left: var(--g1x);
    top: var(--g1y);
    background: radial-gradient(circle, rgba(216, 66, 127, 0.3), transparent 62%);
    animation: breathe 18s ease-in-out infinite;
  }
  .g2 {
    left: var(--g2x);
    top: var(--g2y);
    background: radial-gradient(circle, rgba(120, 52, 150, 0.34), transparent 62%);
    animation: breathe 24s ease-in-out infinite reverse;
  }

  /* Trois calques superposés : une brume large, la forme à peine adoucie, un contour très fin. */
  .kanji {
    position: absolute;
    left: 50%;
    top: 50%;
    display: grid;
    translate: -50% -50%;
    font-family: var(--font-kanji);
    font-weight: 700;
    font-size: min(41vw, 76vh);
    line-height: 1;
    letter-spacing: -0.05em;
    white-space: nowrap;
    animation: ink 16s ease-in-out infinite;
  }
  .kanji span {
    grid-area: 1 / 1;
    background: linear-gradient(112deg, #f8c6dc 6%, #e0558f 46%, #8a3a9c 94%);
    -webkit-background-clip: text;
    background-clip: text;
    color: transparent;
  }
  .halo {
    filter: blur(34px);
    opacity: 0.34;
  }
  .form {
    filter: blur(2.2px);
    opacity: 0.16;
  }
  .edge {
    background: none !important;
    color: transparent !important;
    -webkit-text-stroke: 1.2px rgba(250, 200, 224, 0.5);
    filter: blur(0.5px);
    opacity: 0.2;
  }

  .grain {
    position: absolute;
    inset: 0;
    opacity: 0.05;
    mix-blend-mode: overlay;
    background-image: url("data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' width='140' height='140'><filter id='n'><feTurbulence type='fractalNoise' baseFrequency='.9' numOctaves='2' stitchTiles='stitch'/></filter><rect width='140' height='140' filter='url(%23n)'/></svg>");
  }

  @keyframes ink {
    0%,
    100% {
      opacity: 0.9;
      scale: 1;
    }
    50% {
      opacity: 1;
      scale: 1.012;
    }
  }
  @keyframes breathe {
    0%,
    100% {
      opacity: 0.85;
    }
    50% {
      opacity: 1;
    }
  }
</style>
