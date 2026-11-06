<script lang="ts">
  import { backend, type HubProviderSource } from '$lib/backend';
  import { app } from '$lib/store.svelte';
  import { ago } from '$lib/format';
  import { renamer } from '$lib/rename.svelte';
  import { hubConfigured, remoteSources, type QuotaSource } from '$lib/model';
  import { providerOf } from '$lib/providers';
  import { supportedCodexSources } from '$lib/hubCapabilities';
  import Icon from '$lib/ui/Icon.svelte';
  import StatusChip from '$lib/ui/StatusChip.svelte';
  import DeviceCode from './DeviceCode.svelte';
  import SourceSetup from './SourceSetup.svelte';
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

  let panelOpen = $state(false);
  let panelSource = $state<{ id: string; label: string } | null>(null);
  let providerDetail = $state<HubProviderSource | null>(null);
  async function inspectProvider(id: string, test = false) {
    const result = await app.run('hub-provider', () => backend.hubProviderSource(id, test));
    if (result) providerDetail = result.value;
    if (test) await app.run('hub-test', async () => app.snapshot = await backend.testHub());
  }

  function authorize(source: Pick<QuotaSource, 'id' | 'label'>) {
    panelSource = { id: source.id, label: source.label };
    panelOpen = true;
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
          {#if source.provider !== 'codex'}
            <button class="btn small" type="button" onclick={() => inspectProvider(source.id)}>Configuration et test</button>
          {/if}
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

    <SourceSetup target="hub" />
  {/if}
</div>

{#if providerDetail}
  <section class="panel stack">
    <h3>{providerDetail.label} — session du Hub</h3>
    <p class="faint small">Exécutez dans un terminal du Hub sous son utilisateur, puis suivez la connexion officielle du fournisseur.</p>
    <pre class="command selectable">{providerDetail.login_command}</pre>
    {#if providerDetail.error}<p class="callout warn small">{providerDetail.error}</p>
    {:else}<p class="faint small">{providerDetail.enabled ? 'Collecte autonome activée.' : 'En attente de connexion et de premier test réussi.'}</p>{/if}
    <div class="row"><button class="btn primary" disabled={app.busy['hub-provider']} onclick={() => inspectProvider(providerDetail!.id, true)}>Tester les quotas</button><button class="btn quiet" onclick={() => providerDetail = null}>Fermer</button></div>
  </section>
{/if}
<DeviceCode bind:open={panelOpen} source={panelSource} />

<style>
  .row-card {
    display: flex;
    align-items: center;
    gap: 16px;
    flex-wrap: wrap;
  }
  .command { white-space: pre-wrap; overflow-wrap: anywhere; font-size: 12px; }
</style>
