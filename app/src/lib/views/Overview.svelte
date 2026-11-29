<script lang="ts">
  import { backend } from '$lib/backend';
  import { app } from '$lib/store.svelte';
  import { ago, plural } from '$lib/format';
  import { hubConfigured, localSources, shownRemote, summaryLine, tally } from '$lib/model';
  import { prefs } from '$lib/prefs.svelte';
  import { collectableIds, isRefreshing, refreshAll, refreshing } from '$lib/refresh';
  import GlobalStatus from '$lib/ui/GlobalStatus.svelte';
  import Icon from '$lib/ui/Icon.svelte';
  import RefreshButton from '$lib/ui/RefreshButton.svelte';
  import SourcePanel from '$lib/ui/SourcePanel.svelte';
  import { masonry } from '$lib/masonry';
  import type { View } from '$lib/nav';

  let { go }: { go: (view: View) => void } = $props();

  const snapshot = $derived(app.snapshot!);
  const local = $derived(localSources(snapshot));
  // Sans Hub prêt, ses sources ne sont pas montrées. Les relevés de ce PC envoyés au Hub doublent ses
  // cartes locales : écartés ; ceux d’autres ordinateurs seulement sur demande.
  const remote = $derived(hubConfigured(snapshot) ? shownRemote(snapshot, prefs.otherDesktops) : []);
  // Fournisseur par fournisseur, ce PC d’abord : Claude local et Claude du Hub restent côte à côte.
  const order = ['codex', 'claude', 'antigravity', 'grok'];
  const rank = (p: string) => (order.indexOf(p) + order.length + 1) % (order.length + 1);
  const all = $derived(
    [...local, ...remote].sort((a, b) => rank(a.provider) - rank(b.provider) || (a.origin === 'local' ? 0 : 1) - (b.origin === 'local' ? 0 : 1) || a.label.localeCompare(b.label, 'fr')),
  );
  const hubUrlSet = $derived(snapshot.config.hub.url !== '');
  const hubReady = $derived(hubConfigured(snapshot));
  const canCollect = $derived(collectableIds().length > 0);

  const summary = $derived(summaryLine(tally([...local, ...remote])));
  const total = $derived(local.length + remote.length);
  const busy = $derived(isRefreshing());

  const refreshOne = (id: string) =>
    app.run(`refresh:${id}`, async () => (app.snapshot = await backend.refresh(id)));
</script>

<div class="stack page">
  <header class="head">
    <div class="stack tight">
      <span class="eyebrow">Aperçu</span>
      <h1>Ce qu’il vous reste</h1>
      <p class="muted lede" aria-live="polite">
        {#if total === 0}
          Rien à surveiller pour l’instant.
        {:else}
          <GlobalStatus line={summary} />
        {/if}
      </p>
    </div>
    {#if local.length > 0 || hubReady}
      <div class="stack tight actions">
        <RefreshButton
          label="Tout actualiser"
          busyLabel="Actualisation…"
          doneLabel="Actualisé"
          busy={!!app.busy[refreshing.all]}
          flash={app.flash[refreshing.all]}
          disabled={busy || (!canCollect && !hubReady)}
          hint="Relance la collecte des sources locales, puis relit les données déjà collectées par le Hub."
          onclick={refreshAll}
        />
      </div>
    {/if}
  </header>

  {#if total === 0 && !hubUrlSet}
    <section class="panel welcome">
      <div class="stack" style="gap: 10px">
        <h2 class="big">Rien n’est encore configuré</h2>
        <p class="muted">
          Zanryo lit les quotas de vos abonnements (Codex, Claude Code, Antigravity, Grok Build) <strong>depuis cet ordinateur</strong>
          et vous alerte tant qu’il tourne. Un Hub peut prendre le relais quand ce PC est éteint.
        </p>
      </div>
      <div class="row wrap">
        <button class="btn primary" type="button" onclick={() => go('sources')}><Icon name="plus" size={15} />Ajouter une source</button>
        <button class="btn quiet" type="button" onclick={() => go('hub')}>Connecter un Hub</button>
      </div>
    </section>
  {/if}

  {#if total > 0 || hubUrlSet}
    <section class="group" aria-label="Vos sources">
      {#if total > 0}
        <!-- Une seule grille : l’origine se lit sur l’écusson de chaque carte, cette ligne en donne la clé. -->
        <p class="legend faint small">
          <span class="key"><span class="badge"><Icon name="desktop" size={11} /></span>{plural(local.length, 'sur ce PC', 'sur ce PC')}</span>
          {#if hubReady}
            <span class="key"><span class="badge hub"><Icon name="hub" size={11} /></span>{plural(remote.length, 'via le Hub', 'via le Hub')}</span>
            <span>Hub consulté {ago(snapshot.remote.checked_at, app.now)}</span>
          {/if}
        </p>
      {/if}

      {#if hubReady && snapshot.remote.error}
        <p class="callout warn selectable" role="alert">
          <Icon name="warn" size={16} />
          <span>{snapshot.remote.error}{remote.length > 0 ? ' Les valeurs du Hub affichées sont les dernières connues.' : ''} La collecte locale reste indépendante.</span>
        </p>
      {/if}

      {#if all.length > 0}
        <div class="cards" use:masonry>
          {#each all as source (source.key)}
            <SourcePanel {source} now={app.now}>
              {#snippet actions()}
                {#if source.origin === 'local' && source.health !== 'disabled'}
                  <button
                    class="btn quiet small"
                    type="button"
                    aria-label={`Actualiser ${source.label}`}
                    title="Actualiser"
                    disabled={source.collecting || snapshot.read_only || busy || app.busy[`refresh:${source.id}`]}
                    onclick={() => refreshOne(source.id)}
                  >
                    <Icon name="refresh" size={15} />
                  </button>
                {/if}
              {/snippet}
            </SourcePanel>
          {/each}
        </div>
      {/if}

      {#if hubReady && remote.length === 0 && !snapshot.remote.error}
        <div class="panel flat hub-empty">
          <div class="stack" style="gap: 6px">
            <h3>Le Hub ne suit encore aucune source</h3>
            <p class="muted small">Il collecte même lorsque ce PC est éteint.</p>
          </div>
          <button class="btn" type="button" onclick={() => go('sources')}><Icon name="plus" size={15} />Ajouter une source</button>
        </div>
      {/if}

      {#if !hubReady}
        <div class="hub-off">
          <Icon name="hub" size={18} />
          <p class="small grow stack hub-text">
            {#if !hubUrlSet}
              <strong>Hub non connecté</strong>
              <span class="muted">Ajoutez un Hub pour une collecte continue, même lorsque ce PC est éteint.</span>
            {:else if !snapshot.config.hub.enabled}
              <strong>Hub désactivé</strong>
              <span class="muted">Ses sources n’apparaissent pas ici tant qu’il est désactivé.</span>
            {:else}
              <strong>Hub sans clé</strong>
              <span class="muted">Aucune clé n’est enregistrée pour cette session.</span>
            {/if}
          </p>
          <button class="btn small" type="button" onclick={() => go('hub')}>{hubUrlSet ? 'Ouvrir le Hub' : 'Configurer'}</button>
        </div>
      {/if}
    </section>
  {/if}
</div>

<style>
  .page {
    gap: 28px;
  }
  .head {
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
    gap: 16px;
    flex-wrap: wrap;
  }
  .tight {
    gap: 4px;
  }
  .lede {
    min-height: 21px;
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 10px;
  }
  .actions {
    align-items: flex-end;
  }
  .welcome {
    display: flex;
    flex-direction: column;
    gap: 22px;
    padding: 28px;
    max-width: 640px;
  }
  .big {
    font: 600 22px/1.25 var(--font-display);
    letter-spacing: -0.01em;
  }
  /* Une carte seule occupe la largeur (jauges en lignes) ; à plusieurs, deux colonnes compactes. */
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 380px), 1fr));
    gap: 14px;
    align-items: start;
  }
  .group {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .legend {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 18px;
    margin: 0;
  }
  .key {
    display: inline-flex;
    align-items: center;
    gap: 7px;
  }
  .badge {
    width: 19px;
    height: 19px;
    border-radius: 50%;
    display: inline-grid;
    place-items: center;
    background: var(--surface-2);
    color: var(--text-2);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .badge.hub {
    color: var(--accent-hi);
    background: color-mix(in srgb, var(--accent) 18%, var(--surface-2));
    box-shadow: inset 0 0 0 1px var(--accent-line);
  }
  /* Hub non configuré : une simple ligne, pour que les quotas gardent la vedette. */
  .hub-off {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 8px 8px 14px;
    border: 1px dashed var(--line-2);
    border-radius: var(--radius);
    color: var(--text-3);
  }
  .hub-off p strong {
    color: var(--text);
    font-weight: 600;
  }
  .hub-text {
    gap: 2px;
  }

  .hub-off :global(svg) {
    flex: none;
  }
  .hub-empty {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 18px;
    flex-wrap: wrap;
  }



  @media (max-width: 640px) {
    .hub-off {
      flex-wrap: wrap;
    }
  }
</style>
