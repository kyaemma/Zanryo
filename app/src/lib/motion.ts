/** Durée de transition Svelte, nulle si l’utilisatrice demande moins d’animations. */
export function dur(ms: number): number {
  if (typeof matchMedia === 'undefined') return ms;
  return matchMedia('(prefers-reduced-motion: reduce)').matches ? 0 : ms;
}

/**
 * Arrivée d’un élément en haut d’une liste : il se déplie (les suivants descendent en douceur) puis
 * se pose, en glissant légèrement depuis le haut.
 */
export function drop(node: Element, { duration = 460 }: { duration?: number } = {}) {
  const style = getComputedStyle(node);
  const height = parseFloat(style.height);
  const margin = parseFloat(style.marginBottom);
  return {
    duration: dur(duration),
    css: (t: number) => {
      const unfold = Math.min(1, t * 1.6);
      const eased = 1 - Math.pow(1 - unfold, 3);
      const settle = 1 - Math.pow(1 - t, 3);
      return `overflow: hidden; height: ${eased * height}px; margin-bottom: ${eased * margin}px; opacity: ${settle}; transform: translateY(${(1 - settle) * -14}px) scale(${0.985 + settle * 0.015});`;
    },
  };
}
