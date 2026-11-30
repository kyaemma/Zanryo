import { backend, type ManagedDetail, type ProviderId, type ProviderLogin } from './backend';
import { app, errorMessage } from './store.svelte';
import { tr } from './i18n.svelte';

/**
 * Ajout d’une source au Hub, du clic « Ajouter » à la première mesure, sans fenêtre : la carte de la
 * source suit ces étapes sur place. Les parcours vivent ici, hors des composants, pour survivre à un
 * changement d’onglet ou de page pendant que le Hub travaille.
 */
export type FlowStage = 'prepare' | 'connect' | 'reading' | 'live' | 'problem';
export type FlowProblem = 'prepare' | 'create' | 'login' | 'read';

const POLL_MS = 2500;
const ACTIVE = ['starting', 'pending', 'awaiting_code', 'finalizing', 'cancelling'];

export class HubFlow {
  readonly key = crypto.randomUUID();
  readonly id = crypto.randomUUID();
  stage = $state<FlowStage>('prepare');
  /** Préparation de la CLI vue par l’utilisateur (sinon on passe directement à la connexion). */
  prepared = $state(false);
  version = $state<string | null>(null);
  login = $state<ProviderLogin | null>(null);
  problem = $state<FlowProblem | null>(null);
  error = $state('');
  busy = $state(false);
  /** Fin du parcours, pour l’animation de réussite. */
  doneAt = $state<number | null>(null);
  /** Cadence de collecte du Hub pour cette source, connue après la première lecture. */
  interval = $state<number | null>(null);
  private created = false;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private alive = true;

  constructor(
    readonly provider: ProviderId,
    readonly label: string,
  ) {}

  /** Démarre ou reprend le parcours là où il s’est arrêté. */
  async run(): Promise<void> {
    this.problem = null;
    this.error = '';
    if (!this.created) {
      if (!(await this.prepare())) return;
      if (!(await this.create())) return;
    }
    await this.startLogin();
  }

  private async prepare(): Promise<boolean> {
    try {
      let row = (await backend.hubInstallations()).find((p) => p.provider === this.provider);
      if (row?.status === 'ready') {
        this.version = row.version ?? null;
        return true;
      }
      this.stage = 'prepare';
      this.prepared = true;
      if (row?.status !== 'installing') row = await backend.installHubProvider(this.provider);
      while (this.alive && row?.status === 'installing') {
        await wait(2000);
        row = (await backend.hubInstallations()).find((p) => p.provider === this.provider);
      }
      if (!this.alive) return false;
      if (row?.status !== 'ready')
        throw new Error(
          row?.status === 'unsupported'
            ? tr('Ce fournisseur n’est pas disponible sur l’architecture de ce Hub.', 'This provider is not available on this Hub’s architecture.')
            : tr('La préparation a échoué. Vérifiez la connexion Internet et l’espace libre du Hub.', 'Setup failed. Check the Internet connection and the free space on the Hub.'),
        );
      this.version = row.version ?? null;
      return true;
    } catch (e) {
      // Hub sans préparation intégrée : seul le parcours Codex historique reste possible.
      if (this.provider === 'codex' && !this.prepared) return true;
      return this.fail('prepare', e);
    }
  }

  private async create(): Promise<boolean> {
    try {
      if (this.provider === 'codex') await backend.createHubCodexSource(this.id, this.label);
      else await backend.createHubProviderSource(this.id, this.label, this.provider);
      this.created = true;
      void refresh();
      return true;
    } catch (e) {
      return this.fail('create', e);
    }
  }

  private async startLogin() {
    this.stage = 'connect';
    this.login = null;
    try {
      this.login = await this.readLogin('start');
      this.schedule();
    } catch (e) {
      this.fail('login', e);
    }
  }

  private readLogin(action: 'get' | 'start' | 'cancel' | 'complete' = 'get', input?: string): Promise<ProviderLogin> {
    if (this.provider !== 'codex') return backend.providerLogin(this.id, this.provider, action, input);
    if (action === 'start') return backend.startHubCodexLogin(this.id) as Promise<ProviderLogin>;
    if (action === 'cancel') return backend.cancelHubCodexLogin(this.id) as Promise<ProviderLogin>;
    return backend.getHubCodexLogin(this.id) as Promise<ProviderLogin>;
  }

  private schedule() {
    clearTimeout(this.timer);
    if (!this.alive) return;
    this.timer = setTimeout(() => void this.poll(), POLL_MS);
  }

  private async poll() {
    if (!this.alive || this.busy) return this.schedule();
    try {
      const login = await this.readLogin();
      if (!this.alive) return;
      this.login = login;
      if (login.state === 'finalizing') this.stage = 'reading';
      if (login.state === 'succeeded') return void (await this.firstRead());
      if (ACTIVE.includes(login.state)) return this.schedule();
      // Échec, expiration ou annulation : la source existe déjà, on peut relancer la connexion.
      this.problem = 'login';
      this.stage = 'problem';
      this.error =
        login.state === 'expired'
          ? tr('Le délai de connexion est dépassé.', 'The sign-in timed out.')
          : login.state === 'cancelled'
            ? tr('Connexion annulée.', 'Sign-in cancelled.')
            : tr('La connexion n’a pas abouti. Vérifiez le compte, puis réessayez.', 'Sign-in did not complete. Check the account, then try again.');
    } catch (e) {
      this.error = errorMessage(e);
      this.schedule();
    }
  }

  /** Le Hub lit les quotas dès la connexion ; un Hub plus ancien attend cette lecture de Desktop. */
  private async firstRead() {
    this.stage = 'reading';
    try {
      let detail: ManagedDetail = await backend.managedSource(this.id);
      if (!detail.ready && !detail.last_attempt) detail = await backend.managedSource(this.id, 'test');
      await refresh();
      this.settle(detail);
    } catch (e) {
      this.fail('read', e);
    }
  }

  private settle(detail: ManagedDetail) {
    this.interval = detail.interval_minutes;
    if (detail.ready) {
      this.stage = 'live';
      this.doneAt = Date.now();
      this.problem = null;
      this.error = '';
    } else this.fail('read', detail.error || tr('Le fournisseur n’a renvoyé aucun quota.', 'The provider returned no quota.'));
  }

  /** Relance manuelle, seulement quand la lecture automatique n’a rien donné. */
  async readAgain() {
    if (this.busy) return;
    this.busy = true;
    this.stage = 'reading';
    try {
      const detail = await backend.managedSource(this.id, 'test');
      await refresh();
      this.settle(detail);
    } catch (e) {
      this.fail('read', e);
    } finally {
      this.busy = false;
    }
  }

  async submitCode(code: string) {
    if (this.busy || !code.trim()) return;
    this.busy = true;
    this.error = '';
    try {
      this.login = await this.readLogin('complete', code.trim());
      if (this.login.state === 'finalizing') this.stage = 'reading';
      this.schedule();
    } catch (e) {
      this.error = errorMessage(e);
    } finally {
      this.busy = false;
    }
  }

  async openBrowser() {
    try {
      await backend.openProviderLogin(this.id, this.provider);
    } catch (e) {
      this.error = errorMessage(e);
    }
  }

  async cancel() {
    if (this.busy) return;
    this.busy = true;
    try {
      this.login = await this.readLogin('cancel');
      this.schedule();
    } catch (e) {
      this.error = errorMessage(e);
    } finally {
      this.busy = false;
    }
  }

  retry() {
    if (this.problem === 'read') return void this.readAgain();
    void this.run();
  }

  private fail(problem: FlowProblem, e: unknown): false {
    this.problem = problem;
    this.stage = 'problem';
    this.error = typeof e === 'string' ? e : errorMessage(e);
    return false;
  }

  stop() {
    this.alive = false;
    clearTimeout(this.timer);
  }
}

async function refresh() {
  try {
    app.snapshot = await backend.testHub();
  } catch {
    /* L’état du Hub reste affiché tel quel ; la prochaine actualisation le corrigera. */
  }
}

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

class HubFlows {
  items = $state<HubFlow[]>([]);

  start(provider: ProviderId, label: string): HubFlow {
    const flow = new HubFlow(provider, label);
    this.items = [flow, ...this.items];
    void flow.run();
    return flow;
  }

  /** IDs des sources encore affichées par leur carte de parcours, pour ne pas les montrer deux fois. */
  get ids(): Set<string> {
    return new Set(this.items.map((f) => f.id));
  }

  dismiss(flow: HubFlow) {
    flow.stop();
    this.items = this.items.filter((f) => f !== flow);
  }

  /** En quittant la page, une source arrivée au bout rejoint la liste ordinaire. */
  settle() {
    for (const flow of this.items) if (flow.stage === 'live') flow.stop();
    this.items = this.items.filter((f) => f.stage !== 'live');
  }
}

export const hubFlows = new HubFlows();
