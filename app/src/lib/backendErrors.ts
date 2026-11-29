import { i18n } from './i18n.svelte';

/**
 * Le backend Rust et le Hub renvoient leurs erreurs en français. En anglais, elles sont traduites ici :
 * d’abord à l’identique, puis par motif pour celles qui contiennent une valeur (nombre, nom, chemin).
 * Une erreur inconnue reste telle quelle plutôt que de disparaître.
 */
const EXACT: Record<string, string> = {};

/** Motifs : `$1`, `$2`… reprennent les groupes capturés. */
const PATTERNS: [RegExp, string][] = [];

export function translateError(text: string): string {
  if (i18n.locale !== 'en') return text;
  const exact = EXACT[text];
  if (exact) return exact;
  for (const [pattern, english] of PATTERNS) if (pattern.test(text)) return text.replace(pattern, english);
  return text;
}
