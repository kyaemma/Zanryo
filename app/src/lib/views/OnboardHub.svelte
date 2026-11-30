<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { normalizeHubUrl } from '$lib/hubUrl';
  import { backend, type Config } from '$lib/backend';
  import { app, errorMessage } from '$lib/store.svelte';
  import { plural } from '$lib/format';
  import { tr } from '$lib/i18n.svelte';
  import Icon from '$lib/ui/Icon.svelte';
  import StepFrame from '$lib/ui/StepFrame.svelte';
  import Toggle from '$lib/ui/Toggle.svelte';
  import { prefs } from '$lib/prefs.svelte';

  let { back, finish, other }: { back: () => void; finish: () => void; other: () => void } = $props();

  const steps = $derived([tr('Adresse', 'Address'), tr('Clé', 'Key'), tr('Connexion', 'Connection')]);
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
      error = tr('Saisissez l’adresse du Hub, par exemple hub.exemple.fr ou 192.168.1.10:7007.', 'Enter the Hub address, for example hub.example.com or 192.168.1.10:7007.');
      return;
    }
    if (plainHttp && !insecure) {
      error = tr('HTTP n’est accepté que vers votre réseau local, et seulement si vous acceptez le risque : cochez la case ci-dessus.', 'HTTP is only accepted for your local network, and only if you accept the risk: tick the box above.');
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
    title={tr('Où se trouve votre Hub ?', 'Where is your Hub?')}
    lead={tr('L’adresse de votre Hub auto-hébergé : l’origine seule, sans chemin ni identifiants.', 'The address of your self-hosted Hub: the origin only, without a path or credentials.')}
    {error}
    back={{ label: tr('Retour', 'Back'), run: goBack, disabled: busy }}
  >
    <form id="ob-hub" class="stack" onsubmit={saveAddress}>
      <label class="field">
        <span class="label">{tr('Adresse du Hub', 'Hub address')}</span>
        <input
          class="input"
          type="text"
          inputmode="url"
          bind:this={field}
          bind:value={url}
          onblur={() => (url = normalizeHubUrl(url))}
          placeholder={tr('hub.exemple.fr ou 192.168.1.10:7007', 'hub.example.com or 192.168.1.10:7007')}
          spellcheck="false"
          autocomplete="off"
          disabled={busy}
        />
      </label>
      {#if plainHttp}
        <div class="callout warn">
          <Icon name="warn" size={16} />
          <div class="stack" style="gap: 8px">
            <span>{tr('HTTP n’est accepté que vers localhost ou une adresse réseau privée : le trafic n’est pas chiffré.', 'HTTP is only accepted for localhost or a private network address: the traffic is not encrypted.')}</span>
            <Toggle bind:checked={insecure} label={tr('J’accepte d’utiliser HTTP sur mon réseau local', 'I accept using HTTP on my local network')} />
          </div>
        </div>
      {/if}
    </form>
    {#snippet actions()}
      <button class="btn primary" type="submit" form="ob-hub" disabled={busy || url.trim() === ''}>
        {busy ? tr('Enregistrement…', 'Saving…') : tr('Continuer', 'Continue')}
      </button>
    {/snippet}
  </StepFrame>
{:else if phase === 'key'}
  <StepFrame
    {steps}
    current={1}
    title={tr('Votre clé d’accès', 'Your access key')}
    lead={tr('La clé privée de votre espace. Elle commence par zry_ et n’est jamais réaffichée.', 'The private key for your space. It starts with zry_ and is never shown again.')}
    {error}
    back={{ label: tr('Retour', 'Back'), run: goBack, disabled: busy }}
  >
    <form id="ob-key" class="stack" onsubmit={saveKey}>
      <label class="field">
        <span class="label">{tr('Coller la clé', 'Paste the key')}</span>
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
        {#if key && !keyShapeOk}<span class="hint">{tr('Format attendu : zry_ suivi de 43 caractères.', 'Expected format: zry_ followed by 43 characters.')}</span>{/if}
      </label>
      <Toggle
        bind:checked={remember}
        label={tr('Mémoriser dans le coffre du système', 'Remember in the system vault')}
        hint={tr('Sinon la clé reste en mémoire jusqu’à la fermeture de Zanryo et sera à ressaisir.', 'Otherwise the key stays in memory until Zanryo closes, and you will need to enter it again.')}
      />
      {#if snapshot.secret_warning}
        <p class="callout warn selectable" role="status"><Icon name="warn" size={16} /><span>{snapshot.secret_warning}</span></p>
      {/if}
    </form>
    {#snippet actions()}
      <button class="btn primary" type="submit" form="ob-key" disabled={busy || !keyShapeOk}>
        <Icon name="link" size={15} />{busy ? tr('Enregistrement…', 'Saving…') : tr('Enregistrer et tester', 'Save and test')}
      </button>
    {/snippet}
  </StepFrame>
{:else if busy}
  <StepFrame {steps} current={2} title={tr('Connexion au Hub', 'Connecting to the Hub')} lead={tr('Zanryo vérifie l’adresse et la clé.', 'Zanryo checks the address and the key.')} back={{ label: tr('Retour', 'Back'), run: goBack, disabled: true }}>
    <div class="reading" role="status">
      <span class="spin"><Icon name="refresh" size={22} /></span>
      <div class="stack" style="gap: 3px">
        <strong>{tr('Connexion en cours…', 'Connecting…')}</strong>
        <span class="faint small">{tr('Lecture de vos sources et de leurs quotas.', 'Reading your sources and their quotas.')}</span>
      </div>
    </div>
  </StepFrame>
{:else if connected}
  <StepFrame
    {steps}
    current={3}
    title={tr('Hub connecté', 'Hub connected')}
    lead={tr('Votre clé est acceptée. Les quotas du Hub apparaissent dans votre tableau de bord.', 'Your key is accepted. The Hub’s quotas appear on your dashboard.')}
    back={{ label: tr('Retour', 'Back'), run: goBack }}
  >
    <p class="callout ok">
      <Icon name="check" size={16} />
      <span>
        {plural(snapshot.remote.sources.length, tr('source visible', 'visible source'), tr('sources visibles', 'visible sources'))} {tr('sur', 'on')}
        <span class="mono">{snapshot.config.hub.url}</span>
      </span>
    </p>
    {#if otherSources > 0}
      <!-- Ce Hub connaît déjà des relevés d’un autre Desktop : c’est le moment de choisir s’ils s’affichent ici. -->
      <Toggle
        checked={prefs.otherDesktops}
        onchange={(on: boolean) => prefs.setOtherDesktops(on)}
        label={tr('Afficher les relevés de mes autres ordinateurs', 'Show readings from my other computers')}
        hint={tr(
          `${plural(otherSources, 'source envoyée', 'sources envoyées')} par un autre Zanryo Desktop. Modifiable dans Hub → Connexion.`,
          `${plural(otherSources, 'source sent', 'sources sent')} by another Zanryo Desktop. You can change this in Hub → Connection.`,
        )}
      />
    {/if}
    <p class="faint small">{tr('Ajoutez des sources du Hub ou de ce PC à tout moment depuis Sources.', 'Add sources from the Hub or this PC at any time from Sources.')}</p>
    {#snippet actions()}
      <button class="btn quiet" type="button" onclick={other}>{tr('Ajouter aussi une source locale', 'Also add a local source')}</button>
      <button class="btn primary" type="button" onclick={finish}>{tr('Ouvrir mon tableau de bord', 'Open my dashboard')}</button>
    {/snippet}
  </StepFrame>
{:else}
  <StepFrame
    {steps}
    current={2}
    title={tr('La connexion a échoué', 'Connection failed')}
    lead={tr('L’adresse et la clé sont enregistrées, mais le Hub n’a pas répondu comme prévu.', 'The address and key are saved, but the Hub did not respond as expected.')}
    back={{ label: tr('Modifier la clé', 'Change the key'), run: goBack }}
  >
    <p class="callout bad selectable" role="alert">
      <Icon name="warn" size={16} />
      <span>{error || tr('Le Hub n’a pas répondu.', 'The Hub did not respond.')}</span>
    </p>
    <div class="check">
      <p class="eyebrow">{tr('À vérifier', 'To check')}</p>
      <ul class="tips faint small">
        <li>{tr('Que le Hub est démarré et joignable depuis ce PC.', 'That the Hub is running and reachable from this PC.')}</li>
        <li>{tr('L’adresse (retour deux étapes) et que la clé appartient bien à cet espace.', 'The address (two steps back) and that the key belongs to this space.')}</li>
      </ul>
    </div>
    {#snippet actions()}
      <button class="btn quiet" type="button" onclick={finish}>{tr('Terminer plus tard', 'Finish later')}</button>
      <button class="btn primary" type="button" onclick={runTest}><Icon name="refresh" size={15} />{tr('Réessayer', 'Try again')}</button>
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
