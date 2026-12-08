<script lang="ts">
  import { backend, type ManagedDetail, type ProviderId, type ProviderLogin } from '$lib/backend';
  import { app, errorMessage } from '$lib/store.svelte';
  import { providerOf } from '$lib/providers';
  import { ago, countdown } from '$lib/format';
  import { tr } from '$lib/i18n.svelte';
  import Dialog from '$lib/ui/Dialog.svelte';
  import CopyCode from '$lib/ui/CopyCode.svelte';
  import Icon from '$lib/ui/Icon.svelte';

  let { open = $bindable(false), source }: { open?: boolean; source: { id: string; label: string; provider: ProviderId } | null } = $props();
  let detail = $state<ManagedDetail | null>(null);
  let login = $state<ProviderLogin | null>(null);
  let busy = $state(false);
  let error = $state('');
  let code = $state('');
  let interval = $state(15);
  let confirm = $state<'pause' | 'reconnect' | null>(null);
  let now = $state(Date.now());
  let retryAt = $state(0);
  let generation = 0;
  let pollTimer: ReturnType<typeof setTimeout> | undefined;
  let polling = false;
  let pollRevision = 0;
  const active = $derived(!!login && ['starting', 'pending', 'awaiting_code', 'finalizing', 'cancelling'].includes(login.state));
  const browserHost = $derived(login?.verification_url ? new URL(login.verification_url).hostname : '');

  $effect(() => {
    if (open && source) void load(source.id, ++generation);
    return () => { generation++; pollRevision++; clearTimeout(pollTimer); detail = null; login = null; code = ''; confirm = null; error = ''; };
  });
  $effect(() => {
    if (!open) return;
    const clock = setInterval(() => now = Date.now(), 1000);
    return () => clearInterval(clock);
  });
  $effect(() => {
    if (!open) return;
    const reconcile = () => {
      if (document.visibilityState !== 'visible' || !source || !active || busy) return;
      clearTimeout(pollTimer);
      void poll(generation, 3000);
    };
    window.addEventListener('focus', reconcile);
    document.addEventListener('visibilitychange', reconcile);
    return () => { window.removeEventListener('focus', reconcile); document.removeEventListener('visibilitychange', reconcile); };
  });

  async function readLogin(action: 'get' | 'start' | 'cancel' | 'complete' = 'get', input?: string): Promise<ProviderLogin> {
    if (!source) throw new Error('Source indisponible.');
    if (source.provider !== 'codex') return backend.providerLogin(source.id, source.provider, action, input);
    if (action === 'start') return backend.startHubCodexLogin(source.id);
    if (action === 'cancel') return backend.cancelHubCodexLogin(source.id);
    return backend.getHubCodexLogin(source.id);
  }
  async function load(id: string, mine: number) {
    busy = true; error = '';
    try {
      const [d, l] = await Promise.all([backend.managedSource(id), readLogin()]);
      if (mine !== generation) return;
      detail = d; interval = d.interval_minutes; login = l;
      schedule(mine);
    } catch (e) { if (mine === generation) error = errorMessage(e); }
    finally { if (mine === generation) busy = false; }
  }
  function schedule(mine: number, delay = 3000) {
    clearTimeout(pollTimer);
    if (mine !== generation || !active) return;
    pollTimer = setTimeout(() => poll(mine, delay), delay);
  }
  async function poll(mine: number, delay: number) {
    if (mine !== generation || !source) return;
    if (polling || busy) { schedule(mine, delay); return; }
    const revision = pollRevision;
    polling = true;
    let nextDelay = 3000;
    try {
      const next = await readLogin();
      if (mine !== generation || revision !== pollRevision) return;
      login = next; error = '';
      if (next.state === 'succeeded') {
        const d = await backend.managedSource(source.id);
        if (mine !== generation || revision !== pollRevision) return;
        detail = d;
        // Le Hub lit les quotas dès la connexion ; un Hub plus ancien attend cette première lecture.
        if (!d.ready && !d.last_attempt) { await readQuota(); return; }
        await refresh();
      }
    } catch (e) {
      if (mine === generation && revision === pollRevision) { error = errorMessage(e); nextDelay = Math.min(30000, delay * 2); }
    } finally {
      polling = false;
      if (mine === generation && revision === pollRevision) schedule(mine, nextDelay);
    }
  }
  async function refresh() { app.snapshot = await backend.testHub(); }
  async function auth(action: 'start' | 'cancel' | 'complete') {
    if (!source || busy) return;
    const mine = generation;
    pollRevision++;
    clearTimeout(pollTimer);
    const submitted = action === 'complete' ? code.trim() : undefined;
    code = ''; confirm = null; busy = true; error = '';
    try { const next = await readLogin(action, submitted); if (mine === generation) { login = next; schedule(mine); } }
    catch (e) { if (mine === generation) { error = errorMessage(e); schedule(mine); } }
    finally { if (mine === generation) busy = false; }
  }
  async function browser() {
    if (!source) return;
    try { await backend.openProviderLogin(source.id, source.provider); }
    catch (e) { error = errorMessage(e); }
  }
  async function readQuota() {
    if (!source || busy) return;
    const mine = generation; busy = true; error = ''; retryAt = Date.now() + 60000;
    try { const d = await backend.managedSource(source.id, 'test'); if (mine === generation) detail = d; await refresh(); }
    catch (e) { if (mine === generation) error = errorMessage(e); }
    finally { if (mine === generation) busy = false; }
  }
  async function save(enabled?: boolean) {
    if (!source || busy) return;
    const mine = generation; busy = true; error = ''; confirm = null;
    try { const d = await backend.managedSource(source.id, 'save', enabled, interval); if (mine === generation) detail = d; await refresh(); }
    catch (e) { if (mine === generation) error = errorMessage(e); }
    finally { if (mine === generation) busy = false; }
  }
</script>

<Dialog bind:open title={source ? `${source.label} · ${providerOf(source.provider).name}` : tr('Source du Hub', 'Hub source')} wide>
  <p class="faint small">{tr('La CLI et sa session restent sur le Hub. Après connexion, le Hub continue ses lectures sans cet ordinateur.', 'The CLI and its session stay on the Hub. After sign-in, the Hub keeps reading without this computer.')}</p>
  {#if error}<p class="callout bad" role="alert">{error}</p>{/if}
  {#if busy && !detail}<p class="muted" role="status">{tr('Lecture de la source…', 'Reading the source…')}</p>{/if}
  {#if detail}
    <section class="stack section">
      <h3>{tr('1. Connecter le compte', '1. Connect the account')}</h3>
      {#if active}
        {#if login?.state === 'starting'}<p class="muted" role="status">{tr('Le Hub lance la connexion officielle…', 'The Hub is starting the official sign-in…')}</p>
        {:else if login?.state === 'finalizing'}<p class="muted" role="status">{tr('Compte autorisé · première lecture des quotas…', 'Account authorized · first quota reading…')}</p>
        {:else if login?.state === 'cancelling'}<p class="muted" role="status">{tr('Annulation en cours…', 'Cancelling…')}</p>
        {:else}
          <p class="muted small">{tr('Autorisez la CLI officielle dans votre navigateur sur', 'Authorize the official CLI in your browser at')} <strong>{browserHost}</strong>.</p>
          {#if login?.user_code}<div><CopyCode code={login.user_code} /></div>{/if}
          <div><button class="btn primary" onclick={browser} disabled={busy}><Icon name="link" size={15} />{tr('Ouvrir le navigateur', 'Open the browser')}</button></div>
          {#if login?.state === 'awaiting_code'}
            <form class="stack" onsubmit={(e) => { e.preventDefault(); void auth('complete'); }}>
              <label class="field"><span class="label">{tr('Code à usage unique fourni par le navigateur', 'One-time code provided by the browser')}</span>
                <input class="input mono" type="password" bind:value={code} autocomplete="off" spellcheck="false" maxlength="1024" disabled={busy} />
                <span class="hint">{tr('Transmis à la CLI sur le Hub, sans être enregistré dans Zanryo.', 'Passed to the CLI on the Hub, not stored in Zanryo.')}</span>
              </label>
              <div><button class="btn" disabled={busy || !code.trim()}>{tr('Valider le code', 'Confirm code')}</button></div>
            </form>
          {/if}
        {/if}
        {#if login?.expires_at}<p class="faint small">{tr('Délai maximal du Hub :', 'Maximum time on the Hub:')} {countdown(Math.max(0, Date.parse(login.expires_at) - now))}. {tr('Le fournisseur peut expirer plus tôt.', 'The provider may expire it sooner.')}</p>{/if}
        {#if login?.state !== 'finalizing'}<div><button class="btn quiet small" onclick={() => auth('cancel')} disabled={busy || login?.state === 'cancelling'}>{tr('Annuler la connexion', 'Cancel sign-in')}</button></div>{/if}
      {:else}
        {#if login?.state === 'succeeded'}<p class="callout ok small">{detail.ready ? tr('Compte connecté. Le Hub a reçu ses premières mesures.', 'Account connected. The Hub has received its first measurements.') : tr('Compte connecté.', 'Account connected.')}</p>
        {:else if login?.state === 'expired'}<p class="callout warn small">{tr('Cette autorisation a expiré. Vous pouvez relancer la connexion.', 'This authorization has expired. You can start sign-in again.')}</p>
        {:else if login?.state === 'failed' || login?.state === 'unsupported'}
          <p class="callout warn small">{login.error_code === 'reauth_requires_new_source' ? tr('Ce fournisseur ne permet pas de vérifier le compte d’un profil existant. Mettez cette source en pause puis créez un nouveau profil.', 'This provider cannot verify the account of an existing profile. Pause this source, then create a new profile.') : tr('La connexion n’a pas abouti. Vérifiez le compte et relancez le parcours officiel.', 'Sign-in did not succeed. Check the account and start the official flow again.')}</p>
        {:else if login?.state === 'cancelled'}<p class="faint small">{tr('Connexion annulée.', 'Sign-in cancelled.')}</p>
        {:else}<p class="faint small">{detail.ready ? tr('Ce profil a déjà fourni des quotas. Reconnectez-le seulement si sa session a expiré.', 'This profile has already provided quotas. Reconnect it only if its session has expired.') : tr('Connectez votre compte au profil privé créé sur le Hub.', 'Connect your account to the private profile created on the Hub.')}</p>{/if}
        {#if source?.provider === 'antigravity' && detail.last_observed}
          <p class="hint">{tr('Pour reconnecter Antigravity, mettez cette source en pause puis ajoutez un nouveau profil. La CLI ne permet pas de vérifier l’identité d’un compte remplacé.', 'To reconnect Antigravity, pause this source then add a new profile. The CLI cannot verify the identity of a replaced account.')}</p>
        {:else}
          <div><button class="btn" disabled={busy} onclick={() => detail?.last_observed ? confirm = 'reconnect' : auth('start')}>{detail.last_observed ? tr('Reconnecter le fournisseur', 'Reconnect the provider') : tr('Connecter le fournisseur', 'Connect the provider')}</button></div>
        {/if}
      {/if}
    </section>
    <section class="stack section">
      <h3>{tr('2. Lire les quotas', '2. Read quotas')}</h3>
      {#if detail.error}<p class="callout warn small">{errorMessage(detail.error)}</p>
      {:else if detail.last_observed}<p class="faint small">{tr('Dernière mesure :', 'Last measurement:')} {ago(detail.last_observed, now)}. {tr('Les fenêtres reçues sont disponibles dans l’aperçu et l’historique.', 'Received windows are available in the overview and history.')}</p>
      {:else}<p class="faint small">{tr('Aucune mesure reçue. Une connexion réussie ne garantit pas que le fournisseur expose ses quotas.', 'No measurement received. A successful sign-in does not guarantee that the provider exposes its quotas.')}</p>{/if}
      <!-- La lecture est automatique après la connexion : ce bouton ne sert qu’à relancer. -->
      <div><button class="btn" class:primary={!detail.ready && !!detail.error} class:quiet={detail.ready} onclick={readQuota} disabled={busy || active || now < retryAt}>{now < retryAt ? tr(`Relire dans ${Math.ceil((retryAt-now)/1000)} s`, `Read again in ${Math.ceil((retryAt-now)/1000)} s`) : detail.ready ? tr('Relire', 'Read again') : tr('Lire les quotas', 'Read quotas')}</button></div>
    </section>
    <section class="stack section">
      <h3>{tr('3. Collecte autonome', '3. Autonomous collection')}</h3>
      <p class="faint small">{detail.paused ? tr('En pause. Le profil et l’historique sont conservés.', 'Paused. The profile and history are kept.') : detail.enabled ? tr('Active sur le Hub, même lorsque ce PC est éteint.', 'Active on the Hub, even when this PC is off.') : tr('En attente d’une première lecture réussie.', 'Waiting for a first successful reading.')}</p>
      <form class="row" onsubmit={(e) => { e.preventDefault(); void save(); }}>
        <label class="field grow"><span class="label">{tr('Intervalle en minutes', 'Interval in minutes')}</span><input class="input" type="number" min="5" max="1440" step="1" bind:value={interval} disabled={busy} /></label>
        <button class="btn" disabled={busy || !Number.isInteger(interval) || interval < 5 || interval > 1440}>{tr('Enregistrer', 'Save')}</button>
      </form>
      <div><button class="btn quiet" disabled={busy || (detail.paused && !detail.ready)} onclick={() => detail?.paused ? save(true) : confirm = 'pause'}>{detail.paused ? tr('Activer la collecte', 'Turn collection on') : tr('Mettre en pause', 'Pause')}</button></div>
      <p class="hint">{tr('Les règles et destinations se règlent dans Hub → Alertes.', 'Rules and destinations are set in Hub → Alerts.')}</p>
    </section>
  {/if}
  {#if confirm}
    <section class="callout warn stack" role="alert">
      <strong>{confirm === 'pause' ? tr('Mettre cette source en pause ?', 'Pause this source?') : tr('Reconnecter ce profil ?', 'Reconnect this profile?')}</strong>
      <p class="small">{confirm === 'pause' ? tr('Les lectures automatiques et alertes de cette source s’arrêtent. Son profil et son historique sont conservés.', 'Automatic readings and alerts for this source stop. Its profile and history are kept.') : tr('La CLI officielle peut remplacer sa session actuelle. Utilisez le même compte ; un changement de compte ne sera pas ajouté à cet historique.', 'The official CLI may replace its current session. Use the same account; an account change will not be added to this history.')}</p>
      <div class="row"><button class="btn" onclick={() => confirm === 'pause' ? save(false) : auth('start')}>{tr('Confirmer', 'Confirm')}</button><button class="btn quiet" onclick={() => confirm = null}>{tr('Annuler', 'Cancel')}</button></div>
    </section>
  {/if}
</Dialog>

<style>
  .section { border-top: 1px solid var(--line); padding-top: 16px; gap: 12px; }
  .row { align-items: end; }
</style>
