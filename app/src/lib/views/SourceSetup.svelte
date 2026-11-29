<script lang="ts">
  import { onMount } from 'svelte';
  import { backend, type ProviderId, type Source, type ProviderCapability, type ProviderInstallation } from '$lib/backend';
  import { app, errorMessage } from '$lib/store.svelte';
  import { hubConfigured } from '$lib/model';
  import { providerOf } from '$lib/providers';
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
  const hubReady = $derived(hubConfigured(snapshot));
  const matchingHubSources = $derived(snapshot.remote.sources.filter((s) => s.origin === 'hub' && s.provider === provider));
  const providers: ProviderId[] = ['codex', 'claude', 'antigravity', 'grok'];
  const installation = $derived(installations?.find((c) => c.provider === provider));
  const unavailable = $derived(location === 'hub' && (!hubReady || (installations ? installation?.status !== 'ready' : provider !== 'codex')));

  /** Connexion à faire une fois dans la CLI officielle : une phrase, une commande. */
  const connect: Record<ProviderId, { text: string; command: string; more: string }> = {
    codex: {
      text: 'Connectez-vous une fois avec votre abonnement, dans un terminal :',
      command: 'codex login',
      more: 'Zanryo lit ensuite la session de la CLI en lecture seule ; il ne voit jamais votre mot de passe.',
    },
    claude: {
      text: 'Connectez-vous une fois avec votre abonnement, dans un terminal :',
      command: 'claude auth login --claudeai',
      more: 'Une version récente de Claude Code, qui fournit des quotas structurés, est nécessaire ; un cache sans preuve de fraîcheur est refusé. Une clé API ne remplace pas la connexion à l’abonnement.',
    },
    antigravity: {
      text: 'Lancez agy une fois dans un terminal, ouvrez l’adresse affichée, puis collez le code d’autorisation :',
      command: 'agy',
      more: 'La lecture /usage exige agy 1.1.11 ou plus récent et les commandes slash activées. L’identité du compte n’est pas fournie par cette méthode.',
    },
    grok: {
      text: 'Connectez-vous une fois avec votre abonnement, dans un terminal :',
      command: 'grok login --device-auth',
      more: 'Seul le quota inclus dans l’abonnement est suivi ; les crédits achetés et l’API xAI restent distincts.',
    },
  };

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
  $effect(() => { provider; hubSourceId = ''; });

  $effect(() => {
    const active = location === 'hub' && hubReady;
    let current = true;
    caps = null;
    capsError = '';
    installations = null;
    if (active) void backend.hubInstallations().then((result) => {
      if (current) installations = result;
    }).catch(async () => {
      try { const result = await backend.hubProviderCapabilities(); if (current) caps = result; } catch { /* Legacy Hub or unavailable. */ }
      if (current) capsError = 'Ce Hub ne propose pas la préparation et la connexion intégrées. Mettez-le à jour pour ajouter ces fournisseurs depuis Desktop. Le parcours Codex existant reste disponible.';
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
    catch { app.fail('Copie impossible : sélectionnez la commande pour la copier.'); }
  }
  async function create(event: SubmitEvent) {
    event.preventDefault();
    if (busy || unavailable || snapshot.read_only) return;
    busy = true; error = '';
    try {
      const id = crypto.randomUUID();
      const name = label.trim() || providerOf(provider).name;
      if (location === 'local') {
        const config = structuredClone($state.snapshot(snapshot.config));
        config.sources.push(draft(id));
        app.snapshot = await backend.saveConfig(config);
        added?.(id, 'local');
        // Rien n’est encore lu : la carte de la source montre la suite (lecture, puis résultat).
        if (!embedded) app.notify(`${name} ajoutée. Son état s’affiche dans la liste.`);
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

<form class="setup stack" class:panel={!embedded} onsubmit={create} aria-labelledby={embedded ? undefined : 'setup-title'} aria-label={embedded ? 'Ajouter une source' : undefined}>
  {#if !embedded}
    <div class="row spread wrap head">
      <h2 id="setup-title">Ajouter une source</h2>
      {#if location === 'local'}
        <button class="btn quiet small" type="button" disabled={busy} onclick={() => (toHub ? toHub() : (location = 'hub'))}>Collecter plutôt avec le Hub<Icon name="chevron" size={14} /></button>
      {:else}
        <button class="btn quiet small" type="button" disabled={busy} onclick={() => (location = 'local')}>Collecter sur cet ordinateur<Icon name="chevron" size={14} /></button>
      {/if}
    </div>
  {/if}

  <fieldset class="providers" disabled={busy}>
    <legend class="label">Fournisseur{location === 'hub' ? ' · collecte par le Hub' : ''}</legend>
    {#each providers as id (id)}
      <label class="prov" class:sel={provider === id}>
        <input class="sr" type="radio" name="provider" value={id} bind:group={provider} />
        <ProviderMark provider={id} size={30} />
        <span class="prov-text">
          <strong>{providerOf(id).name}</strong>
          {#if location === 'local'}
            {#if detected[id] === 'found'}<span class="det ok">CLI trouvée</span>
            {:else if detected[id] === 'absent'}<span class="det warn">CLI absente</span>
            {:else if detected[id] === 'checking'}<span class="det">Recherche…</span>{/if}
          {/if}
        </span>
      </label>
    {/each}
  </fieldset>

  {#if location === 'hub'}
    <p class="faint small">Le Hub possède sa propre session et collecte même cet ordinateur éteint. Vos identifiants locaux ne sont pas transférés.</p>
    {#if !hubReady}<p class="callout warn small">Connectez et activez d’abord votre Hub dans les réglages Hub.</p>
    {:else}
      {#if capsError}<p class="callout warn small">{capsError}</p>
      {:else if installations === null}<p class="faint small" role="status">Vérification des capacités du Hub…</p>
      {:else if installation?.status === 'ready'}<p class="callout ok small">CLI prête sur le Hub{installation.version ? ` · ${installation.version}` : ''}. Vous pouvez connecter votre compte.</p>
      {:else if installation?.status === 'installing'}<p class="callout small" role="status">Préparation sur le Hub… Vous pouvez fermer cette fenêtre ; l’installation continue.</p>
      {:else if installation?.installable}
        <p class="faint small">{installation.status === 'failed' ? 'La préparation a échoué. Vérifiez la connexion Internet et l’espace disponible sur le Hub, puis réessayez.' : 'La CLI n’est pas encore installée. Le Hub téléchargera la version officielle vérifiée et la conservera dans son stockage.'}</p>
        <div><button class="btn" type="button" onclick={prepare} disabled={busy}>{installation.status === 'failed' ? 'Réessayer la préparation' : `Préparer ${providerOf(provider).name} sur le Hub`}</button></div>
      {:else}<p class="callout warn small">La préparation de ce fournisseur n’est pas disponible sur l’architecture de ce Hub.</p>{/if}
    {/if}
  {:else}
    <!-- Trois vérifications distinctes : CLI présente, compte connecté, quota lisible. Seule la première est connue avant la lecture. -->
    <ol class="checks" aria-label="Vérifications">
      <li class="check">
        {#if found === 'found'}<span class="ico ok"><Icon name="check" size={14} /></span>
        {:else if found === 'absent'}<span class="ico warn"><Icon name="warn" size={14} /></span>
        {:else}<span class="ico idle" aria-hidden="true"></span>{/if}
        <div class="stack tight" role="status">
          {#if found === 'found'}<strong>CLI <span class="mono">{cli}</span> trouvée</strong>
          {:else if found === 'absent'}
            <strong>La CLI <span class="mono">{cli}</span> est introuvable sur cet ordinateur</strong>
            <span class="faint small">
              {rechecked ? 'Toujours introuvable. ' : ''}Vous venez de l’installer&nbsp;? Redémarrez Zanryo pour qu’il la voie, ou indiquez son chemin dans les options avancées.
            </span>
          {:else if found === 'checking'}<span class="muted">Recherche de la CLI <span class="mono">{cli}</span>…</span>
          {:else}<span class="muted">CLI <span class="mono">{cli}</span> : vérifiée lors de la première lecture.</span>{/if}
        </div>
        {#if app.native && found !== 'found'}
          <button class="btn small" type="button" disabled={busy || found === 'checking'} onclick={redetect}><Icon name="refresh" size={14} />Redétecter</button>
        {/if}
      </li>
      <li class="check">
        <span class="ico idle" aria-hidden="true"></span>
        <div class="stack tight">
          <span>Connexion au compte <span class="faint small">· vérifiée lors de la première lecture</span></span>
          <span class="faint small">{connect[provider].text}</span>
          <span class="cmd">
            <code class="mono selectable">{connect[provider].command}</code>
            <button class="btn small quiet" type="button" onclick={copy} aria-label={`Copier la commande ${connect[provider].command}`}>
              <Icon name={copied ? 'check' : 'copy'} size={14} />{copied ? 'Copié' : 'Copier'}
            </button>
          </span>
          <details class="more"><summary>En savoir plus</summary><p class="faint small">{connect[provider].more}</p></details>
        </div>
      </li>
      <li class="check">
        <span class="ico idle" aria-hidden="true"></span>
        <span>Quotas d’abonnement <span class="faint small">· vérifiés lors de la première lecture</span></span>
      </li>
    </ol>

    {#if provider === 'antigravity'}
      <p class="note small"><Icon name="info" size={15} /><span>L’IDE Antigravity ne suffit pas&nbsp;: Zanryo lit pour l’instant la CLI officielle <span class="mono">agy</span>, qui s’installe à part.</span></p>
    {/if}
  {/if}

  <div class="name-row">
    <label class="field grow"><span class="label">Nom de la source <span class="faint">(facultatif)</span></span>
      <input class="input" bind:value={label} maxlength="120" placeholder={`${providerOf(provider).name} perso`} disabled={busy} />
    </label>
    {#if location === 'local'}
      <button class="btn quiet small adv" type="button" aria-expanded={advanced} onclick={() => (advanced = !advanced)}>
        Options avancées<span class="chev" class:open={advanced}><Icon name="chevron" size={14} /></span>
      </button>
    {/if}
  </div>

  {#if location === 'local'}
    {#if advanced}
      <div class="advanced stack">
        <label class="field"><span class="label">Exécutable natif</span><input class="input mono" bind:value={binary} placeholder="Découverte automatique" disabled={busy} spellcheck="false" />
          <span class="hint">Chemin complet vers le vrai exécutable (pas un raccourci .cmd, .bat ou .ps1). Puis « Redétecter ».</span></label>
        <label class="field"><span class="label">{provider === 'codex' ? 'CODEX_HOME' : provider === 'claude' ? 'CLAUDE_CONFIG_DIR' : provider === 'grok' ? 'GROK_HOME' : 'Répertoire HOME du profil'}</span>
          <input class="input mono" bind:value={profile} placeholder="Profil de cet ordinateur (chemin absolu facultatif)" disabled={busy} spellcheck="false" />
        </label>
      </div>
    {/if}
    {#if matchingHubSources.length}
      <label class="field"><span class="label">Ce compte est-il déjà suivi par le Hub ?</span>
        <select class="input" bind:value={hubSourceId} disabled={busy}>
          <option value="">Compte distinct — suivre les réglages de synchronisation</option>
          {#each matchingHubSources as source}<option value={source.id}>Même compte que « {source.label} » — alertes sur le Hub</option>{/each}
        </select>
        <span class="hint">Pour le même compte, le Hub seul alerte. L’historique local reste disponible ; cette source ne sera pas synchronisée en double.</span>
      </label>
    {/if}
  {/if}

  {#if error}<p class="callout bad small selectable" role="alert">{error}</p>{/if}
  <div class="foot">
    {#if location === 'local'}
      <button class="btn primary" disabled={blocked || found === 'absent' || found === 'checking'}>
        <Icon name="plus" size={15} />{busy ? 'En cours…' : 'Ajouter et lire mes quotas'}
      </button>
      {#if found === 'absent'}
        <span class="faint small grow">Disponible dès que la CLI est trouvée.</span>
        <button class="btn quiet small" type="submit" disabled={blocked}>Ajouter quand même</button>
      {/if}
    {:else}
      <button class="btn primary" disabled={blocked}><Icon name="plus" size={15} />{busy ? 'En cours…' : 'Ajouter et connecter le compte'}</button>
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
