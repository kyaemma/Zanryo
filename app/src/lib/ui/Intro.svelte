<script lang="ts">
  import { MARK_CONTOURS, MARK_LENGTH, MARK_SIZE, MARK_TIPS } from './markContours';

  /**
   * Tracé d’ouverture, posé dans le cadre même du symbole de fond (même repère, même taille) : il
   * ne peut donc pas être décalé par rapport à lui.
   *
   *  – les contours réels du logo se dessinent depuis leur pointe, dans les deux sens à la fois ;
   *  – une comète rose, tête blanche, les parcourt ensuite une fois ;
   *  – deux fines lignes de balayage traversent le symbole selon ses diagonales, découpées
   *    exactement sur la forme : rien ne déborde de la silhouette ;
   *  – un reflet diffus s’allume sur l’incision ;
   *  – enfin, le logo déjà retombé à l’arrière-plan, un reste de lumière court le long des bords
   *    et s’évacue par chaque pointe.
   *
   * Tout s’éteint de lui-même ; le composant est ensuite retiré du DOM.
   */
  const c = MARK_CONTOURS;
  const half = MARK_SIZE / 2;

  /** Fin de séquence : deux traînées par pointe, une par bord, qui convergent vers elle. */
  const RUN = 130; // distance parcourue avant la pointe (repère 640)
  const DASH = 34; // longueur de la traînée
  const evac = MARK_TIPS.flatMap((tip, i) => {
    const len = MARK_LENGTH[tip.path];
    const run = RUN / len;
    const dash = DASH / len;
    // Une pointe à t = 0 est aussi la fin du contour : on l’atteint par ses deux extrémités.
    const end = tip.t === 0 ? 1 : tip.t;
    const delay = 2.15 + i * 0.045;
    return [
      // bord qui arrive par l’amont, dans le sens du tracé
      { d: c[tip.path], delay, s: dash - end + run, e: dash - end },
      // bord qui arrive par l’aval, à rebours
      { d: c[tip.path], delay, s: -tip.t - run, e: -tip.t },
    ].map((p) => ({ ...p, dash }));
  });
  const contours = [
    { d: c.upper, tone: 'white', comet: 0.5 },
    { d: c.lower, tone: 'white', comet: 0.78 },
    { d: c.incision, tone: 'pink', comet: 0 },
  ] as const;
</script>

<div class="intro" aria-hidden="true">
  <div class="bloom"></div>

  <svg viewBox="0 0 {MARK_SIZE} {MARK_SIZE}" preserveAspectRatio="xMidYMid meet" overflow="visible">
    <defs>
      <filter id="zi-glow" x="-20%" y="-20%" width="140%" height="140%">
        <feGaussianBlur stdDeviation="3.2" />
      </filter>
      <linearGradient id="zi-halo" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" stop-color="#c68aac" stop-opacity="0" />
        <stop offset="0.5" stop-color="#c68aac" stop-opacity="0.34" />
        <stop offset="1" stop-color="#c68aac" stop-opacity="0" />
      </linearGradient>
      <radialGradient id="zi-spark">
        <stop offset="0" stop-color="#fff" stop-opacity="0.95" />
        <stop offset="0.35" stop-color="#e3b4cf" stop-opacity="0.5" />
        <stop offset="1" stop-color="#c68aac" stop-opacity="0" />
      </radialGradient>
      <!-- Silhouette exacte du symbole : les balayages ne sont visibles qu’à l’intérieur. -->
      <clipPath id="zi-body">
        <path d={c.upper} />
        <path d={c.lower} />
        <path d={c.incision} />
      </clipPath>
    </defs>

    <!-- Halo du tracé : les mêmes contours, plus épais, rosés et flous. -->
    <g class="halo" filter="url(#zi-glow)">
      {#each contours as k, i (i)}
        <path class="line a" d={k.d} pathLength="1" />
        <path class="line b" d={k.d} pathLength="1" />
      {/each}
    </g>

    <!-- Tracé net. -->
    <g class="trace">
      {#each contours as k, i (i)}
        <path class="line a {k.tone}" d={k.d} pathLength="1" />
        <path class="line b {k.tone}" d={k.d} pathLength="1" />
      {/each}
    </g>

    <!-- Comètes : un trait rose très court, tête blanche, sur chaque lame. -->
    <g class="comets">
      {#each contours.slice(0, 2) as k, i (i)}
        <g style:--delay="{k.comet}s">
          <path class="tail" d={k.d} pathLength="1" />
          <path class="head" d={k.d} pathLength="1" />
        </g>
      {/each}
    </g>

    <!-- Balayages : lignes fines selon la diagonale de l’incision, puis celle des lames. -->
    <g clip-path="url(#zi-body)">
      <g transform="rotate(-49 {half} {half})">
        <g class="band one">
          <rect x="-700" y="-15" width="2040" height="30" fill="url(#zi-halo)" />
          <rect x="-700" y="-0.5" width="2040" height="1" fill="#fff" />
          <rect x="-700" y="6.5" width="2040" height="0.8" fill="#d6a0be" />
        </g>
      </g>
      <g transform="rotate(-20 {half} {half})">
        <g class="band two">
          <rect x="-700" y="-12" width="2040" height="24" fill="url(#zi-halo)" />
          <rect x="-700" y="-0.4" width="2040" height="0.8" fill="#fff" />
          <rect x="-700" y="-6.5" width="2040" height="0.7" fill="#d6a0be" />
        </g>
      </g>
    </g>

    <!-- Fin de séquence : la lumière résiduelle court le long des bords et sort par les pointes. -->
    <g class="evac soft" filter="url(#zi-glow)" style:--w="2.6">
      {#each evac as p, i (i)}
        <path d={p.d} pathLength="1" style:--dash={p.dash} style:--s={p.s} style:--e={p.e} style:--delay="{p.delay}s" />
      {/each}
    </g>
    <g class="evac crisp" style:--w="0.9">
      {#each evac as p, i (i)}
        <path d={p.d} pathLength="1" style:--dash={p.dash} style:--s={p.s} style:--e={p.e} style:--delay="{p.delay}s" />
      {/each}
    </g>
    {#each MARK_TIPS as tip, i (i)}
      <circle class="spark" cx={tip.x} cy={tip.y} r="7" fill="url(#zi-spark)" style:--delay="{2.15 + i * 0.045 + 0.52}s" />
    {/each}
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

  /* Reflet diffus sur l’incision (≈ 55 % / 41 % du symbole). */
  .bloom {
    position: absolute;
    left: 55%;
    top: 41%;
    width: 62%;
    height: 62%;
    translate: -50% -50%;
    border-radius: 50%;
    background: radial-gradient(circle, color-mix(in srgb, var(--accent) 34%, transparent), rgba(124, 92, 176, 0.12) 40%, transparent 68%);
    opacity: 0;
    animation: bloom 2.4s ease-in-out both;
  }
  @keyframes bloom {
    0% {
      opacity: 0;
      scale: 0.86;
    }
    38% {
      opacity: 0.62;
    }
    100% {
      opacity: 0;
      scale: 1.12;
    }
  }

  /* ——— Tracé : chaque contour part de sa pointe et se ferme par le côté opposé ——— */
  .line {
    fill: none;
    stroke-linecap: round;
    stroke-linejoin: round;
    stroke-dasharray: 1 1;
    opacity: 0;
  }
  .trace .line {
    stroke: rgba(255, 255, 255, 0.92);
    stroke-width: 0.9;
  }
  .trace .line.pink {
    stroke: var(--accent-hi);
  }
  .halo .line {
    stroke: color-mix(in srgb, var(--accent) 80%, #8f74c0);
    stroke-width: 3.4;
  }
  .line.a {
    stroke-dashoffset: 1;
    animation:
      draw-a 1.05s cubic-bezier(0.16, 0.8, 0.3, 1) 0.1s both,
      fade 2.1s linear 0.1s both;
  }
  .line.b {
    stroke-dashoffset: -1;
    animation:
      draw-b 1.05s cubic-bezier(0.16, 0.8, 0.3, 1) 0.1s both,
      fade 2.1s linear 0.1s both;
  }
  .halo .line {
    animation-name: draw-a, fade-soft;
  }
  .halo .line.b {
    animation-name: draw-b, fade-soft;
  }
  @keyframes draw-a {
    to {
      stroke-dashoffset: 0.5;
    }
  }
  @keyframes draw-b {
    to {
      stroke-dashoffset: -0.5;
    }
  }
  @keyframes fade {
    0% {
      opacity: 0;
    }
    7% {
      opacity: 1;
    }
    58% {
      opacity: 0.95;
    }
    100% {
      opacity: 0;
    }
  }
  @keyframes fade-soft {
    0% {
      opacity: 0;
    }
    10% {
      opacity: 0.5;
    }
    55% {
      opacity: 0.4;
    }
    100% {
      opacity: 0;
    }
  }

  /* ——— Comètes ——— */
  .comets path {
    fill: none;
    stroke-linecap: round;
    opacity: 0;
    animation:
      comet 1.3s cubic-bezier(0.45, 0.05, 0.4, 1) var(--delay) both,
      comet-fade 1.3s linear var(--delay) both;
  }
  .tail {
    stroke: var(--accent-hi);
    stroke-width: 1.7;
    stroke-dasharray: 0.1 0.9;
    stroke-dashoffset: 0;
  }
  .head {
    stroke: #fff;
    stroke-width: 1.2;
    stroke-dasharray: 0.03 0.97;
    stroke-dashoffset: -0.07;
  }
  @keyframes comet {
    from {
      stroke-dashoffset: 0;
    }
    to {
      stroke-dashoffset: -0.92;
    }
  }
  .comets .head {
    animation-name: comet-head, comet-fade;
  }
  @keyframes comet-head {
    from {
      stroke-dashoffset: -0.07;
    }
    to {
      stroke-dashoffset: -0.99;
    }
  }
  @keyframes comet-fade {
    0% {
      opacity: 0;
    }
    12% {
      opacity: 1;
    }
    82% {
      opacity: 1;
    }
    100% {
      opacity: 0;
    }
  }

  /* ——— Évacuation par les pointes ——— */
  .evac path {
    fill: none;
    stroke-linecap: round;
    stroke-width: var(--w);
    stroke-dasharray: var(--dash) 1.5;
    stroke-dashoffset: var(--s);
    opacity: 0;
    animation:
      evac 0.85s cubic-bezier(0.5, 0, 0.9, 0.55) var(--delay) both,
      evac-fade 0.85s linear var(--delay) both;
  }
  .evac.soft path {
    stroke: var(--accent);
  }
  .evac.crisp path {
    stroke: #f4e3ee;
  }
  @keyframes evac {
    from {
      stroke-dashoffset: var(--s);
    }
    to {
      stroke-dashoffset: var(--e);
    }
  }
  @keyframes evac-fade {
    0% {
      opacity: 0;
    }
    28% {
      opacity: 0.55;
    }
    78% {
      opacity: 0.55;
    }
    100% {
      opacity: 0;
    }
  }
  /* Éclat à l’arrivée, puis plus rien. */
  .spark {
    opacity: 0;
    transform-box: fill-box;
    transform-origin: center;
    animation: spark 0.6s ease-out var(--delay) both;
  }
  @keyframes spark {
    0% {
      opacity: 0;
      scale: 0.4;
    }
    30% {
      opacity: 0.55;
    }
    100% {
      opacity: 0;
      scale: 1.9;
    }
  }

  /* ——— Balayages ——— */
  .band {
    opacity: 0;
  }
  .band.one {
    animation:
      sweep-fwd 1.2s cubic-bezier(0.55, 0, 0.35, 1) 0.3s both,
      band-fade 1.2s linear 0.3s both;
  }
  .band.two {
    animation:
      sweep-back 1.25s cubic-bezier(0.55, 0, 0.35, 1) 0.64s both,
      band-fade 1.25s linear 0.64s both;
  }
  @keyframes sweep-fwd {
    from {
      translate: 0 -430px;
    }
    to {
      translate: 0 430px;
    }
  }
  @keyframes sweep-back {
    from {
      translate: 0 430px;
    }
    to {
      translate: 0 -430px;
    }
  }
  @keyframes band-fade {
    0% {
      opacity: 0;
    }
    18% {
      opacity: 1;
    }
    78% {
      opacity: 1;
    }
    100% {
      opacity: 0;
    }
  }
</style>
