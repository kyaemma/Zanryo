<script lang="ts">
  import { onMount } from 'svelte';
  import { backend, type SourceAlertRule } from '$lib/backend';
  import { app, errorMessage } from '$lib/store.svelte';
  import { percent } from '$lib/format';
  import Icon from './Icon.svelte';
  let { scope, threshold, supported = false }: { scope: 'desktop' | 'hub'; threshold: number; supported?: boolean } = $props();
  const local = $derived(scope === 'desktop');
  const sources = $derived(local ? app.snapshot!.config.sources : app.snapshot!.remote.sources);
  let remoteRules = $state<SourceAlertRule[]>([]);
  const rules = $derived(local ? app.snapshot!.notifications.source_rules ?? [] : remoteRules);
  let selected = $state('');
  let mode = $state('inherit');
  let value = $state(80);
  let loading = $state(false);
  let problem = $state('');
  const rule = $derived(rules.find(r => r.source_id === selected));
  const savedMode = $derived(!rule ? 'inherit' : rule.enabled ? 'custom' : 'mute');
  const savedValue = $derived(rule?.threshold ?? threshold);
  const busy = $derived(!!app.busy[`source-rule-${scope}`]);
  $effect(() => { if (!sources.some(s => s.id === selected)) selected = sources[0]?.id ?? ''; });
  $effect(() => { void selected; mode = savedMode; value = savedValue; });
  async function load() {
    loading = true; problem = '';
    try { remoteRules = await backend.hubSourceAlertRules(); }
    catch (e) { problem = errorMessage(e); }
    finally { loading = false; }
  }
  onMount(() => { if (!local && supported) void load(); });
  const dirty = $derived(mode !== (!rule ? 'inherit' : rule.enabled ? 'custom' : 'mute') || (mode === 'custom' && value !== rule?.threshold));
  async function save() {
    const next = mode === 'inherit' ? null : { source_id: selected, enabled: mode !== 'mute', threshold: mode === 'mute' ? rule?.threshold ?? threshold : value };
    await app.run(`source-rule-${scope}`, async () => {
      if (local) app.snapshot = await backend.setSourceAlertRule(selected, next);
      else remoteRules = await backend.setHubSourceAlertRule(selected, next);
    }, 'Règle enregistrée. Aucun message envoyé.');
  }
</script>

<section class="panel rules">
  <div class="heading"><Icon name="bell" size={17} /><div><h2>À chaque source son rythme</h2><p class="faint small">{local ? 'Cet ordinateur' : 'Votre Hub'} · toutes les fenêtres de la source, évaluées séparément.</p></div></div>
  {#if !local && !supported}
    <p class="muted small">Ce Hub ne propose pas les règles par source. Son seuil global reste applicable ; une mise à jour du Hub est nécessaire.</p>
  {:else if loading}<p class="muted small" role="status">Lecture des règles…</p>
  {:else if problem}<p class="callout warn" role="alert">{problem}</p><button class="btn small" type="button" onclick={load}>Relire les règles</button>
  {:else if !sources.length}<p class="muted small">Ajoutez une source pour personnaliser son seuil.</p>
  {:else}
    <div class="controls">
      <label class="field"><span class="label">Source</span><select class="input" bind:value={selected} disabled={busy}>{#each sources as s (s.id)}<option value={s.id}>{s.label}</option>{/each}</select></label>
      <label class="field"><span class="label">Alertes</span><select class="input" bind:value={mode} disabled={busy || (local && app.snapshot!.read_only)}><option value="inherit">Seuil global · {percent(threshold)} %</option><option value="custom">Seuil personnalisé</option><option value="mute">Muettes pour cette source</option></select></label>
      {#if mode === 'custom'}<label class="field number"><span class="label">% utilisé</span><input class="input" type="number" min="1" max="100" step="0.5" bind:value={value} disabled={busy} /></label>{/if}
    </div>
    <div class="footer"><p class="faint small">{mode === 'mute' ? 'La collecte et la chronologie continuent. Aucun envoi automatique pour cette source.' : 'Sans règle, le seuil global s’applique. Renommer la source conserve sa règle.'}</p><button class="btn small" class:primary={dirty} type="button" onclick={save} disabled={busy || !dirty || !selected || (mode === 'custom' && !(value > 0 && value <= 100)) || (local && app.snapshot!.read_only)}>Enregistrer</button></div>
  {/if}
</section>

<style>
  .rules { display: flex; flex-direction: column; gap: 16px; }
  .heading { display: flex; gap: 11px; align-items: center; }
  .heading > :global(svg) { color: var(--text-3); flex: none; }
  .heading p { margin-top: 4px; }
  .controls { display: flex; gap: 12px; flex-wrap: wrap; }
  .controls .field { flex: 1; min-width: 170px; }
  .controls .number { flex: 0 0 100px; min-width: 100px; }
  select { width: 100%; }
  .footer { display: flex; align-items: center; justify-content: space-between; gap: 18px; }
  .footer p { max-width: 65ch; }
</style>
