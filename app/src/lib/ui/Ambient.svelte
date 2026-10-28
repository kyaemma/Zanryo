<script lang="ts">
  /**
   * Décor commun à toutes les vues : 残量 géant, flou et diffus, qui glisse doucement
   * d’une vue à l’autre derrière le contenu. Purement décoratif.
   */
  let { view }: { view: string } = $props();
</script>

<div class="ambient" data-view={view} aria-hidden="true">
  <div class="glow g1"></div>
  <div class="glow g2"></div>
  <div class="kanji">
    <span class="far">残量</span>
    <span class="near">残量</span>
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
    /* Placement du kanji par vue, interpolé par la transition CSS. */
    --kx: 38%;
    --ky: 52%;
    --kr: -8deg;
    --ks: 1;
    --g1x: 78%;
    --g1y: 18%;
    --g2x: 14%;
    --g2y: 86%;
  }
  .ambient[data-view='sources'] {
    --kx: 8%;
    --ky: 58%;
    --kr: 5deg;
    --ks: 1.08;
    --g1x: 22%;
    --g1y: 24%;
    --g2x: 86%;
    --g2y: 80%;
  }
  .ambient[data-view='hub'] {
    --kx: 52%;
    --ky: 30%;
    --kr: -3deg;
    --ks: 0.95;
    --g1x: 90%;
    --g1y: 60%;
    --g2x: 20%;
    --g2y: 30%;
  }
  .ambient[data-view='settings'] {
    --kx: 20%;
    --ky: 70%;
    --kr: 9deg;
    --ks: 1.12;
    --g1x: 70%;
    --g1y: 40%;
    --g2x: 40%;
    --g2y: 10%;
  }

  .glow {
    position: absolute;
    width: 62vmax;
    height: 62vmax;
    border-radius: 50%;
    filter: blur(70px);
    transition:
      left 1.4s var(--ease),
      top 1.4s var(--ease);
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

  .kanji {
    position: absolute;
    left: var(--kx);
    top: var(--ky);
    transform: translate(-50%, -50%) rotate(var(--kr)) scale(var(--ks));
    transition:
      left 1.6s var(--ease),
      top 1.6s var(--ease),
      transform 1.6s var(--ease);
    font-family: var(--font-kanji);
    font-size: clamp(340px, 78vmin, 880px);
    line-height: 0.9;
    letter-spacing: -0.06em;
    white-space: nowrap;
    animation: drift 40s ease-in-out infinite;
  }
  .kanji span {
    position: absolute;
    left: 50%;
    top: 50%;
    transform: translate(-50%, -50%);
    background: linear-gradient(115deg, #f6b9d2 8%, #d8427f 48%, #7a2f8f 92%);
    -webkit-background-clip: text;
    background-clip: text;
    color: transparent;
  }
  /* Une couche très floue pour la brume, une plus nette pour la forme. */
  .far {
    filter: blur(38px);
    opacity: 0.36;
  }
  .near {
    filter: blur(12px);
    opacity: 0.17;
  }
  /* Réserve la taille du bloc (les spans sont en absolu). */
  .kanji::before {
    content: '残量';
    visibility: hidden;
  }

  .grain {
    position: absolute;
    inset: 0;
    opacity: 0.05;
    mix-blend-mode: overlay;
    background-image: url("data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' width='140' height='140'><filter id='n'><feTurbulence type='fractalNoise' baseFrequency='.9' numOctaves='2' stitchTiles='stitch'/></filter><rect width='140' height='140' filter='url(%23n)'/></svg>");
  }

  @keyframes drift {
    0%,
    100% {
      margin: 0 0 0 0;
    }
    50% {
      margin: -14px 0 0 18px;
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
