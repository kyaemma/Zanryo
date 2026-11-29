<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { normalizeHubUrl } from '$lib/hubUrl';
  import { backend, type Config } from '$lib/backend';
  import { app, errorMessage } from '$lib/store.svelte';
  import { plural } from '$lib/format';
  import Icon from '$lib/ui/Icon.svelte';
  import StepFrame from '$lib/ui/StepFrame.svelte';
  import Toggle from '$lib/ui/Toggle.svelte';
  import { prefs } from '$lib/prefs.svelte';

  let { back, finish, other }: { back: () => void; finish: () => void; other: () => void } = $props();

  const steps = ['Adresse', 'Clé', 'Connexion'];
  type Phase = 'address' | 'key' | 'test';
  let phase = $state<Phase>('address');

  const snapshot = $derived(app.snapshot!);
  const otherSources = $derived(snapshot.remote.sources.filter((src) => src.origin === 'client' && !snapshot.sources.some((v) => v.identity === src.id)).length);

  // Valeurs de départ : ce que la configuration contient déjà (adresse déjà saisie, si l’on revient).
  let url = $state('');
  let insecure = $state(false);
  onMount(() => {
    url = app.snapshot?.config.hub.url ?? '';
    insecure = app.snapshot?.config.hub.allow_insecure_local ?? false;
  });
  let key = $state('');
  let remember = $state(true);
  let busy = $state(false);
  let error = $state('');
  let field = $state<HTMLInputElement>();

  const plainHttp = $derived(/^http:\/\//i.test(url.trim()));
  const keyShapeOk = $derived(key.startsWith('zry_') && key.length === 47);
  const connected = $derived(!busy && !error && snapshot.remote.checked_at !== null && !snapshot.remote.error);

  // Le champ affiché change d’une étape à l’autre : on place le curseur dedans.
  $effect(() => field?.focus());
  // Une clé saisie ne survit ni à la fermeture de l’étape ni à celle du parcours.
  onDestroy(() => (key = ''));

  /** Exécute une action backend ; l’erreur reste dans le cadre, en français, sans fuite de détail. */
  async function attempt(work: () => Promise<void>): Promise<boolean> {
    if (busy) return false;
    busy = true;
    error = '';
    try {
      await work();
      return true;
    } catch (e) {
      error = errorMessage(e);
      void app.reload();
      return false;
    } finally {
      busy = false;
    }
  }

  async function saveAddress(event: SubmitEvent) {
    event.preventDefault();
    url = normalizeHubUrl(url);
    const value = url;
    if (!/^https?:\/\/\S+$/i.test(value)) {
      error = 'Saisissez l’adresse du Hub, par exemple hub.exemple.fr ou 192.168.1.10:7007.';
      return;
    }
    if (plainHttp && !insecure) {
      error = 'HTTP n’est accepté que vers votre réseau local, et seulement si vous acceptez le risque : cochez la case ci-dessus.';
      return;
    }
    const saved = snapshot.config.hub;
    const same = saved.url === value && saved.enabled && saved.allow_insecure_local === (plainHttp && insecure);
    const ok = same
      ? true
      : await attempt(async () => {
          const config: Config = structuredClone($state.snapshot(snapshot.config));
          // La synchronisation des mesures locales reste telle qu’elle est (désactivée au départ).
          config.hub = { ...config.hub, url: value, enabled: true, allow_insecure_local: plainHttp && insecure };
          app.snapshot = await backend.saveConfig(config);
        });
    if (ok) {
      error = '';
      phase = 'key';
    }
  }

  async function runTest() {
    await attempt(async () => {
      app.snapshot = await backend.testHub();
      // Certaines défaillances sont rapportées dans le snapshot plutôt que par un rejet.
      const failure = app.snapshot.remote.error;
      if (failure) throw failure;
    });
  }

  async function saveKey(event: SubmitEvent) {
    event.preventDefault();
    if (!keyShapeOk || busy) return;
    const value = key;
    key = '';
    const ok = await attempt(async () => {
      app.snapshot = await backend.setHubKey(value, remember);
    });
    if (ok) {
      phase = 'test';
      await runTest();
    }
  }

  function goBack() {
    error = '';
    if (phase === 'test') phase = 'key';
    else if (phase === 'key') phase = 'address';
    else back();
  }
</script>

{#if phase === 'address'}
  <StepFrame
    {steps}
    current={0}
    title="Où se trouve votre Hub ?"
    lead="L’adresse de votre Hub auto-hébergé : l’origine seule, sans chemin ni identifiants."
    {error}
    back={{ label: 'Retour', run: goBack, disabled: busy }}
  >
    <form id="ob-hub" class="stack" onsubmit={saveAddress}>
      <label class="field">
        <span class="label">Adresse du Hub</span>
        <input
          class="input"
          type="text"
          inputmode="url"
          bind:this={field}
          bind:value={url}
          onblur={() => (url = normalizeHubUrl(url))}
          placeholder="hub.exemple.fr ou 192.168.1.10:7007"
          spellcheck="false"
          autocomplete="off"
          disabled={busy}
        />
      </label>
      {#if plainHttp}
        <div class="callout warn">
          <Icon name="warn" size={16} />
          <div class="stack" style="gap: 8px">
            <span>HTTP n’est accepté que vers localhost ou une adresse réseau privée : le trafic n’est pas chiffré.</span>
            <Toggle bind:checked={insecure} label="J’accepte d’utiliser HTTP sur mon réseau local" />
          </div>
        </div>
      {/if}
    </form>
    {#snippet actions()}
      <button class="btn primary" type="submit" form="ob-hub" disabled={busy || url.trim() === ''}>
        {busy ? 'Enregistrement…' : 'Continuer'}
      </button>
    {/snippet}
  </StepFrame>
{:else if phase === 'key'}
  <StepFrame
    {steps}
    current={1}
    title="Votre clé d’accès"
    lead="La clé privée de votre espace. Elle commence par zry_ et n’est jamais réaffichée."
    {error}
    back={{ label: 'Retour', run: goBack, disabled: busy }}
  >
    <form id="ob-key" class="stack" onsubmit={saveKey}>
      <label class="field">
        <span class="label">Coller la clé</span>
        <input
          class="input mono"
          type="password"
          bind:this={field}
          bind:value={key}
          autocomplete="off"
          spellcheck="false"
          placeholder="zry_…"
          disabled={busy}
        />
        {#if key && !keyShapeOk}<span class="hint">Format attendu : zry_ suivi de 43 caractères.</span>{/if}
      </label>
      <Toggle
        bind:checked={remember}
        label="Mémoriser dans le coffre du système"
        hint="Sinon la clé reste en mémoire jusqu’à la fermeture de Zanryo et sera à ressaisir."
      />
      {#if snapshot.secret_warning}
        <p class="callout warn selectable" role="status"><Icon name="warn" size={16} /><span>{snapshot.secret_warning}</span></p>
      {/if}
    </form>
    {#snippet actions()}
      <button class="btn primary" type="submit" form="ob-key" disabled={busy || !keyShapeOk}>
        <Icon name="link" size={15} />{busy ? 'Enregistrement…' : 'Enregistrer et tester'}
      </button>
    {/snippet}
  </StepFrame>
{:else if busy}
  <StepFrame {steps} current={2} title="Connexion au Hub" lead="Zanryo vérifie l’adresse et la clé." back={{ label: 'Retour', run: goBack, disabled: true }}>
    <div class="reading" role="status">
      <span class="spin"><Icon name="refresh" size={22} /></span>
      <div class="stack" style="gap: 3px">
        <strong>Connexion en cours…</strong>
        <span class="faint small">Lecture de vos sources et de leurs quotas.</span>
      </div>
    </div>
  </StepFrame>
{:else if connected}
  <StepFrame
    {steps}
    current={3}
    title="Hub connecté"
    lead="Votre clé est acceptée. Les quotas du Hub apparaissent dans votre tableau de bord."
    back={{ label: 'Retour', run: goBack }}
  >
    <p class="callout ok">
      <Icon name="check" size={16} />
      <span>
        {plural(snapshot.remote.sources.length, 'source visible', 'sources visibles')} sur
        <span class="mono">{snapshot.config.hub.url}</span>
      </span>
    </p>
    {#if otherSources > 0}
      <!-- Ce Hub connaît déjà des relevés d’un autre Desktop : c’est le moment de choisir s’ils s’affichent ici. -->
      <Toggle
        checked={prefs.otherDesktops}
        onchange={(on: boolean) => prefs.setOtherDesktops(on)}
        label="Afficher les relevés de mes autres ordinateurs"
        hint={`${plural(otherSources, 'source envoyée', 'sources envoyées')} par un autre Zanryo Desktop. Modifiable dans Hub → Connexion.`}
      />
    {/if}
    <p class="faint small">Ajoutez des sources du Hub ou de ce PC à tout moment depuis Sources.</p>
    {#snippet actions()}
      <button class="btn quiet" type="button" onclick={other}>Ajouter aussi une source locale</button>
      <button class="btn primary" type="button" onclick={finish}>Ouvrir mon tableau de bord</button>
    {/snippet}
  </StepFrame>
{:else}
  <StepFrame
    {steps}
    current={2}
    title="La connexion a échoué"
    lead="L’adresse et la clé sont enregistrées, mais le Hub n’a pas répondu comme prévu."
    back={{ label: 'Modifier la clé', run: goBack }}
  >
    <p class="callout bad selectable" role="alert">
      <Icon name="warn" size={16} />
      <span>{error || 'Le Hub n’a pas répondu.'}</span>
    </p>
    <div class="check">
      <p class="eyebrow">À vérifier</p>
      <ul class="tips faint small">
        <li>Que le Hub est démarré et joignable depuis ce PC.</li>
        <li>L’adresse (retour deux étapes) et que la clé appartient bien à cet espace.</li>
      </ul>
    </div>
    {#snippet actions()}
      <button class="btn quiet" type="button" onclick={finish}>Terminer plus tard</button>
      <button class="btn primary" type="button" onclick={runTest}><Icon name="refresh" size={15} />Réessayer</button>
    {/snippet}
  </StepFrame>
{/if}

<style>
  .reading {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 6px 2px;
  }
  .spin {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    flex: none;
    border-radius: 50%;
    color: var(--text-2);
    background: var(--field);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .spin :global(svg) {
    animation: spin 1.2s linear infinite;
  }
  /* Pistes génériques : sous l’erreur précise, plus discrètes. */
  .check {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-top: 12px;
    border-top: 1px solid var(--line);
  }
  .tips {
    margin: 0;
    padding-left: 18px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
