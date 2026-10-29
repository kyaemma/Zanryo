<script lang="ts">
  import { MARK_CONTOURS, MARK_SIZE } from './markContours';

  /**
   * Lignes de contour de l’ouverture, posées dans le cadre même du symbole de fond (même repère,
   * même taille) : elles ne peuvent donc pas être décalées par rapport à lui. Rien ne traverse
   * l’intérieur de la forme : uniquement ses bords, d’un trait fin blanc (rose sur l’incision) et
   * d’un halo diffus.
   *
   * Leur apparition est un balayage vertical, porté par la couche parente (voir Backdrop.svelte).
   * Ici se jouent les deux temps qui suivent, comptés depuis le début de la séquence :
   *
   *  – 0,95 s : une fois le contour entièrement tracé, la lumière des lignes baisse, en transition ;
   *  – 1,10 s : les lignes s’évacuent. Chaque contour commence par la pointe de sortie (haut à droite,
   *    ou bas à gauche pour la lame basse) ; chaque moitié se résorbe vers elle depuis le côté opposé.
   *
   * L’interface n’arrive qu’à 1,65 s : il ne doit alors rester que des miettes de lignes, déjà en train
   * de partir, pour qu’elles ne se superposent jamais aux blocs de contenu.
   */
  const c = MARK_CONTOURS;
  const contours = [
    { d: c.upper, tone: 'white' },
    { d: c.lower, tone: 'white' },
    { d: c.incision, tone: 'pink' },
  ] as const;
</script>

<div class="intro" aria-hidden="true">
  <div class="bloom"></div>

  <svg viewBox="0 0 {MARK_SIZE} {MARK_SIZE}" preserveAspectRatio="xMidYMid meet" overflow="visible">
    <defs>
      <filter id="zi-glow" x="-20%" y="-20%" width="140%" height="140%">
        <feGaussianBlur stdDeviation="3.2" />
      </filter>
    </defs>

    <!-- Halo : les mêmes contours, plus épais, rosés et flous. -->
    <g class="halo" filter="url(#zi-glow)">
      {#each contours as k, i (i)}
        <path class="half fwd" d={k.d} pathLength="1" />
        <path class="half back" d={k.d} pathLength="1" />
      {/each}
    </g>

    <!-- Trait net. -->
    <g class="line">
      {#each contours as k, i (i)}
        <path class="half fwd {k.tone}" d={k.d} pathLength="1" />
        <path class="half back {k.tone}" d={k.d} pathLength="1" />
      {/each}
    </g>
  </svg>
</div>

<style>
  .intro {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }
  svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }

  /* Reflet diffus sur l’incision (≈ 55 % / 41 % du symbole) : il s’allume avec les lignes et s’éteint
     avec l’arrivée de l’interface. */
  .bloom {
    position: absolute;
    left: 55%;
    top: 41%;
    width: 62%;
    height: 62%;
    translate: -50% -50%;
    border-radius: 50%;
    background: radial-gradient(circle, color-mix(in srgb, var(--accent) 30%, transparent), rgba(124, 92, 176, 0.1) 40%, transparent 68%);
    animation: bloom 2s ease-in-out both;
  }
  @keyframes bloom {
    0% {
      opacity: 0;
    }
    45% {
      opacity: 0.55;
    }
    60% {
      opacity: 0.4;
    }
    100% {
      opacity: 0;
    }
  }

  /* ——— Contour ———
     Chaque contour est fait de deux moitiés qui partent de sa pointe de sortie, l’une dans chaque
     sens. `--x` est la part du tour que chacune couvre : 0,5 au repos (le tour complet), 0 à la fin. */
  .half {
    fill: none;
    stroke-linecap: round;
    stroke-linejoin: round;
    --x: 0.5;
    stroke-dasharray: var(--x) 2;
    animation:
      retract 0.9s cubic-bezier(0.5, 0, 0.3, 1) 1.1s both,
      vanish 0.9s linear 1.1s both;
  }
  .fwd {
    stroke-dashoffset: 0;
  }
  .back {
    stroke-dashoffset: calc(var(--x) - 1);
  }
  .line .half {
    stroke: rgba(255, 255, 255, 0.92);
    stroke-width: 1;
  }
  .line .half.pink {
    stroke: var(--accent-hi);
  }
  .halo .half {
    stroke: color-mix(in srgb, var(--accent) 80%, #8f74c0);
    stroke-width: 3.6;
  }
  @keyframes retract {
    to {
      --x: 0;
    }
  }
  /* Le dernier fragment d’une moitié n’est qu’un point : on l’éteint avant qu’il ne se voie. */
  @keyframes vanish {
    0%,
    86% {
      opacity: 1;
    }
    100% {
      opacity: 0;
    }
  }

  /* Dès que le contour est complet, la lumière baisse ; la baisse est une transition, pas une coupure. */
  .line {
    animation: dim-line 0.7s ease-in-out 0.95s both;
  }
  .halo {
    animation: dim-halo 0.7s ease-in-out 0.95s both;
  }
  @keyframes dim-line {
    to {
      opacity: 0.35;
    }
  }
  @keyframes dim-halo {
    to {
      opacity: 0.1;
    }
  }
</style>
