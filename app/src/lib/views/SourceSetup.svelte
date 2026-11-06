<script lang="ts">
  import { onMount } from 'svelte';
  import { backend, type ProviderId, type Source, type ProviderCapability, type HubProviderSource } from '$lib/backend';
  import { app, errorMessage } from '$lib/store.svelte';
  import { hubConfigured } from '$lib/model';
  import { providerOf } from '$lib/providers';
  import Icon from '$lib/ui/Icon.svelte';
  import DeviceCode from './DeviceCode.svelte';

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
  let remote = $state<HubProviderSource | null>(null);
  let deviceOpen = $state(false);
  let deviceSource = $state<{ id: string; label: string } | null>(null);
  const snapshot = $derived(app.snapshot!);
  const hubReady = $derived(hubConfigured(snapshot));
  const matchingHubSources = $derived(snapshot.remote.sources.filter((s) => s.origin === 'hub' && s.provider === provider));
  const providers: ProviderId[] = ['codex', 'claude', 'antigravity', 'grok'];
  const capability = $derived(caps?.find((c) => c.provider === provider));
  const unavailable = $derived(location === 'hub' && (!hubReady || (provider !== 'codex' && !capability?.available)));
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
    if (active) void backend.hubProviderCapabilities().then((result) => {
      if (current) caps = result;
    }).catch(() => {
      if (current) capsError = 'Ce Hub ne fournit pas les nouvelles capacités, ou il est inaccessible. Le parcours Codex existant reste disponible.';
    });
    return () => { current = false; };
  });
  $effect(() => { provider; binary; profile; availability = ''; });
  $effect(() => { provider; hubSourceId = ''; });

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
    busy = true; error = ''; remote = null;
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
        deviceOpen = true;
        added?.(id, 'hub');
      } else {
        remote = await backend.createHubProviderSource(id, name, provider);
        added?.(id, 'hub');
      }
      if (location === 'hub') app.snapshot = await backend.testHub();
      label = '';
    } catch (e) { error = errorMessage(e); }
    finally { busy = false; }
  }
  async function testRemote() {
    if (!remote || busy) return;
    busy = true; error = '';
    try {
      remote = await backend.hubProviderSource(remote.id, true);
      app.snapshot = await backend.testHub();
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
    {:else if provider !== 'codex'}
      {#if capsError}<p class="callout warn small">{capsError}</p>
      {:else if caps === null}<p class="faint small" role="status">Vérification des capacités du Hub…</p>
      {:else if !capability?.available}<p class="callout warn small">CLI absente du Hub ou fournisseur non pris en charge. L’opérateur doit installer la CLI et configurer son chemin.</p>
      {:else}<p class="faint small">CLI trouvée. La connexion s’effectue directement dans un terminal du Hub ; Zanryo prépare le profil et teste ensuite les quotas.</p>{/if}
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
    <Icon name="plus" size={15} />{busy ? 'En cours…' : location === 'local' ? 'Ajouter et lire mes quotas' : 'Préparer la source Hub'}
  </button></div>
</form>

{#if remote}
  <section class="panel stack" aria-label="Connexion au fournisseur sur le Hub">
    <h3>{remote.label} — connexion sur le Hub</h3>
    <p class="faint small">Dans un terminal SSH, sous le même utilisateur que le Hub, exécutez cette commande. Suivez les instructions du fournisseur dans ce terminal et votre navigateur. Ne collez aucun code ou jeton dans Zanryo.</p>
    <pre class="command selectable">{remote.login_command}</pre>
    <p class="faint small">Cette commande est fournie par votre Hub. Elle n’est pas exécutée par Desktop.</p>
    {#if remote.error}<p class="callout warn small">{remote.error}</p>
    {:else if remote.enabled}<p class="callout small">Quotas reçus. La collecte autonome est activée sur le Hub.</p>
    {:else}<p class="faint small">Collecte automatique en attente d’un premier test réussi.</p>{/if}
    <div><button class="btn primary" type="button" onclick={testRemote} disabled={busy}>Tester la connexion et les quotas</button></div>
  </section>
{/if}
<DeviceCode bind:open={deviceOpen} source={deviceSource} />

<style>
  .choices { display: grid; grid-template-columns: repeat(auto-fit, minmax(180px, 1fr)); gap: 14px; }
  .command { white-space: pre-wrap; overflow-wrap: anywhere; padding: 12px; background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius); font-size: 12px; }
</style>
