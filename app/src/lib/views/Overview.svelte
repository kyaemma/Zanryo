<script lang="ts">
  import { backend } from '$lib/backend';
  import { app } from '$lib/store.svelte';
  import { ago, plural } from '$lib/format';
  import { hubConfigured, localSources, remoteSources, type Health } from '$lib/model';
  import Icon from '$lib/ui/Icon.svelte';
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
  const canRefresh = $derived(!snapshot.read_only && local.some((s) => s.health !== 'disabled' && !s.collecting));

  const counts = $derived.by(() => {
    const tally: Record<Health, number> = { fresh: 0, stale: 0, missing: 0, error: 0, disabled: 0 };
    for (const s of [...local, ...remote]) tally[s.health]++;
    return tally;
  });
  const summary = $derived(
    [
      counts.fresh && plural(counts.fresh, 'fraîche', 'fraîches'),
      counts.stale && plural(counts.stale, 'périmée', 'périmées'),
      counts.missing && plural(counts.missing, 'sans mesure', 'sans mesure'),
      counts.error && plural(counts.error, 'en erreur', 'en erreur'),
      counts.disabled && plural(counts.disabled, 'désactivée', 'désactivées'),
    ].filter(Boolean),
  );
  const total = $derived(local.length + remote.length);

  async function refreshAll() {
    await app.run(
      'refresh-all',
      async () => {
        for (const s of local) {
          if (s.health === 'disabled' || s.collecting) continue;
          app.snapshot = await backend.refresh(s.id);
        }
      },
      'Collecte terminée.',
    );
  }
  const refreshOne = (id: string) =>
    app.run(`refresh:${id}`, async () => (app.snapshot = await backend.refresh(id)));
  const refreshHub = () =>
    app.run('hub-test', async () => (app.snapshot = await backend.testHub()), 'Données du Hub actualisées.');
</script>

<div class="stack page">
  <header class="head">
    <div class="stack tight">
      <span class="eyebrow">Aperçu</span>
      <h1>Ce qu’il vous reste</h1>
      <p class="muted lede">
        {#if total === 0}
          Rien à surveiller pour l’instant.
        {:else}
          {summary.join(' · ')}
        {/if}
      </p>
    </div>
    {#if local.length > 0}
      <button class="btn" type="button" disabled={!canRefresh || app.busy['refresh-all']} onclick={refreshAll}>
        <Icon name="refresh" size={15} />
        {app.busy['refresh-all'] ? 'Collecte…' : 'Tout actualiser'}
      </button>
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
        <p class="faint small">Lecture seule de votre session Codex · {plural(snapshot.history_count, 'mesure conservée', 'mesures conservées')}</p>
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
                disabled={source.collecting || snapshot.read_only || app.busy[`refresh:${source.id}`]}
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
        <p class="faint small">
          Consulté {ago(snapshot.remote.checked_at, app.now)}
          <button class="link" type="button" disabled={snapshot.hub_busy || app.busy['hub-test']} onclick={refreshHub}>Actualiser</button>
        </p>
      {/if}
    </div>

    {#if !hubReady}
      <div class="panel flat hub-off">
        <div class="stack" style="gap: 6px">
          <h3>Le Hub est facultatif</h3>
          <p class="muted small">
            {#if !hubUrlSet}
              Un Hub auto-hébergé collecte vos quotas en continu et envoie des alertes même PC éteint. Zanryo fonctionne
              très bien sans lui.
            {:else if !snapshot.config.hub.enabled}
              Le Hub est configuré mais désactivé : ses sources n’apparaissent pas ici.
            {:else}
              Le Hub est activé mais aucune clé n’est enregistrée pour cette session.
            {/if}
          </p>
        </div>
        <button class="btn" type="button" onclick={() => go('hub')}>{hubUrlSet ? 'Ouvrir le Hub' : 'Configurer le Hub'}</button>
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
        <div class="panel flat hub-off">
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
  }
  .welcome {
    display: flex;
    flex-direction: column;
    gap: 22px;
    padding: 28px;
    max-width: 640px;
  }
  .big {
    font: 300 24px/1.25 var(--font-display);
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
  .hub-off {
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
    color: var(--rose);
    text-decoration: underline;
    text-underline-offset: 3px;
    cursor: pointer;
  }
  .link:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
