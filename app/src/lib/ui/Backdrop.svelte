<script lang="ts">
  import mark from '$lib/assets/zanryo-mark.png';
  import { intro } from '$lib/intro.svelte';
  import Intro from './Intro.svelte';

  /**
   * Fond commun à toutes les vues : le symbole Zanryo, immense et en partie hors cadre, traité en
   * filigrane ; deux reflets rose-mauve très diffus, dont l’un posé sur l’incision du logo ; un
   * léger vignettage. Tout est décoratif, derrière un contenu qui reste opaque et prioritaire.
   * Seule la composition glisse, lentement, d’une vue à l’autre.
   *
   * À l’ouverture, des lignes de contour (Intro.svelte) apparaissent en haut de la fenêtre, un peu
   * avant le logo, qui se dévoile ensuite en fondu de haut en bas ; il retombe à l’arrière-plan en
   * gardant ses lignes, qui s’atténuent puis s’évacuent par les pointes avant que l’interface ne
   * apparaisse : il n’en reste alors que des miettes.
   */
  let { view }: { view: string } = $props();
</script>

<div class="backdrop" data-view={view} data-intro={intro.phase} class:lit={intro.lit} class:skipped={intro.skipped} aria-hidden="true">
  <div class="glows">
    <div class="glow g1"></div>
    <div class="glow g2"></div>
  </div>
  <!-- Deux couches de la taille de la fenêtre : chacune porte son propre balayage vertical, dans le
       repère de la fenêtre et non dans celui du symbole, qui déborde largement du cadre. -->
  <div class="layer logo">
    <div class="symbol">
      <img class="soft" src={mark} alt="" draggable="false" />
      <img class="sharp" src={mark} alt="" draggable="false" />
    </div>
  </div>
  {#if intro.lit}
    <div class="layer lines">
      <div class="symbol"><Intro /></div>
    </div>
  {/if}
  <div class="vignette"></div>
  <div class="grain"></div>
</div>

<style>
  .backdrop {
    position: absolute;
    inset: 0;
    z-index: 0;
    overflow: hidden;
    pointer-events: none;
    /* Composition de base (vues courantes) : centre du symbole, taille, reflets. */
    --sx: 68%;
    --sy: 44%;
    --ss: max(150vh, 940px);
    --so: 0.095;
    --g1x: 80%;
    --g1y: 22%;
    --g2x: 26%;
    --g2y: 98%;
  }
  .backdrop[data-view='stats'] {
    --sx: 82%;
    --sy: 34%;
    --g1x: 84%;
    --g1y: 18%;
    --g2x: 24%;
    --g2y: 96%;
  }
  .backdrop[data-view='sources'] {
    --sx: 76%;
    --sy: 64%;
    --g1x: 78%;
    --g1y: 54%;
    --g2x: 30%;
    --g2y: 92%;
  }
  .backdrop[data-view='hub'] {
    --sx: 84%;
    --sy: 48%;
    --g1x: 86%;
    --g1y: 36%;
    --g2x: 22%;
    --g2y: 96%;
  }
  .backdrop[data-view='notifications'] {
    --sx: 83%;
    --sy: 58%;
    --g1x: 80%;
    --g1y: 25%;
    --g2x: 25%;
    --g2y: 96%;
  }
  .backdrop[data-view='settings'] {
    --sx: 74%;
    --sy: 42%;
    --g1x: 76%;
    --g1y: 30%;
    --g2x: 28%;
    --g2y: 100%;
  }
  /* Parcours de première configuration : peu de texte nu, le symbole se centre et s’affirme un peu plus. */
  .backdrop[data-view='onboarding'] {
    --sx: 60%;
    --sy: 62%;
    --ss: max(150vh, 960px);
    --so: 0.095;
    --g1x: 56%;
    --g1y: 46%;
    --g2x: 14%;
    --g2y: 88%;
  }

  .layer {
    position: absolute;
    inset: 0;
  }
  .symbol {
    position: absolute;
    left: var(--sx);
    top: var(--sy);
    width: var(--ss);
    height: var(--ss);
    translate: -50% -50%;
    transition:
      left 1.8s var(--ease),
      top 1.8s var(--ease),
      width 1.8s var(--ease),
      height 1.8s var(--ease);
  }
  .symbol img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
    user-select: none;
  }
  /* Nappe floue qui déborde la forme : un reflet, pas un contour. */
  .soft {
    filter: blur(34px) saturate(1.4);
    opacity: calc(var(--so) * 1.25);
    scale: 1.03;
  }
  /* Silhouette nette, désaturée sauf l’incision rose, qui reste devinable. */
  .sharp {
    filter: saturate(0.75);
    opacity: var(--so);
  }

  /* ——— Ouverture ———
     Avant la séquence, rien : la fenêtre est simplement sombre. Le logo est ensuite dévoilé de haut
     en bas (`--wipe`, 0 → 1,5 de la hauteur) ; les lignes de contour, dont le front d’apparition
     est nettement en avance, le précèdent. Une fois dévoilé, il retombe sur son état de repos, de
     sorte que le retrait de la classe, à la fin, ne produit aucun saut. */
  .backdrop[data-intro='wait'] .layer {
    opacity: 0;
  }
  .backdrop[data-intro='wait'] .symbol,
  .backdrop[data-intro='wait'] .glow {
    transition: none;
  }
  .glows {
    transition: opacity 1.8s ease-out;
  }
  .backdrop[data-intro='wait'] .glows {
    opacity: 0;
    transition: none;
  }
  .lit {
    animation: wipe 1.15s cubic-bezier(0.45, 0.1, 0.3, 1) both;
  }
  @keyframes wipe {
    from {
      --wipe: 0;
    }
    to {
      --wipe: 1.5;
    }
  }
  .lit .layer.logo {
    -webkit-mask-image: linear-gradient(to bottom, #000 calc((var(--wipe) - 0.3) * 100%), transparent calc(var(--wipe) * 100%));
    mask-image: linear-gradient(to bottom, #000 calc((var(--wipe) - 0.3) * 100%), transparent calc(var(--wipe) * 100%));
  }
  .lit .layer.lines {
    -webkit-mask-image: linear-gradient(to bottom, #000 calc((var(--wipe) - 0.02) * 100%), transparent calc((var(--wipe) + 0.1) * 100%));
    mask-image: linear-gradient(to bottom, #000 calc((var(--wipe) - 0.02) * 100%), transparent calc((var(--wipe) + 0.1) * 100%));
  }
  /* Interruption par l’utilisatrice : les lignes s’éteignent vite au lieu de se couper net. */
  .skipped .layer.lines {
    opacity: 0;
    transition: opacity 0.4s ease-out;
  }
  .lit .sharp {
    animation: settle-sharp 2s cubic-bezier(0.4, 0, 0.2, 1) both;
  }
  .lit .soft {
    animation: settle-soft 2s cubic-bezier(0.4, 0, 0.2, 1) both;
  }
  /* Net et clair le temps du tracé, puis retour au filigrane. */
  @keyframes settle-sharp {
    0%,
    57% {
      opacity: 0.3;
      filter: saturate(1.1) brightness(1.2);
    }
    100% {
      opacity: var(--so);
      filter: saturate(0.75) brightness(1);
    }
  }
  @keyframes settle-soft {
    0%,
    57% {
      opacity: 0.36;
    }
    100% {
      opacity: calc(var(--so) * 1.25);
    }
  }

  .glow {
    position: absolute;
    width: 70vmax;
    height: 70vmax;
    border-radius: 50%;
    translate: -50% -50%;
    transition:
      left 2.4s var(--ease),
      top 2.4s var(--ease);
  }
  /* Reflet rose posé sur l’incision. */
  .g1 {
    left: var(--g1x);
    top: var(--g1y);
    background: radial-gradient(circle, color-mix(in srgb, var(--accent) 26%, transparent), transparent 60%);
    animation: breathe 22s ease-in-out infinite;
  }
  /* Reflet mauve plus froid, bas de fenêtre. */
  .g2 {
    left: var(--g2x);
    top: var(--g2y);
    background: radial-gradient(circle, rgba(124, 92, 176, 0.2), transparent 62%);
    animation: breathe 28s ease-in-out infinite reverse;
  }

  /* Assombrit les bords : la profondeur vient d’ici, les cartes opaques gardent leur contraste. */
  .vignette {
    position: absolute;
    inset: 0;
    background: radial-gradient(120% 100% at 50% 40%, transparent 55%, rgba(5, 5, 8, 0.5) 100%);
  }
  .grain {
    position: absolute;
    inset: 0;
    opacity: 0.035;
    mix-blend-mode: overlay;
    background-image: url("data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' width='140' height='140'><filter id='n'><feTurbulence type='fractalNoise' baseFrequency='.9' numOctaves='2' stitchTiles='stitch'/></filter><rect width='140' height='140' filter='url(%23n)'/></svg>");
  }

  @keyframes breathe {
    0%,
    100% {
      opacity: 0.8;
    }
    50% {
      opacity: 1;
    }
  }
</style>
