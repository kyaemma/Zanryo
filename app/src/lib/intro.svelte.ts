import { dur } from './motion';

/**
 * Séquence d’ouverture, jouée une fois par lancement.
 *
 *  wait    – la fenêtre est sombre, on attend que la vue de départ soit connue pour que le symbole
 *            apparaisse exactement là où il restera ;
 *  play    – le symbole s’allume et ses contours sont tracés ; l’interface est masquée et inerte ;
 *  reveal  – l’en-tête et l’interface reviennent et deviennent actifs ; les lignes ont déjà presque
 *            toutes quitté le logo (elles s’évacuent par les pointes dès le contour complet) et
 *            celui-ci achève de retomber à l’arrière-plan ;
 *  done    – plus rien d’animé : le fond est celui de l’interface ordinaire.
 *
 * Les durées sont reprises telles quelles par les animations CSS (voir Intro.svelte et Backdrop.svelte).
 */
export type IntroPhase = 'wait' | 'play' | 'reveal' | 'done';

export const INTRO_PLAY_MS = 1650;
/** Durée de la fin de séquence : le logo achève de retomber à l’arrière-plan (voir Backdrop.svelte). */
export const INTRO_REVEAL_MS = 700;
const SKIP_REVEAL_MS = 500;
/** Si la vue de départ tarde, on joue quand même : la fenêtre ne reste jamais noire. */
const WAIT_LIMIT_MS = 1400;

class Intro {
  phase = $state<IntroPhase>('wait');
  /** Séquence abrégée par l’utilisatrice : le fond éteint ses lignes plus vite. */
  skipped = $state(false);

  /** Tant que l’interface est masquée, elle ne reçoit ni clic ni focus. */
  blocking = $derived(this.phase === 'wait' || this.phase === 'play');
  /** L’en-tête reste voilé jusqu’à la révélation. */
  veiled = $derived(this.phase === 'wait' || this.phase === 'play');
  /** Le fond porte l’animation d’allumage. */
  lit = $derived(this.phase === 'play' || this.phase === 'reveal');

  #timers: ReturnType<typeof setTimeout>[] = [];
  #armed = false;

  /** À appeler au montage : arme le délai de garde (la séquence démarre ensuite via `start`). */
  arm(): () => void {
    if (this.#armed) return () => {};
    this.#armed = true;
    if (dur(1) === 0) {
      this.phase = 'done';
      return () => {};
    }
    this.#after(WAIT_LIMIT_MS, () => this.start());
    return () => this.#clear();
  }

  start() {
    if (this.phase !== 'wait') return;
    this.phase = 'play';
    this.#clear();
    // Les animations CSS partent à la première image dessinée, pas au changement de phase : on
    // compte les durées depuis cette image, pour que l’interface arrive au même instant du tracé
    // quel que soit le temps que la fenêtre met à se peindre (lent au lancement, surtout en dev).
    this.#nextFrame(() => this.#after(INTRO_PLAY_MS, () => this.reveal()));
  }

  reveal(ms = INTRO_REVEAL_MS) {
    if (this.phase === 'done' || this.phase === 'reveal') return;
    this.#clear();
    this.phase = 'reveal';
    this.#after(ms, () => (this.phase = 'done'));
  }

  /** Après la prochaine image peinte ; si aucune ne vient (fenêtre masquée), après 250 ms. */
  #nextFrame(fn: () => void) {
    let ran = false;
    const go = () => {
      if (ran) return;
      ran = true;
      fn();
    };
    requestAnimationFrame(() => requestAnimationFrame(go));
    this.#after(250, go);
  }

  /** Un clic ou une touche abrège le tracé : l’interface revient aussitôt. */
  skip() {
    if (this.phase !== 'play' && this.phase !== 'wait') return;
    this.skipped = true;
    this.reveal(SKIP_REVEAL_MS);
  }

  #after(ms: number, fn: () => void) {
    this.#timers.push(setTimeout(fn, ms));
  }
  #clear() {
    this.#timers.forEach(clearTimeout);
    this.#timers = [];
  }
}

export const intro = new Intro();
