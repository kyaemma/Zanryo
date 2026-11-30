import type { Snapshot } from './backend';
import { localSources, remoteSources, type QuotaSource } from './model';
import { providerOf } from './providers';
import { tr } from './i18n.svelte';

/** Octets UTF-8, comme la validation native (1 à 120). */
export const labelBytes = (label: string) => new TextEncoder().encode(label).length;

/** Cible d’un renommage : une source locale, ou un nom d’affichage local pour une source du Hub. */
export type RenameTarget = Pick<QuotaSource, 'key' | 'id' | 'label' | 'hubLabel' | 'origin' | 'provider'>;

export type LabelProblem = 'empty' | 'long' | 'control' | 'duplicate';

export const problemText: Record<LabelProblem, string> = {
  get empty() { return tr('Le nom ne peut pas être vide.', 'The name cannot be empty.'); },
  get long() { return tr('Le nom est trop long (120 octets au maximum).', 'The name is too long (120 bytes maximum).'); },
  get control() { return tr('Le nom ne peut pas contenir de caractère de contrôle.', 'The name cannot contain control characters.'); },
  get duplicate() { return tr('Un autre élément de cette liste porte déjà ce nom : ajoutez un détail pour les distinguer.', 'Another item in this list already has this name: add a detail to tell them apart.'); },
};

/** Les libellés se comparent sans tenir compte de la casse, comme côté natif. */
const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();

/**
 * Vérifie un nom avant l’envoi. Les doublons ne sont cherchés que dans la même famille (sources
 * locales entre elles, sources du Hub entre elles) : deux sources de même nom ne sont jamais
 * supposées être le même compte, et l’origine reste visible sur chaque carte.
 */
export function checkLabel(snapshot: Snapshot, target: RenameTarget, raw: string): LabelProblem | null {
  const label = raw.trim();
  if (label === '') return 'empty';
  if (labelBytes(label) > 120) return 'long';
  if (/\p{Cc}/u.test(label)) return 'control';
  const family = target.origin === 'local' ? localSources(snapshot) : remoteSources(snapshot);
  if (family.some((s) => s.key !== target.key && same(s.label, label))) return 'duplicate';
  return null;
}

/**
 * Nom repris quand le champ est vidé : le nom d’origine pour une source du Hub, sinon le nom du
 * fournisseur, numéroté (« Codex 2 ») s’il est déjà porté par une autre source locale.
 */
export function defaultLabel(snapshot: Snapshot, target: RenameTarget): string {
  if (target.origin !== 'local') return target.hubLabel ?? target.label;
  const base = providerOf(target.provider).name;
  for (let n = 1; n <= localSources(snapshot).length + 1; n++) {
    const candidate = n === 1 ? base : `${base} ${n}`;
    if (checkLabel(snapshot, target, candidate) === null) return candidate;
  }
  return base;
}
