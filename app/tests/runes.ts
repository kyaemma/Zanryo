// Les tests chargent des modules `.svelte.ts` hors compilateur Svelte : les runes y deviennent de
// simples valeurs : elles ne testent ni les effets ni le recalcul des dérivées après mutation.
// Les tests i18n compilent séparément les vraies runes avec le compilateur Svelte.
const g = globalThis as Record<string, unknown>;
g.$state = (value: unknown) => value;
g.$derived = (value: unknown) => value;
