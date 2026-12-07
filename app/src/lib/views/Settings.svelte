<script lang="ts">
  import { onMount } from 'svelte';
  import { backend, type Config, type ExportedFile } from '$lib/backend';
  import { app } from '$lib/store.svelte';
  import { ago, plural } from '$lib/format';
  import { prefs, type GaugeStyle } from '$lib/prefs.svelte';
  import { i18n, tr, type LocaleChoice } from '$lib/i18n.svelte';
  import ConfirmDialog from '$lib/ui/ConfirmDialog.svelte';
  import Icon from '$lib/ui/Icon.svelte';
  import Toggle from '$lib/ui/Toggle.svelte';

  /** Réglages en lignes courtes : un intitulé, sa commande. Les choix par source vivent sur leurs cartes. */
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

  const languages: { id: LocaleChoice; label: string }[] = [
    { id: 'auto', label: 'Auto' },
    { id: 'fr', label: 'Français' },
    { id: 'en', label: 'English' },
  ];
  const gaugeModes = $derived<{ id: GaugeStyle; label: string }[]>([
    { id: 'bars', label: tr('Barres', 'Bars') },
    { id: 'rings', label: tr('Anneaux', 'Rings') },
  ]);

  let version = $state('');
  onMount(() => {
    if (app.native) void import('@tauri-apps/api/app').then((m) => m.getVersion()).then((v) => (version = v), () => {});
  });

  const saveCollect = (event: SubmitEvent) => {
    event.preventDefault();
    return app.changeConfig(
      'collect',
      {
        kind: 'collection',
        interval_minutes: interval !== savedInterval ? interval : undefined,
        timeout_seconds: timeout !== savedTimeout ? timeout : undefined,
      },
      tr('Collecte enregistrée.', 'Collection saved.'),
    );
  };

  // ——— Envois au Hub en attente : n’apparaît que s’il y en a ———
  let confirmQueue = $state(false);
  const clearQueue = () =>
    app.run('queue', async () => (app.snapshot = await backend.clearPending()), tr('Envois abandonnés ; l’historique local est conservé.', 'Pending sends given up; the local history is kept.'));

  // ——— Export / import : un fichier, un aperçu avant de remplacer ———
  let fileInput = $state<HTMLInputElement>();
  let importText = $state('');
  let preview = $state<Config | null>(null);
  let confirmImport = $state(false);

  // Dernier export, gardé sur cet ordinateur pour retrouver le fichier.
  const LAST_EXPORT = 'zanryo.ui.last-export';
  type LastExport = ExportedFile & { at: string };
  function readLast(): LastExport | null {
    try {
      const value = JSON.parse(localStorage.getItem(LAST_EXPORT) ?? 'null');
      return value && typeof value.path === 'string' && typeof value.name === 'string' ? value : null;
    } catch {
      return null;
    }
  }
  let last = $state<LastExport | null>(readLast());

  async function doExport() {
    const result = await app.run('export', () => backend.exportConfigFile());
    if (!result) return;
    last = { ...result.value, at: new Date().toISOString() };
    try {
      localStorage.setItem(LAST_EXPORT, JSON.stringify(last));
    } catch {
      /* le bloc reste affiché jusqu’à la fermeture */
    }
    app.notify(tr(`Exporté dans ${result.value.folder}`, `Exported to ${result.value.folder}`));
  }
  const reveal = () => last && app.run('reveal', () => backend.revealExport(last!.path));
  async function copyPath() {
    if (!last) return;
    try {
      await navigator.clipboard.writeText(last.path);
      app.notify(tr('Chemin copié.', 'Path copied.'));
    } catch {
      app.fail(tr('Copie impossible : sélectionnez le chemin à la main.', 'Copy failed: select the path by hand.'));
    }
  }
  async function pickFile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;
    if (file.size > 128 * 1024) return app.fail(tr('Fichier trop volumineux (128 Kio maximum).', 'File too large (128 KiB maximum).'));
    const text = await file.text();
    const result = await app.run('preview', () => backend.previewImport(text));
    if (!result) return;
    importText = text;
    preview = result.value;
    confirmImport = true;
  }
  async function doImport() {
    const text = importText;
    await app.run(
      'import',
      async () => (app.snapshot = await backend.importConfig(text, true)),
      tr('Configuration importée. Sources et Hub sont désactivés ; la clé est à saisir de nouveau.', 'Configuration imported. Sources and Hub are turned off; the key must be entered again.'),
    );
    preview = null;
    importText = '';
  }
</script>

<div class="stack page">
  <header class="stack" style="gap: 4px">
    <span class="eyebrow">{tr('Réglages', 'Settings')}</span>
    <h1>{tr('Préférences', 'Preferences')}</h1>
  </header>

  {#if readOnly}
    <p class="callout bad" role="alert">
      <Icon name="warn" size={16} />
      <span>{tr('Stockage en lecture seule : aucune modification possible. ', 'Storage is read-only: no changes are possible. ')}{snapshot.storage_error ?? tr('Réparez ou sauvegardez le fichier de données, puis relancez Zanryo.', 'Repair or back up the data file, then restart Zanryo.')}</span>
    </p>
  {/if}

  {#if snapshot.pending_count > 0 || snapshot.sync_error}
    <!-- La file d’envoi n’a d’intérêt que lorsqu’elle bloque : elle s’affiche seulement alors. -->
    <section class="panel queue" aria-label={tr('Envois au Hub en attente', 'Pending sends to the Hub')}>
      <Icon name="warn" size={16} />
      <p class="grow small">
        {#if snapshot.pending_count > 0}
          <strong>{plural(snapshot.pending_count, tr('mesure locale attend', 'local reading is waiting'), tr('mesures locales attendent', 'local readings are waiting'))}{tr(' d’être envoyée', ' to be sent')}{snapshot.pending_count > 1 ? tr('s', '') : ''}{tr(' au Hub.', ' to the Hub.')}</strong>
        {/if}
        <span class="muted selectable">{snapshot.sync_error ?? tr('Zanryo réessaie tout seul dès que le Hub répond.', 'Zanryo retries on its own as soon as the Hub responds.')}</span>
      </p>
      {#if snapshot.pending_count > 0}
        <button class="btn small" type="button" disabled={snapshot.hub_busy || readOnly || app.busy['queue']} onclick={() => (confirmQueue = true)}>{tr('Abandonner', 'Give up')}</button>
      {/if}
    </section>
  {/if}

  <section class="panel group" aria-labelledby="st-app">
    <h2 id="st-app">{tr('Application', 'Application')}</h2>
    <div class="line">
      <span class="what"><strong>{tr('Langue', 'Language')}</strong><span class="faint small">{tr('Auto suit la langue du système.', 'Auto follows the system language.')}</span></span>
      <div class="seg" role="radiogroup" aria-label={tr('Langue', 'Language')}>
        {#each languages as lang (lang.id)}
          <label class:on={i18n.choice === lang.id}>
            <input type="radio" name="ui-language" value={lang.id} checked={i18n.choice === lang.id} onchange={() => i18n.set(lang.id)} />
            {lang.label}
          </label>
        {/each}
      </div>
    </div>
    <div class="line">
      <span class="what"><strong>{tr('Jauges', 'Gauges')}</strong><span class="faint small">{tr('Forme des quotas, partout dans Zanryo.', 'How quotas are drawn, everywhere in Zanryo.')}</span></span>
      <div class="seg" role="radiogroup" aria-label={tr('Forme des jauges', 'Gauge style')}>
        {#each gaugeModes as mode (mode.id)}
          <label class:on={prefs.gauge === mode.id}>
            <input type="radio" name="gauge-style" value={mode.id} checked={prefs.gauge === mode.id} onchange={() => prefs.setGauge(mode.id)} />
            {#if mode.id === 'bars'}<span class="glyph bars" aria-hidden="true"><i></i><i></i></span>{:else}<span class="glyph ring" aria-hidden="true"></span>{/if}
            {mode.label}
          </label>
        {/each}
      </div>
    </div>
    <div class="line">
      <Toggle
        checked={snapshot.ui.close_to_tray && snapshot.ui.tray_available}
        label={tr('Fermer la fenêtre garde Zanryo dans la zone de notification', 'Closing the window keeps Zanryo in the notification area')}
        hint={snapshot.ui.tray_available
          ? tr('La collecte continue. Pour quitter : clic droit sur l’icône, « Quitter Zanryo ».', 'Collection continues. To quit: right-click the icon, “Quit Zanryo”.')
          : tr('Icône de notification indisponible sur ce système : fermer la fenêtre quitte Zanryo.', 'The notification icon is unavailable on this system: closing the window quits Zanryo.')}
        disabled={!snapshot.ui.tray_available || app.busy['close-to-tray']}
        onchange={(value) => app.run('close-to-tray', async () => (app.snapshot = await backend.setCloseToTray(value)))}
      />
    </div>
  </section>

  <form class="panel group" aria-labelledby="st-collect" onsubmit={saveCollect}>
    <h2 id="st-collect">{tr('Collecte sur ce PC', 'Collection on this PC')}</h2>
    <div class="line">
      <label class="what" for="st-interval"><strong>{tr('Lire les quotas toutes les', 'Read quotas every')}</strong><span class="faint small">{tr('De 5 à 1 440 minutes.', 'From 5 to 1,440 minutes.')}</span></label>
      <span class="unit"><input id="st-interval" class="input" type="number" min="5" max="1440" step="1" bind:value={interval} disabled={readOnly} required /><span class="u">min</span></span>
    </div>
    <div class="line">
      <label class="what" for="st-timeout"><strong>{tr('Abandonner une lecture après', 'Give up a reading after')}</strong><span class="faint small">{tr('De 1 à 60 secondes.', 'From 1 to 60 seconds.')}</span></label>
      <span class="unit"><input id="st-timeout" class="input" type="number" min="1" max="60" step="1" bind:value={timeout} disabled={readOnly} required /><span class="u">s</span></span>
    </div>
    {#if collectDirty}
      <div class="line end">
        <button class="btn quiet small" type="button" onclick={() => ((interval = savedInterval), (timeout = savedTimeout))}>{tr('Annuler', 'Cancel')}</button>
        <button class="btn primary small" disabled={!intervalOk || !timeoutOk || readOnly || app.busy['collect']}>{tr('Enregistrer', 'Save')}</button>
      </div>
    {/if}
  </form>

  <section class="panel group" aria-labelledby="st-data">
    <h2 id="st-data">{tr('Configuration', 'Configuration')}</h2>
    <div class="line">
      <span class="what"><strong>{tr('Sauvegarder ou transférer', 'Back up or transfer')}</strong><span class="faint small">{tr('Sources, réglages et adresse du Hub, dans un fichier JSON. Jamais de clé ni d’historique.', 'Sources, settings and Hub address, in a JSON file. Never a key or history.')}</span></span>
      <div class="row">
        <button class="btn small" type="button" disabled={app.busy['export']} onclick={doExport}><Icon name="download" size={14} />{tr('Exporter', 'Export')}</button>
        <input bind:this={fileInput} type="file" accept=".json,application/json" hidden onchange={pickFile} />
        <button class="btn small" type="button" disabled={readOnly || app.busy['preview']} onclick={() => fileInput?.click()}>{tr('Importer…', 'Import…')}</button>
      </div>
    </div>
    {#if last}
      <!-- N’existe qu’après un premier export : où est parti le fichier, et comment le retrouver. -->
      <div class="export">
        <span class="file" aria-hidden="true"><Icon name="file" size={18} /></span>
        <div class="what">
          <span class="faint small">{tr('Dernier export · ', 'Last export · ')}{ago(last.at, app.now)}</span>
          <strong class="mono selectable name">{last.name}</strong>
          <span class="faint small mono selectable path" title={last.path}>{last.folder}</span>
        </div>
        <div class="row">
          <button class="btn small" type="button" onclick={reveal}><Icon name="folder" size={14} />{tr('Afficher dans le dossier', 'Show in folder')}</button>
          <button class="btn quiet small" type="button" aria-label={tr('Copier le chemin du fichier', 'Copy the file path')} title={tr('Copier le chemin', 'Copy path')} onclick={copyPath}><Icon name="copy" size={14} /></button>
        </div>
      </div>
    {/if}
  </section>

  <p class="faint small about">Zanryo Desktop{version ? ` v${version}` : ''} · {tr('open source', 'open source')}</p>
</div>

<ConfirmDialog bind:open={confirmQueue} title={tr('Abandonner les envois en attente ?', 'Give up pending sends?')} confirmLabel={tr('Abandonner', 'Give up')} danger onconfirm={clearQueue}>
  <p>{tr('Ces mesures ne seront pas envoyées au Hub. Elles restent dans l’historique de ce PC.', 'These readings will not be sent to the Hub. They stay in this PC’s history.')}</p>
</ConfirmDialog>

<ConfirmDialog bind:open={confirmImport} title={tr('Remplacer la configuration ?', 'Replace the configuration?')} confirmLabel={tr('Remplacer', 'Replace')} danger busy={!!app.busy['import']} onconfirm={doImport}>
  {#if preview}
    <p>
      {plural(preview.sources.length, tr('source', 'source'), tr('sources', 'sources'))}{tr(', lecture toutes les ', ', reading every ')}{preview.interval_minutes}{tr(' min, Hub', ' min, Hub')}
      <span class="selectable">{preview.hub.url || tr('absent', 'none')}</span>.
    </p>
    <p class="muted small">{tr('Tout est désactivé jusqu’à réactivation, la clé du Hub est à saisir de nouveau et les mesures locales sont effacées.', 'Everything stays off until re-enabled, the Hub key must be entered again, and local readings are erased.')}</p>
  {/if}
</ConfirmDialog>

<style>
  .page {
    gap: 18px;
    max-width: 760px;
  }
  .group {
    display: flex;
    flex-direction: column;
    padding: 6px 20px;
  }
  .group h2 {
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--text-3);
    margin: 12px 0 2px;
  }
  /* Une ligne = un réglage : intitulé à gauche, commande à droite, filet entre deux. */
  .line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 13px 0;
    border-top: 1px solid var(--line);
    flex-wrap: wrap;
  }
  .group h2 + .line {
    border-top: 0;
  }
  .line.end {
    justify-content: flex-end;
    gap: 8px;
  }
  .what {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    flex: 1 1 260px;
  }
  .what strong {
    font-weight: 600;
    font-size: 13.5px;
  }
  .unit {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: var(--text-2);
    font-size: 13px;
  }
  .unit .u {
    width: 24px;
  }
  .unit .input {
    width: 84px;
    text-align: right;
  }
  .seg {
    display: inline-flex;
    gap: 2px;
    padding: 3px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--line);
    background: var(--field);
  }
  .seg label {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 7px 13px;
    border-radius: 4px;
    font-weight: 600;
    font-size: 13px;
    color: var(--text-2);
    cursor: pointer;
  }
  .seg label.on {
    background: var(--surface-2);
    color: var(--text);
    box-shadow: inset 0 -2px 0 var(--accent);
  }
  .seg label:has(input:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .seg input {
    position: absolute;
    opacity: 0;
    width: 1px;
    height: 1px;
    pointer-events: none;
  }
  .glyph.bars {
    display: inline-flex;
    flex-direction: column;
    gap: 3px;
    width: 16px;
  }
  .glyph.bars i {
    height: 3px;
    border-radius: 2px;
    background: var(--accent);
  }
  .glyph.bars i + i {
    width: 60%;
    opacity: 0.6;
  }
  .glyph.ring {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    border: 3px solid var(--line-2);
    border-top-color: var(--accent);
    border-right-color: var(--accent);
  }
  .export {
    display: flex;
    align-items: center;
    gap: 14px;
    margin: 0 0 14px;
    padding: 12px 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--field);
    flex-wrap: wrap;
    animation: rise 0.3s var(--ease);
  }
  .export .file {
    width: 36px;
    height: 36px;
    border-radius: 8px;
    display: grid;
    place-items: center;
    flex: none;
    color: var(--accent-hi);
    background: var(--accent-wash);
  }
  .export .what {
    flex: 1 1 220px;
  }
  .export .name {
    font-size: 13px;
    overflow-wrap: anywhere;
  }
  .export .path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
  }
  .queue {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 16px;
    border-color: color-mix(in srgb, var(--warn) 35%, var(--line));
  }
  .queue > :global(svg) {
    color: var(--warn);
    flex: none;
  }
  .queue p {
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .about {
    margin: 0 2px;
  }
</style>
