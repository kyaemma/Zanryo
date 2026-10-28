<script lang="ts">
  import { backend, type HubLoginState } from '$lib/backend';
  import { app, errorMessage } from '$lib/store.svelte';
  import { countdown } from '$lib/format';
  import Dialog from '$lib/ui/Dialog.svelte';
  import Icon from '$lib/ui/Icon.svelte';

  let { open = $bindable(false), source }: { open?: boolean; source: { id: string; label: string } | null } = $props();

  const POLL_MS = 3000;
  const POLL_SLOW_MS = 15000;
  const POLL_MAX_MS = 30000;
  const ACTIVE = ['starting', 'pending', 'cancelling', 'finalizing'];

  let login = $state<HubLoginState | null>(null);
  let loading = $state(false);
  let problem = $state('');
  let copied = $state<'code' | 'url' | ''>('');
  let clock = $state(Date.now());

  // Chaque ouverture/fermeture invalide les sondages en vol : plus aucune requête après fermeture.
  let generation = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let finished = false;

  const phase = $derived(login?.state ?? 'idle');
  const active = $derived(ACTIVE.includes(phase));
  const remaining = $derived(login?.expires_at ? Date.parse(login.expires_at) - clock : null);
  const url = $derived.by(() => {
    if (!login?.verification_url) return null;
    try {
      const parsed = new URL(login.verification_url);
      return { text: login.verification_url, host: parsed.host, secure: parsed.protocol === 'https:' };
    } catch {
      return { text: login.verification_url, host: '', secure: false };
    }
  });

  $effect(() => {
    if (open && source) begin(source.id);
    else stop();
    return stop;
  });

  // Compte à rebours local de la fenêtre de saisie, uniquement pendant l’attente.
  $effect(() => {
    if (phase !== 'pending') return;
    clock = Date.now();
    const t = setInterval(() => (clock = Date.now()), 1000);
    return () => clearInterval(t);
  });

  function stop() {
    generation++;
    clearTimeout(timer);
    timer = undefined;
    // Le code est transitoire : on ne le garde pas après fermeture du panneau.
    login = null;
    problem = '';
    copied = '';
    loading = false;
    finished = false;
  }

  async function begin(id: string) {
    const mine = ++generation;
    loading = true;
    problem = '';
    try {
      const detail = await backend.getHubCodexSource(id);
      if (mine !== generation) return;
      login = detail.login;
      schedule(id, mine, POLL_MS);
    } catch (e) {
      if (mine === generation) problem = errorMessage(e);
    } finally {
      if (mine === generation) loading = false;
    }
  }

  function schedule(id: string, mine: number, delay: number) {
    clearTimeout(timer);
    if (mine !== generation || !login || !ACTIVE.includes(login.state)) return;
    timer = setTimeout(() => poll(id, mine, delay), delay);
  }

  async function poll(id: string, mine: number, delay: number) {
    if (mine !== generation) return;
    if (document.hidden) return schedule(id, mine, delay);
    try {
      const next = await backend.getHubCodexLogin(id);
      if (mine !== generation) return;
      login = next;
      problem = '';
      void settle(next, mine);
      schedule(id, mine, POLL_MS);
    } catch (e) {
      if (mine !== generation) return;
      const text = errorMessage(e);
      problem = text;
      // 429 impose d’attendre ; les autres échecs ralentissent progressivement le rythme.
      schedule(id, mine, text.includes('429') ? POLL_SLOW_MS : Math.min(delay * 2, POLL_MAX_MS));
    }
  }

  /** Après réussite, on relit le Hub une fois par le chemin backend existant. */
  async function settle(next: HubLoginState, mine: number) {
    if (next.state !== 'succeeded' || finished) return;
    finished = true;
    await app.run('hub-test', async () => {
      app.snapshot = await backend.testHub();
    });
    if (mine !== generation) return;
    app.notify('Compte Codex autorisé côté Hub. Les quotas apparaîtront après sa prochaine collecte.');
  }

  async function start() {
    if (!source) return;
    const id = source.id;
    finished = false;
    const mine = ++generation;
    const result = await app.run(`login:${id}`, () => backend.startHubCodexLogin(id));
    if (mine !== generation) return;
    if (!result) {
      // 409 : une tentative existe peut-être déjà ; on relit sans en relancer une autre.
      await begin(id);
      return;
    }
    login = result.value;
    problem = '';
    schedule(id, mine, POLL_MS);
  }

  async function cancel() {
    if (!source) return;
    const id = source.id;
    const mine = generation;
    const result = await app.run(`login:${id}`, () => backend.cancelHubCodexLogin(id));
    if (mine !== generation) return;
    if (result) {
      login = result.value;
      schedule(id, mine, POLL_MS);
    } else {
      await begin(id);
    }
  }

  async function copy(text: string, what: 'code' | 'url') {
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      const area = document.createElement('textarea');
      area.value = text;
      area.style.position = 'fixed';
      area.style.opacity = '0';
      document.body.append(area);
      area.select();
      document.execCommand('copy');
      area.remove();
    }
    copied = what;
    setTimeout(() => (copied = ''), 1800);
  }
</script>

<Dialog bind:open title={source ? `Autoriser « ${source.label} »` : 'Autorisation Codex'} wide>
  {#if loading && !login}
    <p class="muted"><Icon name="refresh" size={15} /> Lecture de l’état côté Hub…</p>
  {/if}

  {#if problem}
    <p class="callout {login ? 'warn' : 'bad'} selectable" role="alert">
      <Icon name="warn" size={16} /><span>{problem}{#if login && active} Nouvel essai automatique en cours.{/if}</span>
    </p>
  {/if}

  {#if login}
    {#if phase === 'idle'}
      <div class="stack" style="gap: 10px">
        <p class="muted">Aucune autorisation n’est en cours pour cette source.</p>
        <p class="faint small">Cela ne signifie pas que le compte est déconnecté : l’état est simplement vide après un redémarrage. Lancez une autorisation uniquement pour connecter ou reconnecter le compte.</p>
        <div class="row"><button class="btn primary" type="button" onclick={start} disabled={app.busy[`login:${source?.id}`]}>Obtenir un code d’autorisation</button></div>
      </div>
    {:else if phase === 'starting'}
      <p class="muted busy"><Icon name="refresh" size={15} /> Le Hub prépare votre code…</p>
    {:else if phase === 'pending'}
      <ol class="how">
        <li class="done"><i><Icon name="check" size={12} /></i><span>Code obtenu auprès du Hub</span></li>
        <li class="now"><i><b></b></i><span><strong>Autorisez dans votre navigateur</strong></span></li>
        <li><i></i><span>Le Hub termine la connexion tout seul</span></li>
      </ol>

      <div class="stage stack">
        <div class="step">
          <span class="faint small">Ouvrez cette adresse dans votre navigateur</span>
          {#if url}
            <div class="urlbox">
              <span class="mono selectable">{#if url.host}<strong>{url.host}</strong>{url.text.slice(url.text.indexOf(url.host) + url.host.length)}{:else}{url.text}{/if}</span>
              <button class="btn small" type="button" onclick={() => copy(url.text, 'url')}>
                <Icon name={copied === 'url' ? 'check' : 'copy'} size={14} />{copied === 'url' ? 'Copié' : 'Copier'}
              </button>
            </div>
            {#if !url.secure}
              <p class="callout warn small"><Icon name="warn" size={15} /><span>Cette adresse n’est pas en HTTPS. Ne saisissez pas de code si vous ne reconnaissez pas le site.</span></p>
            {/if}
          {/if}
        </div>
        <div class="step">
          <span class="faint small">Saisissez ce code, puis validez l’accès à votre compte</span>
          <div class="codebox">
            <span class="code mono selectable" aria-label={`Code ${login.user_code?.split('').join(' ')}`}>{login.user_code}</span>
            <button class="btn small" type="button" onclick={() => copy(login!.user_code ?? '', 'code')}>
              <Icon name={copied === 'code' ? 'check' : 'copy'} size={14} />{copied === 'code' ? 'Copié' : 'Copier'}
            </button>
          </div>
        </div>
        {#if remaining !== null}
          <p class="timer small" class:low={remaining < 60000}>
            {#if remaining > 0}Ce code expire dans <strong>{countdown(remaining)}</strong>.{:else}Le délai est écoulé ; vérification auprès du Hub…{/if}
          </p>
        {/if}
      </div>
      <p class="faint small">Vous pouvez fermer cette fenêtre : la tentative reste valable jusqu’à son expiration, mais Zanryo ne suit plus son état. Utilisez « Annuler » pour l’interrompre.</p>
      <div class="row spread">
        <button class="btn danger" type="button" onclick={cancel} disabled={app.busy[`login:${source?.id}`]}>Annuler l’autorisation</button>
        <button class="btn" type="button" onclick={() => (open = false)}>Fermer</button>
      </div>
    {:else if phase === 'finalizing'}
      <ol class="how">
        <li class="done"><i><Icon name="check" size={12} /></i><span>Code obtenu auprès du Hub</span></li>
        <li class="done"><i><Icon name="check" size={12} /></i><span>Autorisation reçue</span></li>
        <li class="now"><i><Icon name="refresh" size={12} /></i><span><strong>Le Hub finalise la connexion…</strong></span></li>
      </ol>
      <p class="faint small">Cela prend quelques secondes. Cette étape ne peut plus être annulée.</p>
    {:else if phase === 'cancelling'}
      <p class="muted busy"><Icon name="refresh" size={15} /> Annulation en cours…</p>
    {:else if phase === 'succeeded'}
      <div class="callout ok"><Icon name="check" size={17} /><span><strong>Compte autorisé.</strong> Le Hub peut maintenant collecter cette source, même quand ce PC est éteint. Ses quotas apparaîtront dans l’aperçu après sa prochaine collecte.</span></div>
      <div class="row"><button class="btn primary" type="button" onclick={() => (open = false)}>Terminer</button></div>
    {:else}
      <div class="callout {phase === 'failed' ? 'bad' : 'warn'}">
        <Icon name="warn" size={17} />
        <span class="selectable">
          {#if phase === 'expired'}Le code a expiré avant d’être utilisé.
          {:else if phase === 'cancelled'}L’autorisation a été annulée.
          {:else}L’autorisation a échoué.{#if login.error} {login.error}{/if}{/if}
        </span>
      </div>
      <p class="faint small">Rien n’a été modifié sur le compte. Vous pouvez demander un nouveau code quand vous êtes prêt·e.</p>
      <div class="row spread">
        <button class="btn" type="button" onclick={() => (open = false)}>Fermer</button>
        <button class="btn primary" type="button" onclick={start} disabled={app.busy[`login:${source?.id}`]}>Obtenir un nouveau code</button>
      </div>
    {/if}
  {/if}
</Dialog>

<style>
  .busy {
    display: flex;
    gap: 10px;
    align-items: center;
  }
  .busy :global(svg) {
    animation: spin 1.1s linear infinite;
  }
  .how {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
    font-size: 13.5px;
    color: var(--text-3);
  }
  .how li {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .how i {
    flex: none;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    font: 600 11px/1 var(--font-ui);
    font-style: normal;
    border: 1px solid var(--edge-hi);
  }
  .how .done {
    color: var(--text-2);
  }
  .how .done i {
    background: linear-gradient(135deg, var(--rose), var(--rose-2));
    color: #2a0a1c;
    border-color: transparent;
  }
  .how .now {
    color: var(--text);
  }
  .how .now i {
    border-color: var(--rose);
  }
  .how .now b {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--rose);
    box-shadow: 0 0 10px var(--rose);
    animation: pulse 1.6s ease-in-out infinite;
  }
  @keyframes pulse {
    50% {
      opacity: 0.35;
    }
  }
  .stage {
    gap: 18px;
    padding: 18px;
    border-radius: var(--radius-sm);
    background: rgba(14, 5, 20, 0.4);
    border: 1px solid var(--edge);
  }
  .step {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .urlbox,
  .codebox {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }
  .urlbox .mono {
    overflow-wrap: anywhere;
    color: var(--text-2);
  }
  .urlbox strong {
    color: var(--text);
  }
  .code {
    font: 500 34px/1 var(--font-mono);
    letter-spacing: 0.18em;
    padding: 12px 18px;
    border-radius: var(--radius);
    background: linear-gradient(135deg, rgba(246, 185, 210, 0.14), rgba(216, 66, 127, 0.14));
    border: 1px solid rgba(246, 185, 210, 0.35);
    color: #fff;
    text-shadow: 0 0 22px rgba(246, 185, 210, 0.55);
  }
  .timer {
    color: var(--text-2);
  }
  .timer.low {
    color: var(--warn);
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
