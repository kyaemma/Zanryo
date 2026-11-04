<script lang="ts">
  import { untrack } from 'svelte';
  import { backend, type Activity, type ActivityKind } from '$lib/backend';
  import { app, errorMessage } from '$lib/store.svelte';
  import { hubConfigured } from '$lib/model';
  import { clock, percent, windowLength } from '$lib/format';
  import type { View } from '$lib/nav';
  import Icon from '$lib/ui/Icon.svelte';
  let { go }: { go: (view: View) => void } = $props();
  let scope = $state<'desktop' | 'hub'>('desktop');
  let data = $state<Activity | null>(null);
  let loading = $state(false);
  let problem = $state('');
  let unavailable = $state(false);
  let source = $state('');
  let category = $state<'all' | 'quota' | 'collection'>('all');
  let generation = 0;
  const snapshot = $derived(app.snapshot!);
  const ready = $derived(scope === 'desktop' || hubConfigured(snapshot));
  const sources = $derived(scope === 'desktop' ? snapshot.config.sources : snapshot.remote.sources);
  const stamp = $derived(scope === 'desktop' ? snapshot.sources.map(s => `${s.source.id}:${s.last_attempt}`).join('|') : snapshot.remote.checked_at);
  const titles: Record<ActivityKind, string> = { threshold: 'Seuil atteint', exhausted: 'Quota épuisé', recovery: 'Retour sous le seuil', collection_failed: 'Collecte échouée', collection_restored: 'Collecte rétablie' };
  const events = $derived((data?.events ?? []).filter(e => (!source || e.source_id === source) && (category === 'all' || (category === 'collection') === e.kind.startsWith('collection_'))).slice().reverse());
  const names = $derived(new Map(sources.map(s => [s.id, s.label])));
  const options = $derived([...new Set((data?.events ?? []).map(e => e.source_id))]);
  const name = (id: string) => names.get(id) ?? `Source retirée · ${id.slice(0, 8)}`;
  const date = (at: string) => new Date(at).toLocaleDateString('fr-FR', { weekday: 'long', day: 'numeric', month: 'long' });
  async function load(clear = false) {
    const token = ++generation;
    if (clear) { data = null; source = ''; }
    loading = true; problem = ''; unavailable = false;
    try {
      if (scope === 'hub') {
        const settings = await backend.getHubAlertSettings();
        if (token !== generation) return;
        if (!settings.activity_supported) { unavailable = true; return; }
      }
      const result = await (scope === 'desktop' ? backend.localActivity() : backend.hubActivity());
      if (token === generation) data = result;
    } catch (e) { if (token === generation) problem = errorMessage(e); }
    finally { if (token === generation) loading = false; }
  }
  $effect(() => {
    void scope; void snapshot.hub_revision;
    const connected = ready;
    untrack(() => { generation++; data = null; problem = ''; source = ''; if (connected) void load(true); });
    return () => { generation++; };
  });
  $effect(() => { void stamp; untrack(() => { if (data && !loading && ready) void load(); }); });
</script>

<div class="stack page">
  <header><span class="eyebrow">Activité</span><h1>Ce qui a changé.</h1><p class="muted">Les moments utiles, enregistrés à la collecte.</p></header>
  <div class="toolbar">
    <div class="scopes" aria-label="Origine de la chronologie"><button class="btn" class:primary={scope === 'desktop'} aria-pressed={scope === 'desktop'} type="button" onclick={() => scope = 'desktop'}><Icon name="desktop" size={15} />Cet ordinateur</button><button class="btn" class:primary={scope === 'hub'} aria-pressed={scope === 'hub'} type="button" onclick={() => scope = 'hub'}><Icon name="hub" size={15} />Votre Hub</button></div>
    <button class="btn quiet small" type="button" disabled={loading || !ready} onclick={() => load()}><Icon name="refresh" size={14} />{loading ? 'Lecture…' : 'Relire'}</button>
  </div>
  <p class="faint small context">{scope === 'desktop' ? 'Chronologie partielle : uniquement les collectes réalisées pendant que Zanryo fonctionne sur ce PC. Aucun événement n’est reconstruit pour les périodes où il était éteint.' : 'Événements enregistrés par le Hub, y compris lorsque ce PC était éteint. Les mesures synchronisées conservent leur horodatage de collecte.'} Ces événements ne prouvent pas qu’une notification a été envoyée.</p>
  {#if !ready}
    <section class="panel empty"><h2>Le Hub n’est pas connecté</h2><p class="muted small">La chronologie locale reste disponible sans serveur.</p><button class="btn" type="button" onclick={() => go('hub')}>Connecter le Hub</button></section>
  {:else if unavailable}
    <section class="panel empty"><h2>Chronologie indisponible sur ce Hub</h2><p class="muted small">Cette version ne publie pas d’événements persistants. Une mise à jour du Hub est nécessaire ; aucun événement n’est déduit de son cache.</p></section>
  {:else}
    {#if problem}<p class="callout warn" role="alert">{problem}{data ? ' La dernière lecture reste affichée.' : ''}</p>{/if}
    {#if !data && loading}<p class="muted" role="status">Lecture de la chronologie…</p>{/if}
    {#if data}
      <section class="panel journal">
        <div class="filters"><label class="field"><span class="label">Source</span><select class="input" bind:value={source}><option value="">Toutes les sources</option>{#each options as id}<option value={id}>{name(id)}</option>{/each}</select></label><label class="field"><span class="label">Événements</span><select class="input" bind:value={category}><option value="all">Tous</option><option value="quota">Quotas</option><option value="collection">Collecte</option></select></label></div>
        {#if events.length === 0}<div class="empty"><h2>Rien à signaler pour l’instant</h2><p class="muted small">{data.events.length ? 'Aucun événement ne correspond à ces filtres.' : 'Les prochaines transitions observées apparaîtront ici. L’historique antérieur à cette fonction n’est pas reconstruit.'}</p></div>{/if}
        <ol>
          {#each events as event, i (event.id)}
            {@const good = event.kind === 'recovery' || event.kind === 'collection_restored'}
            <li>
              {#if i === 0 || date(events[i - 1].at) !== date(event.at)}<p class="day">{date(event.at)}</p>{/if}
              <article class:good class:bad={event.kind === 'exhausted'}>
                <div class="marker"><Icon name={good ? 'check' : event.kind === 'collection_failed' ? 'warn' : 'bell'} size={15} /></div>
                <div class="entry"><div class="entry-head"><h3>{titles[event.kind]}</h3><time datetime={event.at} title={clock(event.at)}>{new Date(event.at).toLocaleTimeString('fr-FR', { hour: '2-digit', minute: '2-digit' })}</time></div><p class="source">{name(event.source_id)}{#if event.minutes} · {windowLength(event.minutes)}{/if}</p>
                  {#if event.used !== null}<p class="detail">{percent(event.used)} % utilisé{#if event.threshold !== null} · seuil {percent(event.threshold)} %{/if}{#if event.bucket}<span class="mono"> · {event.bucket} / {event.window}</span>{/if}</p>{/if}
                  {#if event.account}<p class="account">Compte {event.account.slice(0, 8)} · identité pseudonyme</p>{/if}
                </div>
              </article>
            </li>
          {/each}
        </ol>
        <p class="faint small retention">Au plus 500 événements sur 30 jours.{#if data.started_at}{' '}Enregistrement commencé le {clock(data.started_at)}.{/if}</p>
      </section>
    {/if}
  {/if}
</div>

<style>
  .page { gap: 22px; }
  header { display: flex; flex-direction: column; gap: 8px; }
  .toolbar, .scopes { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; }
  .toolbar { justify-content: space-between; }
  .scopes .btn.primary { background: var(--surface-2); color: var(--text); border-color: var(--line-2); box-shadow: inset 0 -2px 0 var(--accent); }
  .context { max-width: 84ch; }
  .journal { padding: 22px 26px; }
  .filters { display: flex; gap: 12px; flex-wrap: wrap; padding-bottom: 18px; border-bottom: 1px solid var(--line); }
  .filters .field { flex: 1; min-width: 170px; }
  ol { list-style: none; padding: 0; margin: 0; }
  .day { text-transform: uppercase; letter-spacing: .12em; font-size: 10px; color: var(--text-3); padding: 24px 0 12px; }
  article { display: flex; gap: 14px; padding: 14px 0; border-bottom: 1px solid var(--line); }
  .marker { color: var(--warn); width: 30px; height: 30px; flex: none; display: grid; place-items: center; border-radius: 50%; background: var(--surface-2); border: 1px solid var(--line); }
  .good .marker { color: var(--ok); }
  .bad .marker { color: var(--bad); }
  .entry { flex: 1; min-width: 0; }
  .entry-head { display: flex; align-items: baseline; justify-content: space-between; gap: 12px; }
  h3 { font-size: 13.5px; font-weight: 600; }
  time { font: 11px var(--font-mono); color: var(--text-3); }
  .source { margin-top: 3px; font-size: 12px; color: var(--text-2); overflow-wrap: anywhere; }
  .detail, .account { margin-top: 4px; color: var(--text-3); font-size: 11px; }
  .account { font-size: 10px; }
  .retention { padding-top: 18px; }
  .empty { display: flex; flex-direction: column; align-items: flex-start; gap: 12px; padding: 30px 12px; }
</style>
