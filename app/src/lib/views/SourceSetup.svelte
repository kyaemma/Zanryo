<script lang="ts">
  import { onMount } from 'svelte';
  import { backend, type ProviderId, type Source, type ProviderCapability, type ProviderInstallation } from '$lib/backend';
  import { app, errorMessage } from '$lib/store.svelte';
  import { hubConfigured } from '$lib/model';
  import { providerOf } from '$lib/providers';
  import Icon from '$lib/ui/Icon.svelte';
  import DeviceCode from './DeviceCode.svelte';
  import HubSourceDialog from './HubSourceDialog.svelte';

  let { target = 'local', added }: { target?: 'local' | 'hub'; added?: (id: string, target: 'local' | 'hub') => void } = $props();
  let location = $state<'local' | 'hub'>('local');
  onMount(() => { location = target; });
  let provider = $state<ProviderId>('codex');
  let label = $state('');
  let binary = $state('');
  let profile = $state('');
  let advanced = $state(false);
  let hubSourceId = $state('');
  let busy = $state(false);
  let error = $state('');
  let availability = $state('');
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
  const instructions: Record<ProviderId, string> = {
    codex: 'Connectez la CLI officielle avec codex login sur cet ordinateur.',
    claude: 'Connectez Claude Code avec claude auth login --claudeai. Une version proposant des quotas structurés récents est nécessaire ; un cache sans preuve de fraîcheur sera refusé.',
    antigravity: 'Installez la CLI officielle agy puis connectez-la directement. La lecture /usage exige une version compatible et les commandes slash activées. L’identité du compte n’est pas fournie par cette méthode.',
    grok: 'Connectez Grok Build avec grok login --device-auth. Seul le quota inclus dans l’abonnement est suivi ; les crédits achetés et l’API xAI restent distincts.',
  };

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
  $effect(() => { provider; binary; profile; availability = ''; });
  $effect(() => { provider; hubSourceId = ''; });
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

  function draft(id: string): Source {
    return { id, label: label.trim() || providerOf(provider).name, provider, enabled: true, binary: binary.trim(),
      codex_home: provider === 'codex' ? profile.trim() || null : null,
      profile_dir: provider === 'codex' ? null : profile.trim() || null, hub_source_id: hubSourceId || null };
  }
  async function check() {
    busy = true; error = '';
    try { availability = (await backend.providerAvailability(draft('probe'))).message; }
    catch (e) { error = errorMessage(e); }
    finally { busy = false; }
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
        app.notify('Source enregistrée. Première lecture en cours.');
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
</script>

<form class="panel stack" onsubmit={create}>
  <h2>Ajouter une source</h2>
  <div class="choices">
    <label class="field"><span class="label">Fournisseur</span>
      <select class="input" bind:value={provider} disabled={busy}>
        {#each providers as id}<option value={id}>{providerOf(id).name}</option>{/each}
      </select>
    </label>
    <label class="field"><span class="label">Collecte</span>
      <select class="input" bind:value={location} disabled={busy}>
        <option value="local">Cet ordinateur</option><option value="hub">Mon Hub</option>
      </select>
    </label>
  </div>
  <p class="faint small">{location === 'local' ? instructions[provider] : 'Le Hub possède sa propre session et collecte même cet ordinateur éteint. Vos identifiants locaux ne sont pas transférés.'}</p>
  {#if location === 'hub'}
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
  {/if}
  <label class="field"><span class="label">Nom de la source</span>
    <input class="input" bind:value={label} maxlength="120" placeholder={`${providerOf(provider).name} perso`} disabled={busy} />
  </label>
  {#if location === 'local'}
    {#if matchingHubSources.length}
      <label class="field"><span class="label">Ce compte est-il déjà suivi par le Hub ?</span>
        <select class="input" bind:value={hubSourceId} disabled={busy}>
          <option value="">Compte distinct — suivre les réglages de synchronisation</option>
          {#each matchingHubSources as source}<option value={source.id}>Même compte que « {source.label} » — alertes sur le Hub</option>{/each}
        </select>
        <span class="hint">Pour le même compte, le Hub seul alerte. L’historique local reste disponible ; cette source ne sera pas synchronisée en double.</span>
      </label>
    {/if}
    <button class="btn quiet small" type="button" aria-expanded={advanced} onclick={() => advanced = !advanced}>Options avancées</button>
    {#if advanced}
      <label class="field"><span class="label">Exécutable natif</span><input class="input mono" bind:value={binary} placeholder="Découverte automatique" disabled={busy} /></label>
      <label class="field"><span class="label">{provider === 'codex' ? 'CODEX_HOME' : provider === 'claude' ? 'CLAUDE_CONFIG_DIR' : provider === 'grok' ? 'GROK_HOME' : 'Répertoire HOME du profil'}</span>
        <input class="input mono" bind:value={profile} placeholder="Profil de cet ordinateur (chemin absolu facultatif)" disabled={busy} />
      </label>
    {/if}
    <div><button class="btn small" type="button" onclick={check} disabled={busy}>Vérifier la CLI</button></div>
    {#if availability}<p class="faint small" role="status">{availability}</p>{/if}
  {/if}
  {#if error}<p class="callout bad small selectable" role="alert">{error}</p>{/if}
  <div><button class="btn primary" disabled={busy || unavailable || snapshot.read_only || (location === 'local' && snapshot.sources.length >= 32)}>
    <Icon name="plus" size={15} />{busy ? 'En cours…' : location === 'local' ? 'Ajouter et lire mes quotas' : 'Ajouter et connecter le compte'}
  </button></div>
</form>

<HubSourceDialog bind:open={managedOpen} source={managedSource} />
<DeviceCode bind:open={deviceOpen} source={deviceSource} />

<style>
  .choices { display: grid; grid-template-columns: repeat(auto-fit, minmax(180px, 1fr)); gap: 14px; }
</style>
