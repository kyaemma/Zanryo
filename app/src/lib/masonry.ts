/**
 * Range des cartes de hauteurs différentes sans laisser de trou sous les plus courtes.
 *
 * La grille garde ses colonnes (et donc son comportement responsive) ; seules les rangées deviennent
 * des tranches de quelques pixels, et chaque carte en occupe autant que sa hauteur réelle. Le
 * placement automatique de la grille la pose alors dans la première colonne libre, dans l’ordre du
 * document : la lecture reste de gauche à droite, de haut en bas.
 *
 * Les hauteurs sont suivies en continu (mesure qui arrive, détails dépliés, fenêtres masquées).
 */
const UNIT = 2;

/** Nombre de tranches occupées par une carte de hauteur `height`, espace avec la suivante compris. */
export function rowSpan(height: number, gap: number, unit = UNIT): number {
  return Math.max(1, Math.ceil((height + gap) / unit));
}

export function masonry(node: HTMLElement) {
  // L’écart vertical reprend l’écart entre colonnes déclaré en CSS.
  const gap = parseFloat(getComputedStyle(node).columnGap) || 0;
  node.style.gridAutoRows = `${UNIT}px`;
  node.style.rowGap = '0px';
  node.style.alignItems = 'start';

  let frame = 0;
  const layout = () => {
    frame = 0;
    for (const child of Array.from(node.children) as HTMLElement[]) {
      child.style.gridRowEnd = `span ${rowSpan(child.getBoundingClientRect().height, gap)}`;
    }
  };
  const schedule = () => {
    if (!frame) frame = requestAnimationFrame(layout);
  };

  const sizes = new ResizeObserver(schedule);
  const watch = () => {
    sizes.disconnect();
    for (const child of Array.from(node.children)) sizes.observe(child);
    schedule();
  };
  const children = new MutationObserver(watch);
  children.observe(node, { childList: true });
  watch();

  return {
    destroy() {
      cancelAnimationFrame(frame);
      sizes.disconnect();
      children.disconnect();
      node.style.removeProperty('grid-auto-rows');
      node.style.removeProperty('row-gap');
      for (const child of Array.from(node.children) as HTMLElement[]) child.style.removeProperty('grid-row-end');
    },
  };
}
