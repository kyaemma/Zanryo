<script lang="ts">
  import { backend } from '$lib/backend';
  import { app } from '$lib/store.svelte';
  import { ago, slug } from '$lib/format';
  import { renamer } from '$lib/rename.svelte';
  import { hubConfigured, remoteSources, type QuotaSource } from '$lib/model';
  import { providerOf } from '$lib/providers';
  import { supportedCodexSources } from '$lib/hubCapabilities';
  import Icon from '$lib/ui/Icon.svelte';
  import StatusChip from '$lib/ui/StatusChip.svelte';
  import DeviceCode from './DeviceCode.svelte';
  import type { HubTab } from '$lib/nav';

  let { goto }: { goto: (tab: HubTab) => void } = $props();

  const snapshot = $derived(app.snapshot!);
  const ready = $derived(hubConfigured(snapshot));
  const managed = $derived(remoteSources(snapshot).filter((s) => s.origin === 'hub'));

  // La liste ne distingue pas les collecteurs legacy des sources administrables.
  let capabilities = $state<{ snapshot: typeof snapshot | null; ids: string[] }>({ snapshot: null, ids: [] });
  $effect(() => {
    const currentSnapshot = snapshot;
    const sources = managed;
    let current = true;
    capabilities = { snapshot: currentSnapshot, ids: [] };
    if (ready) {
      void supportedCodexSources(sources, backend.getHubCodexSource).then((ids) => {
        if (current) capabilities = { snapshot: currentSnapshot, ids };
      });
    }
    return () => { current = false; };
  });

  let label = $state('');
  let id = $state('');
  let idTouched = $state(false);
  let advanced = $state(false);
  let creating = $state(false);

  let panelOpen = $state(false);
  let panelSource = $state<{ id: string; label: string } | null>(null);

  const suggested = $derived(slug(label));
  const effectiveId = $derived(idTouched ? id.trim() : suggested);
  const labelBytes = $derived(new TextEncoder().encode(label).length);
  const labelOk = $derived(label !== '' && label === label.trim() && labelBytes <= 120 && !/\p{Cc}/u.test(label));
  const idOk = $derived(/^[A-Za-z0-9._-]{1,64}$/.test(effectiveId) && effectiveId !== '.' && effectiveId !== '..');
  const taken = $derived(managed.some((s) => s.id === effectiveId));

  function authorize(source: Pick<QuotaSource, 'id' | 'label'>) {
    panelSource = { id: source.id, label: source.label };
    panelOpen = true;
  }

  async function create(event: SubmitEvent) {
    event.preventDefault();
    creating = true;
    const created = await app.run('hub-create', () => backend.createHubCodexSource(effectiveId, label));
    if (!created) {
      creating = false;
      return;
    }
    // La source Hub apparaît dans le cache distant après une consultation.
    await app.run('hub-test', async () => (app.snapshot = await backend.testHub()));
    creating = false;
    app.notify('Source créée sur le Hub. Il reste à autoriser le compte Codex.');
    label = '';
    id = '';
    idTouched = false;
    advanced = false;
    authorize(created.value);
  }
</script>

<div class="stack">
  {#if !ready}
    <div class="panel flat stack">
      <h3>Connectez d’abord votre Hub</h3>
      <p class="muted small">Les sources gérées par le Hub demandent une adresse activée et une clé valides.</p>
      <div class="row"><button class="btn primary" type="button" onclick={() => goto('connection')}>Ouvrir la connexion</button></div>
    </div>
  {:else}
    <div class="callout">
      <Icon name="info" size={16} />
      <span>
        Une source <strong>gérée par le Hub</strong> est collectée par le Hub lui-même, sans ce PC. Les sources Codex compatibles
        peuvent être autorisées depuis votre navigateur avec un code ; le Hub garde ensuite l’accès de son côté.
      </span>
    </div>

    <section class="stack" aria-labelledby="hs-list">
      <h2 id="hs-list">Sources collectées par le Hub</h2>
      {#if managed.length === 0}
        <div class="panel flat">
          <p class="muted small">Aucune source gérée par le Hub pour l’instant. Créez-en une ci-dessous.</p>
        </div>
      {/if}
      {#each managed as source (source.key)}
        <article class="panel row-card">
          <div class="grow stack" style="gap: 3px">
            <h3 class="selectable">{source.label}</h3>
            <p class="faint small">
              <span class="mono selectable">{source.id}</span> · {providerOf(source.provider).name} ·
              {#if source.hubLabel}nom Hub « {source.hubLabel} » ·{/if}
              {#if source.observedAt}dernière mesure {ago(source.observedAt, app.now)}{:else}aucune mesure reçue{/if}
            </p>
          </div>
          <StatusChip health={source.health} />
          <button class="btn quiet small" type="button" aria-label={`Renommer ${source.label}`} onclick={() => renamer.start(source)}>
            <Icon name="edit" size={14} />Renommer
          </button>
          {#if capabilities.snapshot === snapshot && capabilities.ids.includes(source.id)}
            <button class="btn small" type="button" onclick={() => authorize(source)}>
              <Icon name="key" size={14} />Autorisation du compte
            </button>
          {/if}
        </article>
      {/each}
      <p class="faint small">
        Renommer ne change que l’affichage dans Zanryo, sur cet ordinateur : le Hub et vos autres appareils gardent le libellé d’origine.
        Zanryo ne peut pas supprimer une source du Hub, déconnecter un compte ni forcer un renouvellement : ces actions n’existent
        pas encore côté Hub.
      </p>
    </section>

    <form class="panel stack" onsubmit={create}>
      <div class="stack" style="gap: 3px">
        <h2>Nouvelle source Codex sur le Hub</h2>
        <p class="faint small">Étape 1 : nommer la source. Étape 2 : autoriser le compte avec un code.</p>
      </div>
      <label class="field">
        <span class="label">Libellé</span>
        <input class="input" bind:value={label} maxlength="120" placeholder="Codex perso" required />
        {#if label && !labelOk}<span class="hint">1 à 120 octets, sans espace en début ou fin.</span>{/if}
      </label>
      <div>
        <button class="btn quiet small" type="button" aria-expanded={advanced} onclick={() => (advanced = !advanced)}>
          <span class="chev" class:open={advanced}><Icon name="chevron" size={14} /></span>Identifiant technique
        </button>
        {#if !advanced && effectiveId}<span class="faint small mono idprev"> {effectiveId}</span>{/if}
      </div>
      {#if advanced}
        <label class="field">
          <span class="label">Identifiant</span>
          <input
            class="input mono"
            value={effectiveId}
            oninput={(e) => {
              idTouched = true;
              id = e.currentTarget.value;
            }}
            maxlength="64"
            spellcheck="false"
          />
          <span class="hint">Lettres, chiffres, point, tiret ou souligné (64 max). Il ne pourra plus changer.</span>
        </label>
      {/if}
      {#if taken}<p class="callout warn small"><Icon name="warn" size={15} /><span>Une source du Hub utilise déjà cet identifiant.</span></p>{/if}
      <div class="row">
        <button class="btn primary" disabled={!labelOk || !idOk || taken || creating || snapshot.hub_busy}>
          <Icon name="plus" size={15} />{creating ? 'Création…' : 'Créer et autoriser'}
        </button>
      </div>
    </form>
  {/if}
</div>

<DeviceCode bind:open={panelOpen} source={panelSource} />

<style>
  .row-card {
    display: flex;
    align-items: center;
    gap: 16px;
    flex-wrap: wrap;
  }
  .chev {
    display: inline-flex;
    transition: transform 0.22s var(--ease);
  }
  .chev.open {
    transform: rotate(90deg);
  }
  .idprev {
    margin-left: 6px;
  }
</style>
