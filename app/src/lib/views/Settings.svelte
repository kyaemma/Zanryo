<script lang="ts">
  import { onMount } from 'svelte';
  import { backend, type Config } from '$lib/backend';
  import { app } from '$lib/store.svelte';
  import { plural } from '$lib/format';
  import { prefs, type GaugeStyle, type ProviderLook } from '$lib/prefs.svelte';
  import ConfirmDialog from '$lib/ui/ConfirmDialog.svelte';
  import Icon from '$lib/ui/Icon.svelte';

  const snapshot = $derived(app.snapshot!);
  const readOnly = $derived(snapshot.read_only);

  const savedInterval = $derived(snapshot.config.interval_minutes);
  const savedTimeout = $derived(snapshot.config.timeout_seconds);
  let interval = $state(15);
  let timeout = $state(20);
  $effect(() => {
    interval = savedInterval;
    timeout = savedTimeout;
  });
  const intervalOk = $derived(Number.isInteger(interval) && interval >= 5 && interval <= 1440);
  const timeoutOk = $derived(Number.isInteger(timeout) && timeout >= 1 && timeout <= 60);
  const collectDirty = $derived(interval !== savedInterval || timeout !== savedTimeout);

  const gaugeModes: { id: GaugeStyle; label: string; hint: string }[] = [
    { id: 'bars', label: 'Barres', hint: 'Fines et lisibles : le pourcentage restant en grand, la barre dessous.' },
    { id: 'rings', label: 'Anneaux', hint: 'Les jauges circulaires, avec le pourcentage restant au centre.' },
  ];

  const lookModes: { id: ProviderLook; label: string; hint: string }[] = [
    { id: 'bar', label: 'Par la barre', hint: 'Cartes aubergine pour tous ; Codex a une barre blanche, Claude une barre orange.' },
    { id: 'surface', label: 'Par la surface', hint: 'Carte Codex blanc cassé translucide, barre encre ; Claude garde sa carte sombre et sa barre orange.' },
  ];

  let version = $state('');
  onMount(() => {
    if (app.native) void import('@tauri-apps/api/app').then((m) => m.getVersion()).then((v) => (version = v), () => {});
  });

  const saveCollect = (event: SubmitEvent) => {
    event.preventDefault();
    return app.saveConfig(
      'collect',
      (config) => {
        config.interval_minutes = interval;
        config.timeout_seconds = timeout;
      },
      'Réglages de collecte enregistrés.',
    );
  };

  // ——— File de synchronisation ———
  let confirmQueue = $state(false);
  const clearQueue = () =>
    app.run('queue', async () => (app.snapshot = await backend.clearPending()), 'File abandonnée ; l’historique local est conservé.');

  // ——— Export / import ———
  let exported = $state('');
  let transfer = $state('');
  let preview = $state<Config | null>(null);
  let previewText = $state('');
  let confirmImport = $state(false);
  let fileInput = $state<HTMLInputElement>();

  const doExport = async () => {
    const result = await app.run('export', () => backend.exportConfig(), 'Export prêt, sans aucun secret.');
    if (result) exported = result.value;
  };
  function download() {
    const url = URL.createObjectURL(new Blob([exported], { type: 'application/json' }));
    const link = document.createElement('a');
    link.href = url;
    link.download = 'zanryo-config-v1.json';
    link.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }
  async function copyExport() {
    try {
      await navigator.clipboard.writeText(exported);
      app.notify('JSON copié.');
    } catch {
      app.fail('Copie impossible : sélectionnez le texte à la main.');
    }
  }
  async function pickFile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;
    if (file.size > 128 * 1024) return app.fail('Fichier trop volumineux (128 Kio maximum).');
    transfer = await file.text();
    preview = null;
  }
  async function check() {
    const text = transfer;
    const result = await app.run('preview', () => backend.previewImport(text));
    if (result) {
      preview = result.value;
      previewText = text;
    } else preview = null;
  }
  const doImport = async () => {
    const result = await app.run(
      'import',
      async () => (app.snapshot = await backend.importConfig(previewText, true)),
      'Configuration importée. Sources et Hub sont désactivés ; la clé est à saisir de nouveau.',
    );
    if (result) {
      preview = null;
      transfer = '';
      previewText = '';
    }
  };
</script>

<div class="stack page">
  <header class="stack" style="gap: 4px">
    <span class="eyebrow">Réglages</span>
    <h1>Préférences et données</h1>
  </header>

  {#if readOnly}
    <p class="callout bad" role="alert">
      <Icon name="warn" size={16} />
      <span>Le stockage est en lecture seule : aucune modification n’est possible. {snapshot.storage_error ?? 'Réparez ou sauvegardez le fichier de données, puis relancez Zanryo.'}</span>
    </p>
  {/if}

  <section class="panel stack" aria-labelledby="st-look">
    <div class="stack" style="gap: 3px">
      <h2 id="st-look">Affichage des quotas</h2>
      <p class="faint small">Forme des jauges, pour les sources locales comme pour celles du Hub. Réglage visuel, conservé sur cet ordinateur.</p>
    </div>
    <div class="modes" role="radiogroup" aria-label="Forme des jauges">
      {#each gaugeModes as mode (mode.id)}
        <label class="mode" class:on={prefs.gauge === mode.id}>
          <input type="radio" name="gauge-style" value={mode.id} checked={prefs.gauge === mode.id} onchange={() => prefs.setGauge(mode.id)} />
          <span class="demo" aria-hidden="true">
            {#if mode.id === 'bars'}
              <i class="b b1"></i><i class="b b2"></i>
            {:else}
              <svg viewBox="0 0 40 40"><circle cx="20" cy="20" r="15" class="t" /><circle cx="20" cy="20" r="15" class="a" transform="rotate(-90 20 20)" /></svg>
            {/if}
          </span>
          <span class="mt">
            <strong>{mode.label}</strong>
            <span class="faint small">{mode.hint}</span>
          </span>
          <span class="dot" aria-hidden="true"></span>
        </label>
      {/each}
    </div>
  </section>

  <section class="panel stack" aria-labelledby="st-look2">
    <div class="stack" style="gap: 3px">
      <h2 id="st-look2">Identité des fournisseurs <span class="trial">essai</span></h2>
      <p class="faint small">Comment reconnaître Codex et Claude d’un coup d’œil. Réglage visuel, conservé sur cet ordinateur.</p>
    </div>
    <div class="modes" role="radiogroup" aria-label="Identité des fournisseurs">
      {#each lookModes as mode (mode.id)}
        <label class="mode" class:on={prefs.look === mode.id}>
          <input type="radio" name="provider-look" value={mode.id} checked={prefs.look === mode.id} onchange={() => prefs.setLook(mode.id)} />
          <span class="demo looks {mode.id}" aria-hidden="true">
            <i class="card c1"><i class="fill"></i></i>
            <i class="card c2"><i class="fill"></i></i>
          </span>
          <span class="mt">
            <strong>{mode.label}</strong>
            <span class="faint small">{mode.hint}</span>
          </span>
          <span class="dot" aria-hidden="true"></span>
        </label>
      {/each}
    </div>
  </section>

  <form class="panel stack" onsubmit={saveCollect}>
    <div class="stack" style="gap: 3px">
      <h2>Collecte locale</h2>
      <p class="faint small">Appliquée par le planificateur natif, y compris fenêtre réduite. Une mesure de plus de deux intervalles est marquée périmée.</p>
    </div>
    <div class="pair">
      <label class="field">
        <span class="label">Intervalle (minutes)</span>
        <input class="input" type="number" min="5" max="1440" step="1" bind:value={interval} disabled={readOnly} required />
        <span class="hint">Entre 5 et 1 440. Par défaut 15.</span>
      </label>
      <label class="field">
        <span class="label">Délai maximal (secondes)</span>
        <input class="input" type="number" min="1" max="60" step="1" bind:value={timeout} disabled={readOnly} required />
        <span class="hint">Entre 1 et 60. Par défaut 20.</span>
      </label>
    </div>
    <div class="row">
      <button class="btn primary" disabled={!collectDirty || !intervalOk || !timeoutOk || readOnly || app.busy['collect']}>Enregistrer</button>
    </div>
  </form>

  <section class="panel stack" aria-labelledby="st-sync">
    <div class="stack" style="gap: 3px">
      <h2 id="st-sync">File de synchronisation vers le Hub</h2>
      <p class="faint small">Les mesures locales à transmettre au Hub, réessayées avec la même identité et une attente croissante.</p>
    </div>
    <p>
      {#if snapshot.pending_count === 0}
        <strong>Aucune mesure en attente.</strong>
      {:else}
        <strong>{plural(snapshot.pending_count, 'mesure en attente', 'mesures en attente')}</strong>{#if snapshot.blocked_count}, dont {plural(snapshot.blocked_count, 'bloquée', 'bloquées')}{/if}.
      {/if}
      <span class="faint small"> · {plural(snapshot.history_count, 'mesure locale conservée', 'mesures locales conservées')} (30 jours, 1 000 au plus).</span>
    </p>
    {#if snapshot.sync_error}
      <p class="callout warn selectable"><Icon name="warn" size={16} /><span>{snapshot.sync_error}</span></p>
    {/if}
    {#if snapshot.pending_count > 0}
      <div class="row">
        <button class="btn danger" type="button" disabled={snapshot.hub_busy || readOnly || app.busy['queue']} onclick={() => (confirmQueue = true)}>Abandonner la file…</button>
      </div>
    {/if}
  </section>

  <section class="panel stack" aria-labelledby="st-move">
    <div class="stack" style="gap: 3px">
      <h2 id="st-move">Exporter et importer la configuration</h2>
      <p class="faint small">Sources, libellés, intervalle, délai et adresse du Hub. Jamais de clé, d’historique, d’identité ni de coffre.</p>
    </div>

    <div class="stack" style="gap: 10px">
      <h3>Exporter</h3>
      <div class="row wrap">
        <button class="btn" type="button" disabled={app.busy['export']} onclick={doExport}>Préparer l’export</button>
        {#if exported}
          <button class="btn" type="button" onclick={download}>Télécharger le JSON</button>
          <button class="btn quiet" type="button" onclick={copyExport}><Icon name="copy" size={14} />Copier</button>
        {/if}
      </div>
      {#if exported}
        <textarea class="input mono" readonly rows="7" aria-label="Configuration exportée" value={exported}></textarea>
      {/if}
    </div>

    <div class="stack sep" style="gap: 10px">
      <h3>Importer</h3>
      <p class="faint small">Vous verrez un aperçu avant tout remplacement.</p>
      <div class="row wrap">
        <input bind:this={fileInput} type="file" accept=".json,application/json" hidden onchange={pickFile} />
        <button class="btn" type="button" disabled={readOnly} onclick={() => fileInput?.click()}>Choisir un fichier…</button>
        <span class="faint small">ou collez le JSON :</span>
      </div>
      <textarea
        class="input mono"
        rows="5"
        bind:value={transfer}
        oninput={() => (preview = null)}
        disabled={readOnly}
        spellcheck="false"
        aria-label="JSON à importer"
        placeholder={'{ "version": 1, … }'}
      ></textarea>
      <div class="row">
        <button class="btn primary" type="button" disabled={!transfer.trim() || readOnly || app.busy['preview']} onclick={check}>Vérifier avant d’importer</button>
      </div>

      {#if preview}
        <div class="preview stack">
          <p>
            <strong>Aperçu valide :</strong>
            {plural(preview.sources.length, 'source', 'sources')}, collecte toutes les {preview.interval_minutes} min, délai {preview.timeout_seconds} s, Hub {preview.hub.url || 'absent'}.
          </p>
          {#if preview.sources.length}
            <ul>
              {#each preview.sources as source (source.id)}
                <li class="selectable"><strong>{source.label}</strong> <span class="faint">· {source.binary || 'binaire : découverte automatique'} · {source.codex_home || 'profil de la machine'}</span></li>
              {/each}
            </ul>
          {/if}
          <p class="callout warn">
            <Icon name="warn" size={16} />
            <span>L’import <strong>désactive toutes les sources et le Hub</strong> jusqu’à réactivation volontaire, oublie la clé du Hub et retire mesures et file locales. Adaptez les chemins s’ils viennent d’un autre système.</span>
          </p>
          <div class="row">
            <button class="btn danger solid" type="button" disabled={transfer !== previewText || app.busy['import']} onclick={() => (confirmImport = true)}>Remplacer ma configuration…</button>
            <button class="btn quiet" type="button" onclick={() => (preview = null)}>Annuler</button>
          </div>
        </div>
      {/if}
    </div>
  </section>

  <p class="faint small about">Zanryo Desktop {version && `v${version}`} · Open source · Les notifications natives et la zone de notification ne font pas encore partie de cette version.</p>
</div>

<ConfirmDialog bind:open={confirmQueue} title="Abandonner la file de synchronisation ?" confirmLabel="Abandonner la file" danger busy={app.busy['queue']} onconfirm={clearQueue}>
  <p>{plural(snapshot.pending_count, 'mesure ne sera', 'mesures ne seront')} jamais envoyée{snapshot.pending_count > 1 ? 's' : ''} au Hub. Les mesures locales et l’historique restent intacts ; seules les futures collectes seront transmises.</p>
</ConfirmDialog>

<ConfirmDialog bind:open={confirmImport} title="Remplacer toute la configuration ?" confirmLabel="Confirmer le remplacement" danger busy={app.busy['import']} onconfirm={doImport}>
  <p>La configuration actuelle sera remplacée par celle du fichier. Toutes les sources et le Hub seront désactivés ; la clé du Hub, les mesures et la file locales seront retirées.</p>
  <p>Cette action ne peut pas être annulée, mais vous pouvez exporter la configuration actuelle avant.</p>
</ConfirmDialog>

<style>
  .page {
    gap: 22px;
  }
  .pair {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(210px, 1fr));
    gap: 16px;
  }
  .modes {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    gap: 12px;
  }
  .mode {
    position: relative;
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 14px 16px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--edge);
    background: rgba(14, 5, 20, 0.3);
    cursor: pointer;
    transition:
      border-color 0.2s,
      background 0.25s var(--ease),
      box-shadow 0.25s var(--ease);
  }
  .mode:hover {
    border-color: var(--edge-hi);
    background: rgba(255, 224, 240, 0.05);
  }
  .mode.on {
    border-color: rgba(246, 185, 210, 0.5);
    background: linear-gradient(95deg, rgba(246, 185, 210, 0.14), rgba(216, 66, 127, 0.06));
    box-shadow: 0 10px 24px -16px rgba(216, 66, 127, 0.8);
  }
  .mode:has(input:focus-visible) {
    outline: 2px solid var(--rose);
    outline-offset: 2px;
  }
  .mode input {
    position: absolute;
    opacity: 0;
    pointer-events: none;
  }
  .dot {
    flex: none;
    margin-left: auto;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    border: 1.5px solid var(--edge-hi);
    transition:
      border-color 0.2s,
      background 0.2s,
      box-shadow 0.2s;
  }
  .mode.on .dot {
    border-color: var(--rose);
    background: radial-gradient(circle, var(--rose) 0 38%, transparent 42%);
    box-shadow: 0 0 10px rgba(236, 134, 178, 0.6);
  }
  .mt {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  /* Aperçus abstraits : aucune valeur, juste la forme. */
  .demo {
    flex: none;
    width: 64px;
    height: 44px;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 9px;
  }
  .b {
    display: block;
    height: 5px;
    border-radius: 3px;
    background: rgba(255, 214, 235, 0.12);
    position: relative;
    overflow: hidden;
  }
  .b::after {
    content: '';
    position: absolute;
    inset: 0 auto 0 0;
    width: var(--w);
    border-radius: 3px;
    background: linear-gradient(90deg, var(--berry), var(--rose));
  }
  .b1 {
    --w: 78%;
  }
  .b2 {
    --w: 42%;
  }
  .demo svg {
    width: 44px;
    height: 44px;
    margin-inline: auto;
  }
  .demo circle {
    fill: none;
    stroke-width: 4.5;
  }
  .demo .t {
    stroke: rgba(255, 214, 235, 0.12);
  }
  .demo .a {
    stroke: var(--rose-2);
    stroke-linecap: round;
    stroke-dasharray: 66 95;
  }
  .trial {
    margin-left: 8px;
    padding: 2px 7px;
    border-radius: 4px;
    border: 1px solid var(--edge-hi);
    font: 600 10px/1.4 var(--font-ui);
    letter-spacing: 0.12em;
    text-transform: uppercase;
    color: var(--text-3);
    vertical-align: 2px;
  }
  /* Deux mini-cartes : Codex à gauche, Claude à droite. */
  .demo.looks {
    flex-direction: row;
    gap: 6px;
    width: 64px;
  }
  .card {
    flex: 1;
    display: flex;
    align-items: flex-end;
    height: 38px;
    padding: 6px 5px;
    border-radius: 5px;
    background: rgba(255, 214, 235, 0.1);
    box-shadow: inset 0 0 0 1px rgba(255, 214, 235, 0.16);
  }
  .card .fill {
    display: block;
    height: 4px;
    width: 72%;
    border-radius: 2px;
  }
  .c1 .fill {
    background: #f1eff3;
  }
  .c2 .fill {
    background: #d97757;
  }
  .surface .c1 {
    background: #f6f4f2;
    box-shadow: inset 0 0 0 1px #fff;
  }
  .surface .c1 .fill {
    background: #1c1a21;
  }
  .sep {
    padding-top: 18px;
    border-top: 1px solid var(--edge);
  }
  .preview {
    padding: 16px 18px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--edge-hi);
    background: rgba(14, 5, 20, 0.4);
    gap: 12px;
  }
  .preview ul {
    margin: 0;
    padding-left: 18px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 13px;
  }
  .about {
    text-align: center;
    padding-bottom: 8px;
  }
</style>
