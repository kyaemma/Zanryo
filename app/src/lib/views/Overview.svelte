<script lang="ts">
  import { backend } from '$lib/backend';
  import { app } from '$lib/store.svelte';
  import { ago, plural } from '$lib/format';
  import { hubConfigured, localSources, remoteSources, summaryLine, tally } from '$lib/model';
  import { collectableIds, isRefreshing, refreshAll, refreshing, refreshLocal, rereadHub } from '$lib/refresh';
  import Icon from '$lib/ui/Icon.svelte';
  import RefreshButton from '$lib/ui/RefreshButton.svelte';
  import SourcePanel from '$lib/ui/SourcePanel.svelte';
  import type { View } from '$lib/nav';

  let { go }: { go: (view: View) => void } = $props();

  const snapshot = $derived(app.snapshot!);
  const local = $derived(localSources(snapshot));
  const remote = $derived(remoteSources(snapshot));
  const managed = $derived(remote.filter((s) => s.origin === 'hub'));
  const synced = $derived(remote.filter((s) => s.origin === 'client'));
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
          <strong class="headline">{summary.headline}</strong>
          {#each summary.parts as part (part.health)}
            <span class="part {part.health}">{part.text}</span>
          {/each}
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
          Zanryo lit les quotas de votre abonnement Codex <strong>depuis cet ordinateur</strong>, sans rien envoyer
          ailleurs. Un Hub est facultatif.
        </p>
      </div>
      <div class="row wrap">
        <button class="btn primary" type="button" onclick={() => go('sources')}><Icon name="plus" size={15} />Ajouter une source locale</button>
        <button class="btn quiet" type="button" onclick={() => go('hub')}>Connecter un Hub (facultatif)</button>
      </div>
    </section>
  {/if}

  {#if local.length > 0 || (total === 0 && hubUrlSet)}
    <section class="group" aria-labelledby="g-local">
      <div class="group-head">
        <h2 id="g-local">Sur cet ordinateur</h2>
        <p class="faint small grow">Lecture seule de votre session Codex · {plural(snapshot.history_count, 'mesure conservée', 'mesures conservées')}</p>
        {#if local.length > 0}
          <RefreshButton
            quiet
            small
            label="Collecter"
            busyLabel="Collecte…"
            doneLabel="Collecté"
            busy={!!app.busy[refreshing.local]}
            flash={app.flash[refreshing.local]}
            disabled={busy || !canCollect}
            hint="Lance une nouvelle lecture de votre session Codex sur cet ordinateur."
            onclick={refreshLocal}
          />
        {/if}
      </div>
      <div class="cards">
      {#each local as source (source.key)}
        <SourcePanel {source} now={app.now}>
          {#snippet actions()}
            {#if source.health !== 'disabled'}
              <button
                class="btn quiet small"
                type="button"
                aria-label={`Actualiser ${source.label}`}
                disabled={source.collecting || snapshot.read_only || busy || app.busy[`refresh:${source.id}`]}
                onclick={() => refreshOne(source.id)}
              >
                <Icon name="refresh" size={15} />
              </button>
            {/if}
          {/snippet}
          {#snippet footer()}
            <span>dernier essai {ago(source.lastAttempt, app.now)}</span>
          {/snippet}
        </SourcePanel>
      {/each}
      </div>
      {#if local.length === 0}
        <p class="muted">Aucune source locale. <button class="link" type="button" onclick={() => go('sources')}>En ajouter une</button>.</p>
      {/if}
    </section>
  {/if}

  <section class="group" aria-labelledby="g-hub">
    <div class="group-head">
      <h2 id="g-hub">Via le Hub</h2>
      {#if hubReady}
        <p class="faint small grow">Consulté {ago(snapshot.remote.checked_at, app.now)} · relit ce que le Hub a déjà collecté</p>
        <RefreshButton
          quiet
          small
          label="Relire le Hub"
          busyLabel="Lecture…"
          doneLabel="Relu"
          busy={!!app.busy[refreshing.hub] || snapshot.hub_busy}
          flash={app.flash[refreshing.hub]}
          disabled={busy}
          hint="Relit les données déjà collectées par le Hub. Cela ne force pas Claude ni Codex à interroger le fournisseur côté serveur."
          onclick={rereadHub}
        />
      {/if}
    </div>

    {#if !hubReady}
      <div class="hub-off">
        <Icon name="hub" size={18} />
        <p class="small grow">
          <strong>Hub facultatif.</strong>
          <span class="muted">
            {#if !hubUrlSet}
              Un Hub auto-hébergé collecte vos quotas en continu et alerte même PC éteint ; Zanryo fonctionne très bien sans lui.
            {:else if !snapshot.config.hub.enabled}
              Configuré mais désactivé : ses sources n’apparaissent pas ici.
            {:else}
              Activé, mais aucune clé n’est enregistrée pour cette session.
            {/if}
          </span>
        </p>
        <button class="btn small" type="button" onclick={() => go('hub')}>{hubUrlSet ? 'Ouvrir le Hub' : 'Configurer'}</button>
      </div>
    {:else}
      {#if snapshot.remote.error}
        <p class="callout warn selectable" role="alert">
          <Icon name="warn" size={16} />
          <span>{snapshot.remote.error}{remote.length > 0 ? ' Les valeurs du Hub affichées sont les dernières connues.' : ''} La collecte locale reste indépendante.</span>
        </p>
      {/if}

      {#if managed.length > 0}
        <h3 class="sub">Collectes autonomes du Hub</h3>
        <div class="cards">
          {#each managed as source (source.key)}
            <SourcePanel {source} now={app.now} />
          {/each}
        </div>
      {/if}

      {#if synced.length > 0}
        <h3 class="sub">Relevés synchronisés depuis un Desktop</h3>
        <p class="faint small note">
          Ces relevés sont transmis par un Desktop (client-reported, non vérifiés par le Hub). Ce ne sont pas des collecteurs
          autonomes et Zanryo ne les fusionne pas avec vos sources locales : sans identité vérifiée, un même compte peut
          apparaître deux fois.
        </p>
        <div class="cards">
          {#each synced as source (source.key)}
            <SourcePanel {source} now={app.now} />
          {/each}
        </div>
      {/if}

      {#if remote.length === 0 && !snapshot.remote.error}
        <div class="panel flat hub-empty">
          <div class="stack" style="gap: 6px">
            <h3>Le Hub ne connaît encore aucune source</h3>
            <p class="muted small">Créez une source Codex gérée par le Hub, ou activez la synchronisation de vos relevés locaux.</p>
          </div>
          <button class="btn" type="button" onclick={() => go('hub')}>Ouvrir le Hub</button>
        </div>
      {/if}
    {/if}
  </section>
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
  /* Bilan : le nombre de sources en titre, puis le détail en texte seul. La couleur ne s'applique
     qu'aux états à traiter ; « à jour » reste neutre pour ne pas multiplier les repères verts. */
  .headline {
    color: var(--text);
    font-weight: 600;
  }
  .part {
    color: var(--text-2);
  }
  .headline:not(:last-child)::after,
  .part:not(:last-child)::after {
    content: '·';
    margin-left: 10px;
    color: var(--text-3);
  }
  .part.stale {
    color: var(--warn);
  }
  .part.error {
    color: var(--bad);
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
  .group-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }
  .sub {
    margin-top: 6px;
    color: var(--text-2);
    font-weight: 600;
  }
  .note {
    margin-top: -8px;
    max-width: 70ch;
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
  .link {
    appearance: none;
    border: 0;
    background: none;
    padding: 0;
    margin-left: 6px;
    font: inherit;
    color: var(--accent);
    text-decoration: underline;
    text-underline-offset: 3px;
    cursor: pointer;
  }
  .link:hover:not(:disabled) {
    color: var(--accent-hi);
  }
  .link:disabled {
    opacity: 0.5;
    cursor: default;
  }
  @media (max-width: 640px) {
    .hub-off {
      flex-wrap: wrap;
    }
  }
</style>
