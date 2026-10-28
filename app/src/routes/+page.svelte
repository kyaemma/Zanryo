<script lang="ts">
  import { onMount } from 'svelte';
  import { backend, type Config, type Snapshot, type Source } from '$lib/backend';

  let snapshot = $state<Snapshot | null>(null);
  let error = $state('');
  let notice = $state('');
  let busy = $state(false);
  let sourceLabel = $state('Codex local');
  let binary = $state('');
  let home = $state('');
  let interval = $state(15);
  let timeout = $state(20);
  let hubUrl = $state('');
  let hubEnabled = $state(false);
  let syncEnabled = $state(false);
  let insecure = $state(false);
  let key = $state('');
  let remember = $state(false);
  let transfer = $state('');
  let preview = $state<Config | null>(null);
  let previewText = $state('');
  let exportReady = $state(false);

  const date = (value?: string | null) => value ? new Date(value).toLocaleString('fr-FR') : 'Inconnu';
  const labels = { missing: 'Aucune mesure', fresh: 'Fraîche', stale: 'Périmée' };
  function settings(s: Snapshot) {
    interval = s.config.interval_minutes; timeout = s.config.timeout_seconds;
    hubUrl = s.config.hub.url; hubEnabled = s.config.hub.enabled;
    syncEnabled = s.config.hub.sync_enabled; insecure = s.config.hub.allow_insecure_local;
  }
  async function reload() { snapshot = await backend.snapshot(); }
  async function action(work: () => Promise<void>) {
    busy = true; error = ''; notice = '';
    try { await work(); } catch (e) { error = String(e); }
    finally { busy = false; try { await reload(); } catch { /* Initial IPC error is already visible. */ } }
  }
  function config(): Config {
    if (!snapshot) throw new Error('Backend indisponible.');
    return structuredClone($state.snapshot(snapshot.config));
  }
  async function addSource(event: SubmitEvent) {
    event.preventDefault();
    await action(async () => {
      const c = config();
      c.sources.push({ id: crypto.randomUUID(), label: sourceLabel.trim(), enabled: true, binary: binary.trim(), codex_home: home.trim() || null });
      snapshot = await backend.saveConfig(c);
      notice = 'Source ajoutée. Le planificateur natif lancera la collecte.';
    });
  }
  async function updateSource(source: Source) {
    await action(async () => { const c = config(); c.sources = c.sources.map(s => s.id === source.id ? source : s); snapshot = await backend.saveConfig(c); });
  }
  async function saveSettings(event: SubmitEvent) {
    event.preventDefault();
    await action(async () => {
      const c = config(); c.interval_minutes = interval; c.timeout_seconds = timeout;
      c.hub = { url: hubUrl.trim(), enabled: hubEnabled, sync_enabled: syncEnabled, allow_insecure_local: insecure };
      snapshot = await backend.saveConfig(c); settings(snapshot);
      notice = 'Réglages enregistrés. Un changement d’URL retire la clé et la file de sync précédentes.';
    });
  }
  async function refresh(id: string) { await action(async () => { snapshot = await backend.refresh(id); }); }
  async function saveKey(event: SubmitEvent) {
    event.preventDefault();
    await action(async () => {
      const value = key; key = '';
      snapshot = await backend.setHubKey(value, remember);
      notice = 'Clé mise à jour. La file de l’ancien espace est retirée ; l’historique local est conservé.';
    });
  }
  async function readFile(event: Event) {
    const file = (event.currentTarget as HTMLInputElement).files?.[0];
    if (!file) return;
    await action(async () => {
      if (file.size > 128 * 1024) throw new Error('Fichier trop volumineux (128 Kio maximum).');
      transfer = await file.text(); preview = null; exportReady = false;
    });
  }
  function download() {
    if (!exportReady) return;
    const url = URL.createObjectURL(new Blob([transfer], { type: 'application/json' }));
    const link = document.createElement('a'); link.href = url; link.download = 'zanryo-config-v1.json'; link.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }
  onMount(() => {
    let disposed = false; let stop: (() => void) | undefined;
    void action(async () => { await reload(); if (snapshot) settings(snapshot); });
    void backend.onChange(() => { if (!disposed) void reload().catch(e => { error = String(e); }); })
      .then(unlisten => { if (disposed) unlisten(); else stop = unlisten; })
      .catch(e => { if (!disposed) error = String(e); });
    // UI freshness only. The Rust scheduler performs all collection, including when hidden.
    const timer = setInterval(() => { void reload().catch(e => { error = String(e); }); }, 30_000);
    return () => { disposed = true; stop?.(); clearInterval(timer); };
  });
</script>

<main>
  <h1>Zanryo</h1>
  <p>Quotas d’abonnement Codex · collecte locale en lecture seule</p>
  {#if error}<p role="alert" class="error">{error}</p>{/if}
  {#if notice}<p role="status">{notice}</p>{/if}
  {#if snapshot?.storage_error}<p role="alert" class="error">{snapshot.storage_error} Les données existantes sont conservées.</p>{/if}
  {#if !snapshot}<p>Connexion au backend natif… Ouvrez cette interface dans l’application Tauri.</p>{:else}
    <section aria-labelledby="local-title">
      <h2 id="local-title">Sources locales</h2>
      <p>La collecte continue lorsque la fenêtre est masquée. Quitter l’application l’arrête.</p>
      {#if snapshot.sources.length === 0}<p class="empty">Aucune source configurée. Ajoutez une source Codex pour commencer.</p>{/if}
      {#each snapshot.sources as view (view.source.id)}
        <article>
          <header><h3>{view.source.label}</h3><strong class:stale={view.freshness === 'stale'} class:missing={view.freshness === 'missing'}>{labels[view.freshness]}{!view.source.enabled ? ' · Désactivée' : ''}</strong></header>
          <label>Libellé <input aria-label={`Libellé ${view.source.label}`} value={view.source.label} disabled={busy} onchange={e => updateSource({ ...view.source, label: e.currentTarget.value.trim() })} /></label>
          <label class="check"><input type="checkbox" checked={view.source.enabled} disabled={busy} onchange={e => updateSource({ ...view.source, enabled: e.currentTarget.checked })} /> Collecte activée</label>
          <button disabled={busy || view.collecting || !view.source.enabled || snapshot.read_only} onclick={() => refresh(view.source.id)}>{view.collecting ? 'Collecte en cours…' : 'Rafraîchir'}</button>
          {#if view.error}<p class="error" role="alert">{view.error}</p>{/if}
          {#if view.latest}
            <p>Mesurée le {date(view.latest.observed_at)} · Source vérifiée {view.identity?.slice(0, 10)}…</p>
            <ul>{#each view.latest.windows as window (`${window.bucket}/${window.window}`)}
              <li><strong>{window.bucket} / {window.window}</strong> : {window.used_percent.toLocaleString('fr-FR')} % utilisé · {window.window_minutes} min · Reset : {date(window.resets_at)}</li>
            {/each}</ul>
          {:else}<p class="empty">Aucun quota disponible. Aucun pourcentage n’est inventé.</p>{/if}
          <small>Dernier essai : {date(view.last_attempt)} · Binaire : {view.source.binary || 'Découverte automatique'} · CODEX_HOME : {view.source.codex_home || 'Profil de la machine'}</small>
        </article>
      {/each}
      <form onsubmit={addSource}>
        <h3>Ajouter une source Codex</h3>
        <label>Libellé <input bind:value={sourceLabel} required maxlength="120" /></label>
        <label>Binaire natif (facultatif) <input bind:value={binary} placeholder="Chemin vers codex.exe ; vide = découverte" /></label>
        <label>CODEX_HOME (facultatif) <input bind:value={home} placeholder="Chemin absolu vers un profil déjà authentifié" /></label>
        <p>Deux profils du même compte/workspace sont un seul abonnement. Les shims .cmd/.bat/.ps1 sont refusés : indiquez le vrai binaire natif.</p>
        <button disabled={busy || snapshot.read_only}>Ajouter la source</button>
      </form>
      <p>{snapshot.history_count} observations locales conservées (30 jours, 1 000 maximum).</p>
    </section>

    <section aria-labelledby="settings-title">
      <h2 id="settings-title">Collecte et Hub facultatif</h2>
      <form onsubmit={saveSettings}>
        <label>Intervalle (minutes) <input type="number" min="5" max="1440" bind:value={interval} required /></label>
        <label>Timeout (secondes) <input type="number" min="1" max="60" bind:value={timeout} required /></label>
        <label>URL du Hub <input type="url" bind:value={hubUrl} placeholder="https://hub.example.com" /></label>
        <label class="check"><input type="checkbox" bind:checked={insecure} /> J’accepte le risque du HTTP sans chiffrement sur localhost ou une IP privée LAN.</label>
        <label class="check"><input type="checkbox" bind:checked={hubEnabled} /> Activer la connexion Hub</label>
        <label class="check"><input type="checkbox" bind:checked={syncEnabled} /> Envoyer les futures observations locales au Hub (client-reported)</label>
        <button disabled={busy || snapshot.read_only}>Enregistrer les réglages</button>
      </form>
      <form onsubmit={saveKey}>
        <label>Clé d’espace Bearer <input type="password" bind:value={key} autocomplete="off" placeholder="zry_… (vide pour retirer la clé)" /></label>
        <label class="check"><input type="checkbox" bind:checked={remember} /> Mémoriser dans le coffre du système</label>
        <button disabled={busy || snapshot.read_only}>Appliquer la clé</button>
      </form>
      <p>Clé : {snapshot.has_hub_key ? (snapshot.key_persisted ? 'coffre système' : 'temporaire en mémoire') : 'absente'}. Une clé ouvre un espace privé.</p>
      {#if snapshot.secret_warning}<p role="status">{snapshot.secret_warning}</p>{/if}
      <button disabled={busy || snapshot.hub_busy || !snapshot.config.hub.enabled || !snapshot.has_hub_key || snapshot.read_only} onclick={() => action(async () => { snapshot = await backend.testHub(); notice = 'Accès authentifié aux données du Hub confirmé.'; })}>{snapshot.hub_busy ? 'Hub en cours…' : 'Tester et consulter le Hub / synchroniser'}</button>
      <p>Sync : {snapshot.pending_count} en attente, dont {snapshot.blocked_count} bloquées. Les envois incertains sont réessayés avec les mêmes IDs et une attente bornée.</p>
      {#if snapshot.sync_error}<p role="alert" class="error">{snapshot.sync_error}</p>{/if}
      {#if snapshot.pending_count > 0}<button disabled={busy || snapshot.hub_busy} onclick={() => action(async () => { snapshot = await backend.clearPending(); notice = 'File de sync vidée ; historique local conservé.'; })}>Abandonner les envois en attente</button>{/if}
    </section>

    <section aria-labelledby="remote-title">
      <h2 id="remote-title">Données distantes du Hub</h2>
      <p>Dernière consultation : {date(snapshot.remote.checked_at)}</p>
      {#if snapshot.remote.error}<p role="alert" class="error">{snapshot.remote.error} La collecte locale reste indépendante.</p>{/if}
      {#if snapshot.remote.sources.length === 0}<p class="empty">Aucune source distante reçue.</p>{/if}
      {#each snapshot.remote.sources as source (source.id)}
        <article><h3>{source.label} · {source.provider}</h3><p>Origine : {source.origin === 'client' ? 'client-reported ; non vérifié par le Hub' : source.origin}</p>
          {#if source.error}<p class="error">{source.error}</p>{/if}
          <ul>{#each snapshot.remote.latest.filter(w => w.source === source.id) as w (`${w.bucket}/${w.window}/${w.kind}`)}
            <li class:stale={w.status === 'stale'}>{w.status === 'stale' ? 'PÉRIMÉE' : 'Fraîche'} · {w.bucket} / {w.window} · {w.kind} · {w.used} % utilisé · {date(w.collected_at)} · Reset : {date(w.resets_at)}</li>
          {/each}</ul>
        </article>
      {/each}
    </section>

    <section aria-labelledby="transfer-title">
      <h2 id="transfer-title">Configuration portable</h2>
      <p>Sources, préférences et URL uniquement. Aucun secret, identité fournisseur, historique ni clé Hub.</p>
      <button disabled={busy} onclick={() => action(async () => { transfer = await backend.exportConfig(); preview = null; exportReady = true; notice = 'Export préparé sans secrets.'; })}>Préparer l’export</button>
      {#if exportReady}<button onclick={download}>Télécharger le JSON</button>{/if}
      <label>Charger un JSON <input type="file" accept=".json,application/json" onchange={readFile} /></label>
      <label>JSON de configuration <textarea rows="9" bind:value={transfer} oninput={() => { preview = null; exportReady = false; }} spellcheck="false"></textarea></label>
      <button disabled={busy || !transfer || snapshot.read_only} onclick={() => action(async () => { preview = await backend.previewImport(transfer); previewText = transfer; })}>Valider avant import</button>
      {#if preview}
        <div class="confirmation"><p>Remplacer les réglages par {preview.sources.length} sources, intervalle {preview.interval_minutes} min et Hub {preview.hub.url || 'absent'} ?</p>
        <p>Toutes les sources seront désactivées après import et devront être réactivées volontairement.</p>
        <ul>{#each preview.sources as source (source.id)}<li><strong>{source.label}</strong> · Binaire : {source.binary || 'Découverte automatique'} · Profil : {source.codex_home || 'Profil de la machine'} · Désactivée après import</li>{/each}</ul>
        <p>Les mesures et la file locales seront retirées. La clé sera retirée et le Hub désactivé jusqu’à une nouvelle configuration explicite.</p>
        <button disabled={busy || transfer !== previewText} onclick={() => action(async () => { snapshot = await backend.importConfig(previewText, true); settings(snapshot); preview = null; notice = 'Configuration importée ; sources et Hub désactivés, clé à saisir de nouveau.'; })}>Confirmer le remplacement</button>
        <button onclick={() => { preview = null; }}>Annuler</button></div>
      {/if}
    </section>
  {/if}
</main>

<style>
  :global(body) { margin: 0; font-family: system-ui, sans-serif; color: #222; background: #f5f5f5; line-height: 1.5; }
  main { max-width: 1000px; margin: auto; padding: 24px; }
  h1 { margin-bottom: 0; } h2 { margin-top: 0; } h3 { margin: 8px 0; }
  section { background: white; border: 1px solid #ccc; border-radius: 6px; padding: 20px; margin: 24px 0; }
  article { border: 1px solid #bbb; padding: 16px; margin: 12px 0; border-radius: 4px; }
  header { display: flex; align-items: center; justify-content: space-between; gap: 12px; flex-wrap: wrap; }
  label { display: flex; flex-direction: column; margin: 12px 0; gap: 4px; }
  .check { flex-direction: row; gap: 8px; align-items: baseline; }
  input, button, textarea { font: inherit; padding: 8px; border: 1px solid #888; border-radius: 4px; }
  textarea { resize: vertical; font-family: monospace; } input { min-width: 0; }
  input[type='checkbox'] { flex: none; } button { cursor: pointer; margin: 4px 8px 4px 0; background: #eee; }
  button:disabled { opacity: .55; cursor: default; } :focus-visible { outline: 3px solid #235cc0; outline-offset: 2px; }
  .error, .stale { color: #8c2500; } .error { background: #fff0e7; padding: 8px; border-left: 4px solid #8c2500; }
  .empty, .missing { color: #555; font-style: italic; } small { overflow-wrap: anywhere; }
  .confirmation { padding: 12px; border: 2px solid #555; margin-top: 12px; }
  @media (max-width: 700px) { main { padding: 12px; } section { padding: 12px; } }
</style>
