<script lang="ts">
  import { onMount } from 'svelte';
  import { backend, type ProviderId, type Source, type ProviderCapability, type ProviderInstallation } from '$lib/backend';
  import { app, errorMessage } from '$lib/store.svelte';
  import { hubConfigured } from '$lib/model';
  import { providerOf } from '$lib/providers';
  import { tr } from '$lib/i18n.svelte';
  import Icon from '$lib/ui/Icon.svelte';
  import ProviderMark from '$lib/ui/ProviderMark.svelte';
  import DeviceCode from './DeviceCode.svelte';
  import HubSourceDialog from './HubSourceDialog.svelte';

  /**
   * Ajout d’une source. En local, la CLI de chaque fournisseur est cherchée dès l’ouverture (vraie
   * détection native) ; le compte et les quotas ne peuvent être prouvés que par une lecture, et le
   * formulaire le dit. `embedded` : parcours d’accueil « Sur cet ordinateur », sans titre ni choix du Hub.
   */
  let { target = 'local', added, embedded = false, toHub }: { target?: 'local' | 'hub'; added?: (id: string, target: 'local' | 'hub') => void; embedded?: boolean; toHub?: () => void } = $props();
  let location = $state<'local' | 'hub'>('local');
  onMount(() => {
    location = target;
    void scan();
  });
  let provider = $state<ProviderId>('codex');
  let label = $state('');
  let binary = $state('');
  let profile = $state('');
  let advanced = $state(false);
  let hubSourceId = $state('');
  let busy = $state(false);
  let error = $state('');
  let caps = $state<ProviderCapability[] | null>(null);
  let capsError = $state('');
  let installations = $state<ProviderInstallation[] | null>(null);
  let managedOpen = $state(false);
  let managedSource = $state<{id: string; label: string; provider: ProviderId} | null>(null);
  let deviceOpen = $state(false);
  let deviceSource = $state<{ id: string; label: string } | null>(null);
  const snapshot = $derived(app.snapshot!);
  const hubContextRevision = $derived(snapshot.hub_context_revision);
  const hubReady = $derived(hubConfigured(snapshot));
  const matchingHubSources = $derived(snapshot.remote.sources.filter((s) => s.origin === 'hub' && s.provider === provider));
  const providers: ProviderId[] = ['codex', 'claude', 'antigravity', 'grok'];
  const installation = $derived(installations?.find((c) => c.provider === provider));
  const unavailable = $derived(location === 'hub' && (!hubReady || (installations ? installation?.status !== 'ready' : provider !== 'codex')));

  /** Connexion à faire une fois dans la CLI officielle : une phrase, une commande. */
  const connect = $derived<Record<ProviderId, { text: string; command: string; more: string }>>({
    codex: {
      text: tr('Connectez-vous une fois avec votre abonnement, dans un terminal :', 'Sign in once with your subscription, in a terminal:'),
      command: 'codex login',
      more: tr('Zanryo lit ensuite la session de la CLI en lecture seule ; il ne voit jamais votre mot de passe.', 'Zanryo then reads the CLI session in read-only mode; it never sees your password.'),
    },
    claude: {
      text: tr('Connectez-vous une fois avec votre abonnement, dans un terminal :', 'Sign in once with your subscription, in a terminal:'),
      command: 'claude auth login --claudeai',
      more: tr('Une version récente de Claude Code, qui fournit des quotas structurés, est nécessaire ; un cache sans preuve de fraîcheur est refusé. Une clé API ne remplace pas la connexion à l’abonnement.', 'A recent version of Claude Code, which provides structured quotas, is required; a cache without proof of freshness is refused. An API key does not replace signing in to the subscription.'),
    },
    antigravity: {
      text: tr('Lancez agy une fois dans un terminal, ouvrez l’adresse affichée, puis collez le code d’autorisation :', 'Run agy once in a terminal, open the address shown, then paste the authorization code:'),
      command: 'agy',
      more: tr('La lecture /usage exige agy 1.1.11 ou plus récent et les commandes slash activées. L’identité du compte n’est pas fournie par cette méthode.', 'Reading /usage requires agy 1.1.11 or later with slash commands enabled. This method does not provide the account identity.'),
    },
    grok: {
      text: tr('Connectez-vous une fois avec votre abonnement, dans un terminal :', 'Sign in once with your subscription, in a terminal:'),
      command: 'grok login --device-auth',
      more: tr('Seul le quota inclus dans l’abonnement est suivi ; les crédits achetés et l’API xAI restent distincts.', 'Only the quota included in the subscription is tracked; purchased credits and the xAI API stay separate.'),
    },
  });

  // Détection locale : 'checking' tant que la commande native n’a pas répondu ; 'unknown' hors application native.
  type Detection = 'checking' | 'found' | 'absent' | 'unknown';
  let detected = $state<Record<ProviderId, Detection>>({ codex: 'checking', claude: 'checking', antigravity: 'checking', grok: 'checking' });
  let rechecked = $state(false);
  let copied = $state(false);
  const cli = $derived(providerOf(provider).cli);
  const found = $derived(detected[provider]);

  async function probe(id: ProviderId, draftSource: Source): Promise<Detection> {
    try { return (await backend.providerAvailability(draftSource)).available ? 'found' : 'absent'; }
    catch { return 'unknown'; }
  }
  async function scan() {
    if (!app.native) { detected = { codex: 'unknown', claude: 'unknown', antigravity: 'unknown', grok: 'unknown' }; return; }
    await Promise.all(providers.map(async (id) => { detected[id] = await probe(id, blank(id)); }));
  }
  /** Relance la détection du fournisseur choisi, avec l’exécutable et le profil saisis. */
  async function redetect() {
    if (!app.native) return;
    detected[provider] = 'checking';
    detected[provider] = await probe(provider, draft('probe'));
    rechecked = true;
  }
  // Changer l’exécutable ou le profil invalide le dernier résultat du fournisseur choisi.
  $effect(() => { provider; rechecked = false; copied = false; });
  $effect(() => { provider; hubContextRevision; hubSourceId = ''; });

  $effect(() => {
    hubContextRevision;
    const active = location === 'hub' && hubReady;
    let current = true;
    caps = null;
    capsError = '';
    installations = null;
    if (active) void backend.hubInstallations().then((result) => {
      if (current) installations = result;
    }).catch(async () => {
      try { const result = await backend.hubProviderCapabilities(); if (current) caps = result; } catch { /* Legacy Hub or unavailable. */ }
      if (current) capsError = tr('Ce Hub ne propose pas la préparation et la connexion intégrées. Mettez-le à jour pour ajouter ces fournisseurs depuis Desktop. Le parcours Codex existant reste disponible.', 'This Hub does not offer built-in preparation and sign-in. Update it to add these providers from Desktop. The existing Codex path stays available.');
    });
    return () => { current = false; };
  });
  $effect(() => {
    if (location !== 'hub' || !installations?.some((p) => p.status === 'installing')) return;
    let current = true;
    const timer = setTimeout(async () => {
      try { const rows = await backend.hubInstallations(); if (current) installations = rows; }
      catch (e) { if (current) error = errorMessage(e); }
    }, 3000);
    return () => { current = false; clearTimeout(timer); };
  });
  async function prepare() {
    busy = true; error = '';
    try { await backend.installHubProvider(provider); installations = await backend.hubInstallations(); }
    catch (e) { error = errorMessage(e); }
    finally { busy = false; }
  }

  function blank(id: ProviderId): Source {
    return { id: 'probe', label: providerOf(id).name, provider: id, enabled: true, binary: '', codex_home: null, profile_dir: null, hub_source_id: null };
  }
  function draft(id: string): Source {
    return { id, label: label.trim() || providerOf(provider).name, provider, enabled: true, binary: binary.trim(),
      codex_home: provider === 'codex' ? profile.trim() || null : null,
      profile_dir: provider === 'codex' ? null : profile.trim() || null, hub_source_id: hubSourceId || null };
  }
  async function copy() {
    try { await navigator.clipboard.writeText(connect[provider].command); copied = true; setTimeout(() => (copied = false), 1800); }
    catch { app.fail(tr('Copie impossible : sélectionnez la commande pour la copier.', 'Copy failed: select the command to copy it.')); }
  }
  async function create(event: SubmitEvent) {
    event.preventDefault();
    if (busy || unavailable || snapshot.read_only) return;
    busy = true; error = '';
    try {
      const id = crypto.randomUUID();
      const name = label.trim() || providerOf(provider).name;
      if (location === 'local') {
        app.snapshot = await backend.changeConfig({ kind: 'add_source', source: draft(id), hub_context_revision: snapshot.hub_context_revision }, snapshot.snapshot_revision);
        added?.(id, 'local');
        // Rien n’est encore lu : la carte de la source montre la suite (lecture, puis résultat).
        if (!embedded) app.notify(tr(`${name} ajoutée. Son état s’affiche dans la liste.`, `${name} added. Its status shows in the list.`));
      } else if (provider === 'codex') {
        deviceSource = await backend.createHubCodexSource(id, name);
        if (installations) { managedSource = {id, label: name, provider}; managedOpen = true; }
        else deviceOpen = true;
        added?.(id, 'hub');
      } else {
        await backend.createHubProviderSource(id, name, provider);
        managedSource = {id, label: name, provider}; managedOpen = true;
        added?.(id, 'hub');
      }
      if (location === 'hub') app.snapshot = await backend.testHub();
      label = '';
    } catch (e) { error = errorMessage(e); }
    finally { busy = false; }
  }
  const full = $derived(location === 'local' && snapshot.sources.length >= 32);
  const blocked = $derived(busy || unavailable || snapshot.read_only || full);
</script>

<form class="setup stack" class:panel={!embedded} onsubmit={create} aria-labelledby={embedded ? undefined : 'setup-title'} aria-label={embedded ? tr('Ajouter une source', 'Add a source') : undefined}>
  {#if !embedded}
    <div class="row spread wrap head">
      <h2 id="setup-title">{tr('Ajouter une source', 'Add a source')}</h2>
      {#if location === 'local'}
        <button class="btn quiet small" type="button" disabled={busy} onclick={() => (toHub ? toHub() : (location = 'hub'))}>{tr('Collecter plutôt avec le Hub', 'Collect with the Hub instead')}<Icon name="chevron" size={14} /></button>
      {:else}
        <button class="btn quiet small" type="button" disabled={busy} onclick={() => (location = 'local')}>{tr('Collecter sur cet ordinateur', 'Collect on this computer')}<Icon name="chevron" size={14} /></button>
      {/if}
    </div>
  {/if}

  <fieldset class="providers" disabled={busy}>
    <legend class="label">{tr('Fournisseur', 'Provider')}{location === 'hub' ? tr(' · collecte par le Hub', ' · collected by the Hub') : ''}</legend>
    {#each providers as id (id)}
      <label class="prov" class:sel={provider === id}>
        <input class="sr" type="radio" name="provider" value={id} bind:group={provider} />
        <ProviderMark provider={id} size={30} />
        <span class="prov-text">
          <strong>{providerOf(id).name}</strong>
          {#if location === 'local'}
            {#if detected[id] === 'found'}<span class="det ok">{tr('CLI trouvée', 'CLI found')}</span>
            {:else if detected[id] === 'absent'}<span class="det warn">{tr('CLI absente', 'CLI missing')}</span>
            {:else if detected[id] === 'checking'}<span class="det">{tr('Recherche…', 'Searching…')}</span>{/if}
          {/if}
        </span>
      </label>
    {/each}
  </fieldset>

  {#if location === 'hub'}
    <p class="faint small">{tr('Le Hub possède sa propre session et collecte même cet ordinateur éteint. Vos identifiants locaux ne sont pas transférés.', 'The Hub has its own session and collects even when this computer is off. Your local credentials are not transferred.')}</p>
    {#if !hubReady}<p class="callout warn small">{tr('Connectez et activez d’abord votre Hub dans les réglages Hub.', 'First connect and turn on your Hub in the Hub settings.')}</p>
    {:else}
      {#if capsError}<p class="callout warn small">{capsError}</p>
      {:else if installations === null}<p class="faint small" role="status">{tr('Vérification des capacités du Hub…', 'Checking the Hub’s capabilities…')}</p>
      {:else if installation?.status === 'ready'}<p class="callout ok small">{tr('CLI prête sur le Hub', 'CLI ready on the Hub')}{installation.version ? ` · ${installation.version}` : ''}{tr('. Vous pouvez connecter votre compte.', '. You can now connect your account.')}</p>
      {:else if installation?.status === 'installing'}<p class="callout small" role="status">{tr('Préparation sur le Hub… Vous pouvez fermer cette fenêtre ; l’installation continue.', 'Preparing on the Hub… You can close this window; the installation continues.')}</p>
      {:else if installation?.installable}
        <p class="faint small">{installation.status === 'failed' ? tr('La préparation a échoué. Vérifiez la connexion Internet et l’espace disponible sur le Hub, puis réessayez.', 'Preparation failed. Check the Internet connection and the free space on the Hub, then try again.') : tr('La CLI n’est pas encore installée. Le Hub téléchargera la version officielle vérifiée et la conservera dans son stockage.', 'The CLI is not installed yet. The Hub will download the verified official version and keep it in its storage.')}</p>
        <div><button class="btn" type="button" onclick={prepare} disabled={busy}>{installation.status === 'failed' ? tr('Réessayer la préparation', 'Try preparation again') : tr(`Préparer ${providerOf(provider).name} sur le Hub`, `Prepare ${providerOf(provider).name} on the Hub`)}</button></div>
      {:else}<p class="callout warn small">{tr('La préparation de ce fournisseur n’est pas disponible sur l’architecture de ce Hub.', 'Preparing this provider is not available on this Hub’s architecture.')}</p>{/if}
    {/if}
  {:else}
    <!-- Trois vérifications distinctes : CLI présente, compte connecté, quota lisible. Seule la première est connue avant la lecture. -->
    <ol class="checks" aria-label={tr('Vérifications', 'Checks')}>
      <li class="check">
        {#if found === 'found'}<span class="ico ok"><Icon name="check" size={14} /></span>
        {:else if found === 'absent'}<span class="ico warn"><Icon name="warn" size={14} /></span>
        {:else}<span class="ico idle" aria-hidden="true"></span>{/if}
        <div class="stack tight" role="status">
          {#if found === 'found'}<strong>CLI <span class="mono">{cli}</span> {tr('trouvée', 'found')}</strong>
          {:else if found === 'absent'}
            <strong>{tr('La CLI ', 'The CLI ')}<span class="mono">{cli}</span>{tr(' est introuvable sur cet ordinateur', ' is not found on this computer')}</strong>
            <span class="faint small">
              {rechecked ? tr('Toujours introuvable. ', 'Still not found. ') : ''}{tr('Vous venez de l’installer', 'Just installed it')}&nbsp;{tr('? Redémarrez Zanryo pour qu’il la voie, ou indiquez son chemin dans les options avancées.', '? Restart Zanryo so it can find it, or enter its path under advanced options.')}
            </span>
          {:else if found === 'checking'}<span class="muted">{tr('Recherche de la CLI ', 'Looking for the CLI ')}<span class="mono">{cli}</span>…</span>
          {:else}<span class="muted">CLI <span class="mono">{cli}</span>{tr(' : vérifiée lors de la première lecture.', ': checked on the first reading.')}</span>{/if}
        </div>
        {#if app.native && found !== 'found'}
          <button class="btn small" type="button" disabled={busy || found === 'checking'} onclick={redetect}><Icon name="refresh" size={14} />{tr('Redétecter', 'Detect again')}</button>
        {/if}
      </li>
      <li class="check">
        <span class="ico idle" aria-hidden="true"></span>
        <div class="stack tight">
          <span>{tr('Connexion au compte', 'Account sign-in')} <span class="faint small">{tr('· vérifiée lors de la première lecture', '· checked on the first reading')}</span></span>
          <span class="faint small">{connect[provider].text}</span>
          <span class="cmd">
            <code class="mono selectable">{connect[provider].command}</code>
            <button class="btn small quiet" type="button" onclick={copy} aria-label={tr(`Copier la commande ${connect[provider].command}`, `Copy the command ${connect[provider].command}`)}>
              <Icon name={copied ? 'check' : 'copy'} size={14} />{copied ? tr('Copié', 'Copied') : tr('Copier', 'Copy')}
            </button>
          </span>
          <details class="more"><summary>{tr('En savoir plus', 'Learn more')}</summary><p class="faint small">{connect[provider].more}</p></details>
        </div>
      </li>
      <li class="check">
        <span class="ico idle" aria-hidden="true"></span>
        <span>{tr('Quotas d’abonnement', 'Subscription quotas')} <span class="faint small">{tr('· vérifiés lors de la première lecture', '· checked on the first reading')}</span></span>
      </li>
    </ol>

    {#if provider === 'antigravity'}
      <p class="note small"><Icon name="info" size={15} /><span>{tr('L’IDE Antigravity ne suffit pas', 'The Antigravity IDE is not enough')}&nbsp;{tr(': Zanryo lit pour l’instant la CLI officielle ', ': for now Zanryo reads the official CLI ')}<span class="mono">agy</span>{tr(', qui s’installe à part.', ', which is installed separately.')}</span></p>
    {/if}
  {/if}

  <div class="name-row">
    <label class="field grow"><span class="label">{tr('Nom de la source', 'Source name')} <span class="faint">{tr('(facultatif)', '(optional)')}</span></span>
      <input class="input" bind:value={label} maxlength="120" placeholder={tr(`${providerOf(provider).name} perso`, `My ${providerOf(provider).name}`)} disabled={busy} />
    </label>
    {#if location === 'local'}
      <button class="btn quiet small adv" type="button" aria-expanded={advanced} onclick={() => (advanced = !advanced)}>
        {tr('Options avancées', 'Advanced options')}<span class="chev" class:open={advanced}><Icon name="chevron" size={14} /></span>
      </button>
    {/if}
  </div>

  {#if location === 'local'}
    {#if advanced}
      <div class="advanced stack">
        <label class="field"><span class="label">{tr('Exécutable natif', 'Native executable')}</span><input class="input mono" bind:value={binary} placeholder={tr('Découverte automatique', 'Automatic discovery')} disabled={busy} spellcheck="false" />
          <span class="hint">{tr('Chemin complet vers le vrai exécutable (pas un raccourci .cmd, .bat ou .ps1). Puis « Redétecter ».', 'Full path to the real executable (not a .cmd, .bat or .ps1 shortcut). Then “Detect again”.')}</span></label>
        <label class="field"><span class="label">{provider === 'codex' ? 'CODEX_HOME' : provider === 'claude' ? 'CLAUDE_CONFIG_DIR' : provider === 'grok' ? 'GROK_HOME' : tr('Répertoire HOME du profil', 'Profile HOME directory')}</span>
          <input class="input mono" bind:value={profile} placeholder={tr('Profil de cet ordinateur (chemin absolu facultatif)', 'This computer’s profile (optional absolute path)')} disabled={busy} spellcheck="false" />
        </label>
      </div>
    {/if}
    {#if matchingHubSources.length}
      <label class="field"><span class="label">{tr('Ce compte est-il déjà suivi par le Hub ?', 'Is this account already tracked by the Hub?')}</span>
        <select class="input" bind:value={hubSourceId} disabled={busy}>
          <option value="">{tr('Compte distinct — suivre les réglages de synchronisation', 'Separate account — follow the sync settings')}</option>
          {#each matchingHubSources as source}<option value={source.id}>{tr('Même compte que « ', 'Same account as “')}{source.label}{tr(' » — alertes sur le Hub', '” — alerts on the Hub')}</option>{/each}
        </select>
        <span class="hint">{tr('Pour le même compte, le Hub seul alerte. L’historique local reste disponible ; cette source ne sera pas synchronisée en double.', 'For the same account, only the Hub alerts. Local history stays available; this source will not be synced twice.')}</span>
      </label>
    {/if}
  {/if}

  {#if error}<p class="callout bad small selectable" role="alert">{error}</p>{/if}
  <div class="foot">
    {#if location === 'local'}
      <button class="btn primary" disabled={blocked || found === 'absent' || found === 'checking'}>
        <Icon name="plus" size={15} />{busy ? tr('En cours…', 'In progress…') : tr('Ajouter et lire mes quotas', 'Add and read my quotas')}
      </button>
      {#if found === 'absent'}
        <span class="faint small grow">{tr('Disponible dès que la CLI est trouvée.', 'Available as soon as the CLI is found.')}</span>
        <button class="btn quiet small" type="submit" disabled={blocked}>{tr('Ajouter quand même', 'Add anyway')}</button>
      {/if}
    {:else}
      <button class="btn primary" disabled={blocked}><Icon name="plus" size={15} />{busy ? tr('En cours…', 'In progress…') : tr('Ajouter et connecter le compte', 'Add and sign in the account')}</button>
    {/if}
  </div>
</form>

<HubSourceDialog bind:open={managedOpen} source={managedSource} />
<DeviceCode bind:open={deviceOpen} source={deviceSource} />

<style>
  .setup { gap: 16px; container-type: inline-size; }
  .head h2 { margin: 0; }
  /* 2 × 2 dans un formulaire étroit, une seule ligne de 4 dès qu’il y a la place : jamais 3 + 1. */
  .providers { border: 0; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 10px; }
  @container (min-width: 620px) { .providers { grid-template-columns: repeat(4, minmax(0, 1fr)); } }
  .providers legend { margin-bottom: 8px; padding: 0; }
  .prov { display: flex; align-items: center; gap: 10px; padding: 10px 12px; border-radius: var(--radius); border: 1px solid var(--line); background: var(--field); cursor: pointer; transition: border-color 0.14s, background 0.14s; min-width: 0; }
  .prov:hover { border-color: var(--line-2); }
  .prov.sel { border-color: var(--accent); box-shadow: 0 0 0 1px var(--accent); background: var(--accent-wash); }
  .prov:has(input:focus-visible) { outline: 2px solid var(--accent); outline-offset: 2px; }
  .prov-text { display: flex; flex-direction: column; min-width: 0; }
  .prov-text strong { font-size: 13px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .det { font-size: 11.5px; color: var(--text-3); }
  .det.ok { color: var(--ok); }
  .det.warn { color: var(--warn); }
  .sr { position: absolute; opacity: 0; width: 1px; height: 1px; pointer-events: none; }
  .checks { list-style: none; margin: 0; padding: 2px 14px; border: 1px solid var(--line); border-radius: var(--radius); background: var(--field); }
  .check { display: grid; grid-template-columns: 22px minmax(0, 1fr) auto; gap: 10px; align-items: start; padding: 12px 0; border-top: 1px solid var(--line); }
  .check:first-child { border-top: 0; }
  .tight { gap: 4px; }
  .ico { width: 20px; height: 20px; border-radius: 50%; display: grid; place-items: center; margin-top: 1px; }
  .ico.ok { color: var(--ok); background: color-mix(in srgb, var(--ok) 14%, transparent); }
  .ico.warn { color: var(--warn); background: color-mix(in srgb, var(--warn) 14%, transparent); }
  .ico.idle { border: 1.5px dashed var(--idle); width: 16px; height: 16px; margin: 3px 2px 0; }
  .cmd { display: inline-flex; align-items: center; gap: 8px; align-self: flex-start; max-width: 100%; margin-top: 2px; padding: 3px 4px 3px 10px; border: 1px solid var(--line); border-radius: var(--radius-sm); background: var(--surface); }
  .cmd code { color: var(--text); overflow-wrap: anywhere; }
  .more summary { cursor: pointer; color: var(--text-3); font-size: 11.5px; }
  .more summary:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; border-radius: 3px; }
  .more p { margin-top: 6px; max-width: 70ch; }
  .note { display: flex; gap: 10px; align-items: flex-start; color: var(--text-2); }
  .note :global(svg) { flex: none; margin-top: 2px; color: var(--info); }
  .name-row { display: flex; align-items: flex-end; gap: 14px; flex-wrap: wrap; }
  .grow { flex: 1; min-width: 220px; }
  .adv { margin-bottom: 4px; }
  .chev { display: inline-flex; transition: transform 0.22s var(--ease); }
  .chev.open { transform: rotate(90deg); }
  .advanced { padding: 14px 16px; border-radius: var(--radius-sm); background: var(--field); border: 1px solid var(--line); gap: 14px; }
  .foot { display: flex; align-items: center; gap: 12px; flex-wrap: wrap; padding-top: 14px; border-top: 1px solid var(--line); }
</style>
