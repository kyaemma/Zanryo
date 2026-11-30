<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { backend, type SourceAlertRule } from '$lib/backend';
  import { app, errorMessage } from '$lib/store.svelte';
  import { percent } from '$lib/format';
  import { providerOf } from '$lib/providers';
  import { alertMode, alertOrigin, alertPolicy, alertSources, alertWindows, type AlertMode } from '$lib/sourceAlerts';
  import Dialog from './Dialog.svelte';
  import Icon from './Icon.svelte';
  import ProviderMark from './ProviderMark.svelte';
  import { tr } from '$lib/i18n.svelte';

  let { scope, threshold, supported = false }: { scope: 'desktop' | 'hub'; threshold: number; supported?: boolean } = $props();
  const id = $props.id();
  const local = $derived(scope === 'desktop');
  const sources = $derived(alertSources(app.snapshot!, scope));
  let remoteRules = $state<SourceAlertRule[]>([]);
  const rules = $derived(local ? app.snapshot!.notifications.source_rules ?? [] : remoteRules);
  let selected = $state('');
  let mode = $state<AlertMode>('inherit');
  let value = $state<number | undefined>(80);
  let loading = $state(false);
  let problem = $state('');
  let choosing = $state(false);
  let query = $state('');
  let trigger = $state<HTMLButtonElement>();
  let search = $state<HTMLInputElement>();
  const source = $derived(sources.find(source => source.id === selected));
  const windows = $derived(source ? alertWindows(source) : []);
  const rule = $derived(rules.find(rule => rule.source_id === selected));
  const savedMode = $derived(alertMode(rule));
  const savedValue = $derived(rule?.threshold ?? threshold);
  const busy = $derived(!!app.busy[`source-rule-${scope}`]);
  const readOnly = $derived(local && app.snapshot!.read_only);
  const valid = $derived(value !== undefined && Number.isFinite(value) && value > 0 && value <= 100);
  const dirty = $derived(mode !== savedMode || (mode === 'custom' && value !== savedValue));
  const matches = $derived(sources.filter(source => {
    const provider = providerOf(source.provider);
    return `${source.label} ${provider.name} ${provider.maker} ${alertOrigin(source)} ${source.id}`.toLocaleLowerCase('fr').includes(query.trim().toLocaleLowerCase('fr'));
  }));

  $effect(() => { if (!sources.some(source => source.id === selected)) selected = sources[0]?.id ?? ''; });
  $effect(() => { void selected; mode = savedMode; value = savedValue; });

  async function load() {
    loading = true; problem = '';
    try { remoteRules = await backend.hubSourceAlertRules(); }
    catch (e) { problem = errorMessage(e); }
    finally { loading = false; }
  }
  onMount(() => {
    // A Hub revision can unmount this editor while the parent invalidates its capabilities.
    let mounted = true;
    void tick().then(() => { if (mounted && !local && supported) void load(); });
    return () => { mounted = false; };
  });

  async function openPicker() {
    query = '';
    choosing = true;
    await tick();
    search?.focus();
  }

  async function choose(sourceId: string) {
    selected = sourceId;
    choosing = false;
    await tick();
    trigger?.focus();
  }

  async function save() {
    if (busy || readOnly || !selected || !dirty || (mode === 'custom' && !valid)) return;
    const sourceId = selected;
    const next = mode === 'inherit' ? null : { source_id: sourceId, enabled: mode !== 'mute', threshold: mode === 'mute' ? rule?.threshold ?? threshold : value! };
    await app.run(`source-rule-${scope}`, async () => {
      if (local) app.snapshot = await backend.setSourceAlertRule(sourceId, next);
      else remoteRules = await backend.setHubSourceAlertRule(sourceId, next);
    }, tr('Règle enregistrée. Aucun message envoyé.', 'Rule saved. No message sent.'));
  }
</script>

<section class="panel rules" aria-labelledby={`${id}-heading`} aria-busy={loading || busy}>
  <div class="heading">
    <span class="heading-icon"><Icon name="bell" size={18} /></span>
    <div><h2 id={`${id}-heading`}>{tr('À chaque source son rythme', 'Each source, its own rhythm')}</h2><p class="faint small">{tr('Une source, une règle. Chaque fenêtre est évaluée séparément.', 'One source, one rule. Each window is checked separately.')}</p></div>
  </div>
  {#if !local && !supported}
    <div class="state"><Icon name="info" size={18} /><p>{tr(`Ce Hub ne propose pas les règles par source. Son seuil global de ${percent(threshold)} % reste applicable ; une mise à jour du Hub est nécessaire.`, `This Hub does not offer per-source rules. Its global threshold of ${percent(threshold)} % still applies; a Hub update is needed.`)}</p></div>
  {:else if loading}
    <div class="state" role="status"><Icon name="refresh" size={18} /><p>{tr('Lecture des règles du Hub…', 'Reading the Hub rules…')}</p></div>
  {:else if problem}
    <p class="callout warn" role="alert">{problem}</p><div><button class="btn small" type="button" onclick={load}>{tr('Relire les règles', 'Reload rules')}</button></div>
  {:else if !source}
    <div class="state"><Icon name="sources" size={20} /><p>{tr('Ajoutez une source pour personnaliser son seuil. Le seuil global reste la règle par défaut.', 'Add a source to customize its threshold. The global threshold stays the default rule.')}</p></div>
  {:else}
    {@const provider = providerOf(source.provider)}
    <div class="source-card">
      <button bind:this={trigger} class="source-trigger" type="button" aria-haspopup="dialog" aria-expanded={choosing} aria-label={tr(`Choisir la source, actuellement ${source.label}`, `Choose source, currently ${source.label}`)} disabled={busy} onclick={openPicker}>
        <ProviderMark provider={source.provider} size={40} />
        <span class="identity"><span class="provider">{provider.name}{#if provider.maker !== provider.name}<span aria-hidden="true"> / </span>{provider.maker}{/if}</span><strong>{source.label}</strong><span class="origin"><Icon name={source.origin === 'hub' ? 'hub' : 'desktop'} size={12} />{alertOrigin(source)}</span></span>
        <span class="change">{tr('Changer', 'Change')}<Icon name="chevron" size={15} /></span>
      </button>
      <div class="windows">
        <span class="windows-label">{tr('Fenêtres connues', 'Known windows')}</span>
        {#if windows.length}
          <ul aria-label={tr('Fenêtres connues de la source', 'Known windows for this source')}>{#each windows as window (window.key)}<li title={window.detail}><span>{window.label}</span>{#if windows.some(other => other.key !== window.key && other.label === window.label)}<small>{window.detail}</small>{/if}</li>{/each}</ul>
        {:else}<span class="faint small">{tr('Aucune fenêtre reçue pour le moment.', 'No window received yet.')}</span>{/if}
        {#if source.hubLabel}<p class="faint small">{tr(`Nom sur le Hub : ${source.hubLabel}`, `Name on the Hub: ${source.hubLabel}`)}</p>{/if}
      </div>
    </div>

    <fieldset class="policies" disabled={busy || readOnly} aria-describedby={`${id}-scope`}>
      <legend>{tr('Politique pour toute la source', 'Policy for the whole source')}</legend>
      <div class="policy-grid">
        <label class="policy" class:chosen={mode === 'inherit'}>
          <input type="radio" name={`${id}-policy`} value="inherit" bind:group={mode} />
          <span class="policy-title">{tr('Seuil global', 'Global threshold')}</span><strong class="policy-value">{percent(threshold)}<small> %</small></strong><span class="policy-detail">{tr(`Hérité des réglages ${local ? 'Desktop' : 'du Hub'}.`, `Inherited from ${local ? 'Desktop' : 'the Hub'} settings.`)}</span>
        </label>
        <label class="policy" class:chosen={mode === 'custom'}>
          <input type="radio" name={`${id}-policy`} value="custom" bind:group={mode} />
          <span class="policy-title">{tr('Personnalisé', 'Custom')}</span><strong class="policy-value">{mode === 'custom' ? valid ? percent(value!) : '—' : savedMode === 'custom' ? percent(savedValue) : tr('Au choix', 'Your choice')}{#if mode === 'custom' ? valid : savedMode === 'custom'}<small> %</small>{/if}</strong><span class="policy-detail">{tr('Un seuil propre à cette source.', 'A threshold specific to this source.')}</span>
        </label>
        <label class="policy" class:chosen={mode === 'mute'}>
          <input type="radio" name={`${id}-policy`} value="mute" bind:group={mode} />
          <span class="policy-title">{tr('Désactivées', 'Disabled')}</span><strong class="policy-value quiet-value">{tr('Aucun envoi', 'No alerts')}</strong><span class="policy-detail">{tr('Collecte et chronologie conservées.', 'Collection and timeline kept.')}</span>
        </label>
      </div>
    </fieldset>

    <div class="behavior" class:muted-rule={mode === 'mute'}>
      {#if mode === 'custom'}
        <div class="custom-control">
          <label class="field" for={`${id}-value`}><span class="label">{tr('Alerter à partir de', 'Alert at')}</span><span class="number"><input id={`${id}-value`} class="input" type="number" min="0.5" max="100" step="0.5" bind:value={value} disabled={busy || readOnly} aria-invalid={!valid} aria-describedby={`${id}-scope ${!valid ? `${id}-invalid` : ''}`} /><span>{tr('% utilisé', '% used')}</span></span></label>
          <span class="margin faint small">{valid ? tr(`${percent(100 - value!)} % de marge restante`, `${percent(100 - value!)} % headroom left`) : ''}</span>
        </div>
        {#if !valid}<p id={`${id}-invalid`} class="invalid small" role="alert">{tr('Choisissez un seuil supérieur à 0 et inférieur ou égal à 100 %.', 'Choose a threshold above 0 and up to 100 %.')}</p>{/if}
      {/if}
      <p id={`${id}-scope`} class="scope-note"><Icon name={mode === 'mute' ? 'info' : 'link'} size={15} /><span>{#if mode === 'mute'}{tr('Aucune alerte automatique pour cette source. La collecte et la chronologie continuent.', 'No automatic alert for this source. Collection and the timeline keep going.')}{:else}{tr(`Le même seuil${mode === 'inherit' ? ` de ${percent(threshold)} %` : ''} s’applique à `, `The same threshold${mode === 'inherit' ? ` of ${percent(threshold)} %` : ''} applies to `)}<strong>{tr('toutes ses fenêtres', 'all its windows')}</strong>{tr(', présentes et futures. Chaque fenêtre est évaluée séparément.', ', current and future. Each window is checked separately.')}{/if}</span></p>
    </div>
    <div class="footer">
      <div class="save-note" aria-live="polite"><span class:pending={dirty}>{busy ? tr('Enregistrement…', 'Saving…') : dirty ? tr('Modification non enregistrée', 'Unsaved change') : tr(`Règle enregistrée : ${alertPolicy(rule, threshold)}`, `Rule saved: ${alertPolicy(rule, threshold)}`)}</span><span class="faint">{tr('Enregistrer n’envoie aucune notification.', 'Saving sends no notification.')}</span></div>
      <button class="btn small" class:primary={dirty} type="button" onclick={save} disabled={busy || !dirty || (mode === 'custom' && !valid) || readOnly}>{busy ? tr('Enregistrement…', 'Saving…') : tr('Enregistrer', 'Save')}</button>
    </div>
    {#if readOnly}<p class="faint small">{tr('Stockage en lecture seule : les règles peuvent être consultées, mais pas modifiées.', 'Read-only storage: rules can be viewed but not changed.')}</p>{/if}
  {/if}
</section>

<Dialog bind:open={choosing} title={tr('Choisir une source', 'Choose a source')}>
  <p class="faint small">{local ? tr('Règles appliquées par cet ordinateur.', 'Rules applied by this computer.') : tr('Règles appliquées par votre Hub, y compris aux sources synchronisées.', 'Rules applied by your Hub, including synced sources.')}</p>
  {#if dirty}<p class="callout warn small">{tr('Changer de source abandonne la modification non enregistrée.', 'Switching source discards the unsaved change.')}</p>{/if}
  <label class="field"><span class="label">{tr('Rechercher une source', 'Search sources')}</span><input bind:this={search} class="input" type="search" bind:value={query} placeholder={tr('Nom, fournisseur ou origine…', 'Name, provider or origin…')} onkeydown={(event) => { if (event.key === 'Escape') { event.preventDefault(); choosing = false; } }} /></label>
  <div class="source-list" aria-label={tr('Sources disponibles', 'Available sources')}>
    {#each matches as item (item.id)}
      {@const provider = providerOf(item.provider)}
      {@const policy = rules.find(rule => rule.source_id === item.id)}
      <button type="button" class="source-option" class:current={item.id === selected} aria-current={item.id === selected ? 'true' : undefined} onclick={() => choose(item.id)}>
        <ProviderMark provider={item.provider} size={32} />
        <span class="option-copy"><strong>{item.label}</strong><span>{provider.name}{#if provider.maker !== provider.name} · {provider.maker}{/if}</span><span>{alertOrigin(item)}</span><span class="option-windows">{alertWindows(item).map(window => window.label).join(' · ') || tr('Fenêtres encore inconnues', 'Windows not known yet')}</span><span class="policy-tag" class:silent={policy?.enabled === false}>{alertPolicy(policy, threshold)}</span></span>
        {#if item.id === selected}<Icon name="check" size={16} />{/if}
      </button>
    {:else}<p class="no-results" role="status">{tr(`Aucune source ne correspond à « ${query} ».`, `No source matches “${query}”.`)}</p>{/each}
  </div>
</Dialog>

<style>
  .rules { display: flex; flex-direction: column; gap: 18px; container: source-rules / inline-size; }
  .heading { display: flex; gap: 12px; align-items: center; }
  .heading-icon { color: var(--accent); flex: none; display: grid; place-items: center; width: 34px; height: 34px; border: 1px solid var(--accent-line); border-radius: 50%; background: var(--accent-wash); }
  .heading p { margin-top: 4px; }
  .source-card { border: 1px solid var(--line-2); background: var(--field); border-radius: var(--radius); overflow: hidden; }
  .source-trigger { display: flex; align-items: center; gap: 13px; width: 100%; padding: 16px; border: 0; color: var(--text); background: transparent; text-align: left; font: inherit; cursor: pointer; }
  .source-trigger:hover { background: color-mix(in srgb, var(--text) 4%, transparent); }
  .source-trigger:focus-visible { outline-offset: -3px; }
  .source-trigger:disabled { cursor: default; opacity: .6; }
  .identity { display: flex; flex-direction: column; gap: 3px; min-width: 0; flex: 1; }
  .identity strong { font: 600 16px/1.35 var(--font-display); overflow-wrap: anywhere; }
  .provider { font-size: 11px; color: var(--text-2); }
  .provider > span { color: var(--text-3); padding: 0 3px; }
  .origin { display: flex; align-items: center; gap: 5px; color: var(--text-3); font-size: 11px; }
  .origin :global(svg) { flex: none; }
  .change { display: flex; align-items: center; gap: 7px; color: var(--text-2); font-size: 12px; flex: none; }
  .windows { display: flex; flex-wrap: wrap; align-items: center; gap: 9px 14px; padding: 10px 16px; border-top: 1px solid var(--line); }
  .windows-label { color: var(--text-3); font-size: 11px; }
  .windows ul { display: flex; flex-wrap: wrap; gap: 6px; padding: 0; margin: 0; list-style: none; }
  .windows li { display: flex; flex-wrap: wrap; align-items: baseline; gap: 5px; background: var(--surface-2); border: 1px solid var(--line); border-radius: 4px; padding: 2px 8px; font: 11px/1.6 var(--font-mono); overflow-wrap: anywhere; }
  .windows li small { color: var(--text-3); font-size: 10px; }
  .windows p { flex-basis: 100%; overflow-wrap: anywhere; }
  .policies { border: 0; padding: 0; margin: 0; min-width: 0; }
  legend { font-size: 12px; color: var(--text-2); padding: 0; margin-bottom: 10px; font-weight: 600; }
  .policy-grid { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 9px; }
  .policy { position: relative; display: flex; flex-direction: column; align-items: flex-start; gap: 10px; padding: 13px; border: 1px solid var(--line); border-radius: var(--radius-sm); background: var(--field); cursor: pointer; }
  .policy:hover { border-color: var(--line-2); }
  .policy.chosen { border-color: var(--accent-line); background: var(--accent-wash); }
  .policy:has(input:focus-visible) { outline: 2px solid var(--accent); outline-offset: 3px; }
  .policy input { position: absolute; top: 14px; right: 12px; width: 13px; height: 13px; margin: 0; accent-color: var(--accent); cursor: pointer; }
  .policy input:focus-visible { outline: none; }
  .policy-title { font-size: 12px; font-weight: 600; padding-right: 20px; }
  .policy-value { font: 500 24px/1.2 var(--font-display); letter-spacing: -.03em; }
  .policy-value small { font-size: 15px; color: var(--text-2); }
  .quiet-value { font-size: 19px; line-height: 28.8px; letter-spacing: -.02em; }
  .policy-detail { font-size: 11px; color: var(--text-2); line-height: 1.5; }
  .policies:disabled .policy { opacity: .6; cursor: default; }
  .policies:disabled input { cursor: default; }
  .behavior { display: flex; flex-direction: column; gap: 10px; border-left: 2px solid var(--accent-line); padding-left: 13px; }
  .behavior.muted-rule { border-color: var(--line-2); }
  .custom-control { display: flex; align-items: flex-end; gap: 15px; flex-wrap: wrap; }
  .number { display: flex; gap: 9px; align-items: center; font-size: 12px; color: var(--text-2); }
  .number input { width: 90px; font-size: 18px; padding-block: 6px; font-variant-numeric: tabular-nums; }
  .margin { padding-bottom: 9px; }
  .invalid { color: var(--warn); }
  .scope-note { display: flex; align-items: flex-start; gap: 8px; font-size: 12px; color: var(--text-2); }
  .scope-note :global(svg) { color: var(--text-3); flex: none; margin-top: 2px; }
  .scope-note strong { font-weight: 600; }
  .footer { display: flex; align-items: center; justify-content: space-between; gap: 12px; border-top: 1px solid var(--line); padding-top: 14px; }
  .save-note { display: flex; flex-direction: column; gap: 3px; font-size: 11px; color: var(--text-2); }
  .pending { color: var(--accent-hi); }
  .footer button { flex: none; }
  .state { display: flex; align-items: center; gap: 12px; padding: 16px; background: var(--field); border: 1px dashed var(--line-2); border-radius: var(--radius-sm); font-size: 12px; color: var(--text-2); }
  .state :global(svg) { flex: none; color: var(--text-3); }
  .source-list { display: flex; flex-direction: column; gap: 7px; max-height: min(420px, 48vh); overflow-y: auto; padding: 3px; margin: -3px; }
  .source-option { display: flex; align-items: flex-start; gap: 11px; flex: none; width: 100%; padding: 12px; border: 1px solid var(--line); border-radius: var(--radius-sm); background: var(--field); color: var(--text); font: inherit; text-align: left; cursor: pointer; }
  .source-option:hover { border-color: var(--line-2); background: var(--surface-2); }
  .source-option.current { border-color: var(--accent-line); background: var(--accent-wash); }
  .source-option > :global(svg) { flex: none; color: var(--accent); margin-top: 3px; }
  .option-copy { display: flex; flex-direction: column; align-items: flex-start; gap: 3px; flex: 1; min-width: 0; }
  .option-copy strong { font-size: 13px; font-weight: 600; overflow-wrap: anywhere; }
  .option-copy > span { color: var(--text-3); font-size: 11px; }
  .option-copy .policy-tag { color: var(--text-2); font-size: 10px; padding: 2px 6px; margin-top: 3px; background: var(--surface-2); border-radius: 4px; }
  .option-copy .policy-tag.silent { color: var(--text-3); }
  .no-results { padding: 16px 0; color: var(--text-2); font-size: 12px; overflow-wrap: anywhere; }
  @container source-rules (max-width: 520px) {
    .policy-grid { grid-template-columns: 1fr; }
    .policy { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 4px 12px; padding-right: 36px; }
    .policy-title { padding: 0; }
    .policy-value { grid-column: 2; grid-row: 1 / 3; align-self: center; font-size: 20px; }
    .quiet-value { font-size: 16px; }
    .policy-detail { grid-column: 1; }
    .policy input { top: calc(50% - 6px); }
    .source-trigger { padding: 13px; gap: 10px; }
    .change { font-size: 0; gap: 0; }
    .windows { padding: 10px 13px; }
  }
</style>
