// Les tests chargent des modules `.svelte.ts` hors compilateur Svelte : les runes y deviennent de
// simples valeurs. La langue reste celle du système de test (français, `navigator.language` absent).
const g = globalThis as Record<string, unknown>;
g.$state = (value: unknown) => value;
g.$derived = (value: unknown) => value;
