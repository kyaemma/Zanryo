<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { flip } from 'svelte/animate';
  import { backend, type ProviderId, type ProviderInstallation } from '$lib/backend';
  import { app } from '$lib/store.svelte';
  import { ago } from '$lib/format';
  import { renamer } from '$lib/rename.svelte';
  import { hubConfigured, remoteSources, type QuotaSource } from '$lib/model';
  import { providerOf } from '$lib/providers';
  import { supportedCodexSources } from '$lib/hubCapabilities';
  import { hubFlows } from '$lib/hubFlow.svelte';
  import { drop, dur } from '$lib/motion';
  import { tr } from '$lib/i18n.svelte';
  import FillRing from '$lib/ui/FillRing.svelte';
  import Icon from '$lib/ui/Icon.svelte';
  import ProviderMark from '$lib/ui/ProviderMark.svelte';
  import RemoveSource from '$lib/ui/RemoveSource.svelte';
  import StatusChip from '$lib/ui/StatusChip.svelte';
  import DeviceCode from './DeviceCode.svelte';
  import HubFlowCard from './HubFlowCard.svelte';
  import HubSourceDialog from './HubSourceDialog.svelte';

  /** Onglet « Mon Hub » de la page Sources : ajouter une source au Hub et suivre les existantes. */
  let { connect }: { connect: () => void } = $props();

  const snapshot = $derived(app.snapshot!);
  const ready = $derived(hubConfigured(snapshot));
  const flowIds = $derived(hubFlows.ids);
  const managed = $derived(remoteSources(snapshot).filter((s) => s.origin === 'hub' && !flowIds.has(s.id)));
  const providers: ProviderId[] = ['codex', 'claude', 'antigravity', 'grok'];

  // Hub sans préparation intégrée (ancienne version) : seul Codex s’ajoute, par le parcours historique.
  let installations = $state<ProviderInstallation[] | null>(null);
  let integrated = $state(true);
  $effect(() => {
    const active = ready;
    void snapshot.hub_revision;
    let current = true;
    if (active)
      void backend
        .hubInstallations()
        .then((rows) => {
          if (current) (installations = rows), (integrated = true);
        })
        .catch(() => {
          if (current) integrated = false;
        });
    return () => {
      current = false;
    };
  });
  const usable = (id: ProviderId) => (integrated ? installations?.find((i) => i.provider === id)?.status !== 'unsupported' : id === 'codex');

  let provider = $state<ProviderId>('codex');

  /** Nom par défaut : celui du fournisseur, numéroté s’il est déjà pris sur ce Hub. */
  function nameFor(id: ProviderId): string {
    const taken = new Set([...remoteSources(snapshot).map((s) => s.label), ...hubFlows.items.map((f) => f.label)]);
    const base = providerOf(id).name;
    for (let n = 1; ; n++) {
      const candidate = n === 1 ? base : `${base} ${n}`;
      if (!taken.has(candidate)) return candidate;
    }
  }
  function add() {
    if (!usable(provider) || snapshot.read_only) return;
    hubFlows.start(provider, nameFor(provider));
  }

  // Sources Codex historiques : autorisées par l’ancien parcours tant que le Hub ne gère pas les autres.
  let legacy = $state<string[]>([]);
  $effect(() => {
    const sources = managed;
    let current = true;
    if (ready && !integrated)
      void supportedCodexSources(sources, backend.getHubCodexSource).then((ids) => {
        if (current) legacy = ids;
      });
    return () => {
      current = false;
    };
  });

  let managedOpen = $state(false);
  let managedSource = $state<{ id: string; label: string; provider: ProviderId } | null>(null);
  let deviceOpen = $state(false);
  let deviceSource = $state<{ id: string; label: string } | null>(null);
  async function manage(source: QuotaSource) {
    const result = await app.run('hub-manage', () => backend.managedSource(source.id));
    if (result) {
      managedSource = { id: source.id, label: source.label, provider: result.value.provider };
      managedOpen = true;
    }
  }

  type Entry = { key: string; flow?: (typeof hubFlows.items)[number]; source?: QuotaSource };
  const entries = $derived<Entry[]>([...hubFlows.items.map((flow) => ({ key: flow.key, flow })), ...managed.map((source) => ({ key: source.key, source }))]);

  // Seules les cartes arrivées après l’ouverture de l’onglet descendent ; la liste initiale est posée.
  let mounted = $state(false);
  onMount(() => (mounted = true));
  // Une source arrivée au bout rejoint la liste ordinaire quand on quitte la page.
  onDestroy(() => hubFlows.settle());
</script>

{#if !ready}
  <div class="panel flat stack">
    <h3>{tr('Connectez votre Hub', 'Connect your Hub')}</h3>
    <p class="muted small">{tr('Le Hub collecte vos quotas même lorsque ce PC est éteint.', 'The Hub collects your quotas even when this PC is off.')}</p>
    <div class="row"><button class="btn primary" type="button" onclick={connect}>{tr('Connecter un Hub', 'Connect a Hub')}</button></div>
  </div>
{:else}
  <div class="stack page">
    {#if snapshot.remote.error}
      <p class="callout warn selectable" role="alert"><Icon name="warn" size={16} /><span>{snapshot.remote.error}</span></p>
    {/if}

    <form
      class="adder"
      onsubmit={(e) => {
        e.preventDefault();
        add();
      }}
    >
      <fieldset class="opts" disabled={snapshot.read_only}>
        <legend class="sr">{tr('Fournisseur à ajouter', 'Provider to add')}</legend>
        {#each providers as id (id)}
          <label class="opt" class:sel={provider === id} class:off={!usable(id)}>
            <input class="sr" type="radio" name="hub-provider" value={id} bind:group={provider} disabled={!usable(id)} />
            <ProviderMark provider={id} size={24} />{providerOf(id).name}
          </label>
        {/each}
      </fieldset>
      <button class="btn primary" disabled={!usable(provider) || snapshot.read_only}><Icon name="plus" size={15} />{tr('Ajouter', 'Add')}</button>
    </form>

    <div class="list">
      {#each entries as entry (entry.key)}
        <div class="item" in:drop={{ duration: mounted ? 460 : 0 }} animate:flip={{ duration: dur(320) }}>
          {#if entry.flow}
            <HubFlowCard flow={entry.flow} />
          {:else if entry.source}
            {@const source = entry.source}
            <article class="src">
              <ProviderMark provider={source.provider} size={34} />
              <div class="who">
                <strong class="selectable">{source.label}</strong>
                <span class="faint small">
                  {#if source.hubLabel}« {source.hubLabel} » {tr('sur le Hub', 'on the Hub')} · {/if}{source.observedAt ? tr(`Lu ${ago(source.observedAt, app.now)}`, `Read ${ago(source.observedAt, app.now)}`) : tr('Aucune mesure', 'No measurement')}
                </span>
              </div>
              {#if source.gauges.length}
                <div class="minis" style:--tone={providerOf(source.provider).tone}>
                  {#each source.gauges.slice(0, 3) as gauge (gauge.key)}
                    <FillRing {gauge} health={source.health} now={app.now} size={30} />
                  {/each}
                </div>
              {/if}
              <StatusChip health={source.health} />
              <div class="acts">
                <button class="btn quiet small" type="button" aria-label={tr(`Renommer ${source.label}`, `Rename ${source.label}`)} title={tr('Renommer', 'Rename')} onclick={() => renamer.start(source)}><Icon name="edit" size={14} /></button>
                <RemoveSource {source} />
                {#if integrated}
                  <button class="btn small" type="button" onclick={() => manage(source)}>{tr('Gérer', 'Manage')}</button>
                {:else if legacy.includes(source.id)}
                  <button class="btn small" type="button" onclick={() => ((deviceSource = { id: source.id, label: source.label }), (deviceOpen = true))}><Icon name="key" size={14} />{tr('Autoriser', 'Authorize')}</button>
                {/if}
              </div>
            </article>
          {/if}
        </div>
      {:else}
        <p class="faint small empty">{tr('Choisissez un fournisseur puis « Ajouter » : le Hub installe sa CLI, vous connectez le compte, il collecte ensuite seul.', 'Choose a provider, then “Add”: the Hub installs its CLI, you connect the account, and it then collects on its own.')}</p>
      {/each}
    </div>
  </div>
{/if}

<HubSourceDialog bind:open={managedOpen} source={managedSource} />
<DeviceCode bind:open={deviceOpen} source={deviceSource} />

<style>
  .page {
    gap: 16px;
  }
  .adder {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 10px 10px 12px;
    border: 1px dashed var(--line-2);
    border-radius: var(--radius);
    flex-wrap: wrap;
  }
  .opts {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
    flex: 1;
    border: 0;
    margin: 0;
    padding: 0;
    min-width: 0;
  }
  .opt {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 5px 13px 5px 5px;
    border: 1px solid var(--line);
    border-radius: 999px;
    background: var(--field);
    cursor: pointer;
    font-weight: 600;
    font-size: 13px;
    color: var(--text-2);
    transition:
      border-color 0.14s,
      background 0.14s,
      color 0.14s;
  }
  .opt:hover {
    border-color: var(--line-2);
    color: var(--text);
  }
  .opt.sel {
    border-color: var(--accent);
    background: var(--accent-wash);
    color: var(--text);
  }
  .opt.off {
    opacity: 0.45;
    cursor: not-allowed;
  }
  .opt:has(input:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    opacity: 0;
    pointer-events: none;
    overflow: hidden;
  }
  .list {
    display: flex;
    flex-direction: column;
  }
  /* L’espacement est une marge : il se déplie avec la carte qui arrive. */
  .item {
    margin-bottom: 10px;
  }
  .src {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 12px 14px 12px 16px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    flex-wrap: wrap;
  }
  .who {
    flex: 1;
    min-width: 160px;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .who strong {
    font-size: 14px;
  }
  .minis {
    display: flex;
    gap: 18px;
    flex-wrap: wrap;
  }
  .acts {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .empty {
    margin: 4px 2px;
    max-width: 62ch;
  }
</style>
