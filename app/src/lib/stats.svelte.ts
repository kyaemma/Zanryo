import { backend, type History } from './backend';
import type { QuotaSource } from './model';
import { errorMessage } from './store.svelte';
import type { RangeId } from './stats';

/**
 * Sélection et chargement des statistiques. L’historique vient toujours du backend natif :
 * local = JSON déjà conservé, Hub = `/v1/history` (500 fenêtres au plus). La WebView ne contacte rien.
 */
class Stats {
  sourceKey = $state<string | null>(null);
  seriesKey = $state<string | null>(null);
  /** `null` : plage choisie automatiquement selon l’historique disponible. */
  range = $state<RangeId | null>(null);
  metric = $state<'remaining' | 'used'>('remaining');

  phase = $state<'idle' | 'loading' | 'ready' | 'error'>('idle');
  error = $state('');
  history = $state<History | null>(null);
  /** Source dont `history` est la lecture ; évite d’afficher l’historique d’une autre source. */
  loadedKey = $state<string | null>(null);
  loading = $state(false);
  #token = 0;
  invalidate(): void {
    this.#token++;
    this.history = null;
    this.loadedKey = null;
    this.phase = 'idle';
    this.error = '';
    this.loading = false;
  }

  select(key: string): void {
    if (this.sourceKey === key) return;
    this.sourceKey = key;
    this.seriesKey = null;
    this.range = null;
  }

  async load(source: QuotaSource): Promise<void> {
    const token = ++this.#token;
    const sameSource = this.loadedKey === source.key;
    this.loading = true;
    // Un rechargement de la même source garde le graphique affiché ; une autre source repart de zéro.
    if (!sameSource) {
      this.history = null;
      this.phase = 'loading';
    }
    try {
      const history = source.origin === 'local' ? await backend.localHistory(source.id) : await backend.hubHistory(source.id);
      if (token !== this.#token) return;
      this.history = history;
      this.loadedKey = source.key;
      this.phase = 'ready';
      this.error = '';
    } catch (e) {
      if (token !== this.#token) return;
      this.error = errorMessage(e);
      // Les dernières mesures lues restent visibles ; seule une première lecture échoue franchement.
      this.phase = this.history && sameSource ? 'ready' : 'error';
    } finally {
      if (token === this.#token) this.loading = false;
    }
  }
}

export const stats = new Stats();
