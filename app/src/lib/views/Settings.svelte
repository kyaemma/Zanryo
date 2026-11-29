<script lang="ts">
  import { onMount } from 'svelte';
  import { backend, type Config } from '$lib/backend';
  import { app } from '$lib/store.svelte';
  import { plural } from '$lib/format';
  import { prefs, type GaugeStyle } from '$lib/prefs.svelte';
  import ConfirmDialog from '$lib/ui/ConfirmDialog.svelte';
  import Icon from '$lib/ui/Icon.svelte';
  import Toggle from '$lib/ui/Toggle.svelte';
  import ProviderMark from '$lib/ui/ProviderMark.svelte';
  import WindowPicker from '$lib/ui/WindowPicker.svelte';
  import { hubConfigured, localSources, shownRemote } from '$lib/model';
  import { hiddenCount } from '$lib/visibility';

  const snapshot = $derived(app.snapshot!);
  const readOnly = $derived(snapshot.read_only);
  // Sources qui ont déjà des fenêtres mesurées : les autres n’ont encore rien à trier.
  const measured = $derived(
    [...localSources(snapshot), ...(hubConfigured(snapshot) ? shownRemote(snapshot, prefs.otherDesktops) : [])].filter((s) => s.gauges.length > 0),
  );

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

  <section class="panel stack" aria-labelledby="st-windows">
    <div class="stack" style="gap: 3px">
      <h2 id="st-windows">Fenêtres affichées</h2>
      <p class="faint small">
        Gardez seulement les quotas qui vous intéressent, dans l’aperçu comme dans la zone de notification. Réglage
        visuel, conservé sur cet ordinateur : la collecte, les statistiques et les alertes ne changent pas.
      </p>
    </div>
    {#if measured.length === 0}
      <p class="faint small">Aucune fenêtre mesurée pour l’instant : elles apparaîtront ici après une première lecture.</p>
    {:else}
      <ul class="win-sources">
        {#each measured as source (source.key)}
          <li>
            <div class="win-head">
              <ProviderMark provider={source.provider} size={26} />
              <strong>{source.label}</strong>
              {#if source.origin !== 'local'}<span class="faint small">Hub</span>{/if}
              <span class="grow"></span>
              {#if hiddenCount(source, prefs.hiddenSet) > 0}
                <button class="btn quiet small" type="button" onclick={() => prefs.showAllWindows(source.key)}>Tout afficher</button>
              {/if}
            </div>
            <WindowPicker {source} />
          </li>
        {/each}
      </ul>
    {/if}
  </section>

  <section class="panel stack" aria-labelledby="st-tray">
    <div class="stack" style="gap: 3px">
      <h2 id="st-tray">Fenêtre et zone de notification</h2>
      <p class="faint small">
        {#if snapshot.ui.tray_available}
          {snapshot.ui.tray_popover
            ? 'Un clic sur l’icône de Zanryo ouvre un résumé de vos sources ; un clic droit propose « Ouvrir Zanryo » et « Quitter Zanryo ».'
            : 'Le menu de l’icône propose « Ouvrir Zanryo » et « Quitter Zanryo ». Le résumé en mini-fenêtre n’est pas proposé sur ce système.'}
        {:else}
          L’icône de la zone de notification n’a pas pu être créée : fermer la fenêtre quitte donc Zanryo.
        {/if}
      </p>
    </div>
    <Toggle
      checked={snapshot.ui.close_to_tray && snapshot.ui.tray_available}
      label="Fermer la fenêtre réduit Zanryo dans la zone de notification"
      hint={snapshot.ui.close_to_tray && snapshot.ui.tray_available
        ? 'La collecte continue en arrière-plan. Pour arrêter Zanryo : clic droit sur l’icône, puis « Quitter Zanryo ».'
        : 'Fermer la fenêtre quitte Zanryo et arrête la collecte. Réduire la fenêtre (–) ne l’arrête jamais.'}
      disabled={!snapshot.ui.tray_available || app.busy['close-to-tray']}
      onchange={(value) => app.run('close-to-tray', async () => (app.snapshot = await backend.setCloseToTray(value)))}
    />
    {#if snapshot.ui.tray_available && !snapshot.ui.tray_popover}
      <p class="faint small">Comportement non vérifié sur ce système : certains bureaux Linux n’affichent pas les icônes de notification. Gardez-le désactivé si l’icône reste invisible.</p>
    {/if}
  </section>

  <form class="panel stack" onsubmit={saveCollect}>
    <div class="stack" style="gap: 3px">
      <h2>Collecte locale</h2>
      <p class="faint small">Appliquée par le planificateur natif, y compris fenêtre réduite. Une mesure de plus de deux intervalles passe en « Données anciennes ».</p>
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
  .win-sources {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
  }
  .win-sources li {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px 0;
    border-top: 1px solid var(--line);
  }
  .win-sources li:first-child {
    border-top: 0;
    padding-top: 4px;
  }
  .win-head {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 30px;
  }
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
    border: 1px solid var(--line);
    background: var(--field);
    cursor: pointer;
    transition:
      border-color 0.14s,
      background 0.14s;
  }
  .mode:hover {
    border-color: var(--line-2);
    background: var(--surface-2);
  }
  .mode.on {
    border-color: var(--accent-line);
    background: var(--accent-wash);
  }
  .mode:has(input:focus-visible) {
    outline: 2px solid var(--accent);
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
    border: 1.5px solid var(--line-2);
    transition:
      border-color 0.14s,
      background 0.14s;
  }
  .mode.on .dot {
    border-color: var(--accent);
    background: radial-gradient(circle, var(--accent) 0 38%, transparent 42%);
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
    border-radius: 1px;
    background: var(--line);
    position: relative;
    overflow: hidden;
  }
  .b::after {
    content: '';
    position: absolute;
    inset: 0 auto 0 0;
    width: var(--w);
    background: var(--text-2);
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
    stroke: var(--line);
  }
  .demo .a {
    stroke: var(--text-2);
    stroke-dasharray: 66 95;
  }
  .sep {
    padding-top: 18px;
    border-top: 1px solid var(--line);
  }
  .preview {
    padding: 16px 18px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--line-2);
    background: var(--field);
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
