import { backend, type ConfigChange, type Snapshot } from './backend';
import { tr } from './i18n.svelte';
import { translateError } from './backendErrors';

export interface Toast {
  id: number;
  kind: 'ok' | 'bad';
  text: string;
}

/** Dans un navigateur simple (aperçu Vite), aucune commande native n’existe. */
const isNative = () => typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

/** Les rejets IPC sont des chaînes françaises assainies ; tout le reste reçoit un message neutre. */
function message(e: unknown): string {
  if (typeof e === 'string') return translateError(e);
  if (e instanceof Error && e.message) return translateError(e.message);
  return tr('Opération impossible.', 'Operation failed.');
}

class App {
  get native(): boolean {
    return isNative();
  }
  #snapshot = $state<Snapshot | null>(null);

  get snapshot(): Snapshot | null {
    return this.#snapshot;
  }
  set snapshot(next: Snapshot | null) {
    // Native capture order applies even when replies from different commands arrive out of order.
    if (next && this.#snapshot && next.snapshot_revision <= this.#snapshot.snapshot_revision) return;
    this.#snapshot = next;
  }
  /** Échec de lecture du snapshot, distinct des erreurs d’action (toasts). */
  loadError = $state('');
  now = $state(Date.now());
  toasts = $state<Toast[]>([]);
  busy = $state<Record<string, boolean>>({});
  /** Résultat récent d’une action, affiché brièvement sur son bouton. */
  flash = $state<Record<string, 'ok' | 'bad' | undefined>>({});
  #toastId = 0;

  /**
   * Démarre le rafraîchissement d’affichage. La collecte reste celle du planificateur Rust.
   * `poll: false` : la fenêtre gère elle-même ses minuteries (mini-fenêtre masquée la plupart du temps).
   */
  start({ poll = true }: { poll?: boolean } = {}): () => void {
    if (!this.native) {
      this.loadError = tr('Le backend natif n’est pas disponible dans un navigateur.', 'The native backend is not available in a browser.');
      return () => {};
    }
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void this.reload();
    backend
      .onChange(() => void this.reload())
      .then((stop) => (disposed ? stop() : (unlisten = stop)))
      .catch((e) => !disposed && (this.loadError = message(e)));
    const reloadTimer = poll ? setInterval(() => void this.reload(), 30_000) : undefined;
    const clockTimer = poll ? setInterval(() => (this.now = Date.now()), 10_000) : undefined;
    return () => {
      disposed = true;
      unlisten?.();
      clearInterval(reloadTimer);
      clearInterval(clockTimer);
    };
  }

  async reload(): Promise<void> {
    try {
      this.snapshot = await backend.snapshot();
      this.loadError = '';
      this.now = Date.now();
    } catch (e) {
      // Un snapshot déjà affiché reste visible ; seule la première lecture bloque l’écran.
      if (!this.snapshot) this.loadError = message(e);
    }
  }

  notify(text: string): void {
    const id = ++this.#toastId;
    this.toasts = [...this.toasts, { id, kind: 'ok', text }];
    setTimeout(() => this.dismiss(id), 5000);
  }

  fail(text: string): void {
    const id = ++this.#toastId;
    this.toasts = [...this.toasts.filter((t) => t.text !== text), { id, kind: 'bad', text }];
  }

  flashResult(key: string, kind: 'ok' | 'bad'): void {
    this.flash[key] = kind;
    setTimeout(() => {
      if (this.flash[key] === kind) this.flash[key] = undefined;
    }, 2600);
  }

  dismiss(id: number): void {
    this.toasts = this.toasts.filter((t) => t.id !== id);
  }

  /**
   * Exécute une action backend. Les erreurs sont montrées ; après un rejet le snapshot est relu
   * car l’état natif a pu changer (contrat). `key` sert aux états « en cours » ciblés.
   */
  async run<T>(key: string, work: () => Promise<T>, success?: string): Promise<{ value: T } | null> {
    if (this.busy[key]) return null;
    this.busy[key] = true;
    try {
      const value = await work();
      if (success) this.notify(success);
      return { value };
    } catch (e) {
      this.fail(message(e));
      void this.reload();
      return null;
    } finally {
      this.busy[key] = false;
    }
  }

  async changeConfig(key: string, change: ConfigChange, success?: string, snapshotRevision = this.snapshot?.snapshot_revision): Promise<boolean> {
    return (await this.run(key, async () => {
      if (snapshotRevision === undefined) throw tr('Backend indisponible.', 'Backend unavailable.');
      this.snapshot = await backend.changeConfig(change, snapshotRevision);
    }, success)) !== null;
  }
}

export const app = new App();
export { message as errorMessage };
