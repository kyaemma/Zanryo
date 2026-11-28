<script lang="ts">
  import { backend, type SourceView } from '$lib/backend';
  import { app } from '$lib/store.svelte';
  import { ago, clock } from '$lib/format';
  import { localSources } from '$lib/model';
  import ConfirmDialog from '$lib/ui/ConfirmDialog.svelte';
  import Icon from '$lib/ui/Icon.svelte';
  import ProviderMark from '$lib/ui/ProviderMark.svelte';
  import StageChip from '$lib/ui/StageChip.svelte';
  import Toggle from '$lib/ui/Toggle.svelte';
  import SourceStatus from '$lib/ui/SourceStatus.svelte';
  import { providerOf } from '$lib/providers';
  import { stageOf } from '$lib/sourceState';

  let { view }: { view: SourceView } = $props();

  const id = $derived(view.source.id);
  const readOnly = $derived(app.snapshot!.read_only);
  const info = $derived(localSources({ ...app.snapshot!, sources: [view] })[0]);
  const stage = $derived(stageOf(info));
  const hubSources = $derived(app.snapshot!.remote.sources.filter((s) => s.origin === 'hub' && s.provider === (view.source.provider ?? 'codex')));

  let label = $state('');
  let binary = $state('');
  let home = $state('');
  let advanced = $state(false);
  let confirmRemove = $state(false);

  // Les brouillons suivent la configuration enregistrée, jamais l’inverse. Les valeurs dérivées
  // évitent d’écraser une saisie quand le snapshot est relu avec des valeurs identiques.
  const savedLabel = $derived(view.source.label);
  const savedBinary = $derived(view.source.binary);
  const savedHome = $derived((view.source.provider && view.source.provider !== 'codex' ? view.source.profile_dir : view.source.codex_home) ?? '');
  $effect(() => {
    label = savedLabel;
  });
  $effect(() => {
    binary = savedBinary;
    home = savedHome;
  });

  const labelBytes = $derived(new TextEncoder().encode(label.trim()).length);
  const labelValid = $derived(labelBytes >= 1 && labelBytes <= 120);
  const labelDirty = $derived(label.trim() !== view.source.label);
  const advancedDirty = $derived(binary.trim() !== view.source.binary || home.trim() !== savedHome);

  const patch = (change: (s: SourceView['source']) => void, success?: string) =>
    app.saveConfig(
      `source:${id}`,
      (config) => {
        const target = config.sources.find((s) => s.id === id);
        if (target) change(target);
      },
      success,
    );

  async function saveLabel() {
    if (!labelDirty) return;
    if (!labelValid) {
      label = view.source.label;
      app.fail('Le libellé doit contenir entre 1 et 120 octets.');
      return;
    }
    const done = await app.run(`source:${id}`, async () => (app.snapshot = await backend.renameSource(id, label.trim())), 'Libellé enregistré.');
    if (!done) label = view.source.label;
  }
  const refresh = () => app.run(`refresh:${id}`, async () => (app.snapshot = await backend.refresh(id)));
  const remove = () =>
    app.saveConfig(`remove:${id}`, (config) => (config.sources = config.sources.filter((s) => s.id !== id)), 'Source retirée.');
</script>

<article class="panel row-card" class:off={!view.source.enabled}>
  <div class="top">
    <ProviderMark provider={info.provider} size={36} />
    <div class="grow stack" style="gap: 4px">
      <input
        class="ghost"
        aria-label="Libellé de la source"
        maxlength="120"
        bind:value={label}
        disabled={readOnly}
        onblur={saveLabel}
        onkeydown={(e) => {
          if (e.key === 'Enter') e.currentTarget.blur();
          if (e.key === 'Escape') {
            label = view.source.label;
            e.currentTarget.blur();
          }
        }}
      />
      <p class="faint small">
        <StageChip {stage} />
        <span aria-hidden="true">·</span>
        {#if view.collecting}Collecte en cours…{:else}dernier essai {ago(view.last_attempt, app.now)}{/if}
        {#if view.latest}<span aria-hidden="true">·</span> mesure du {clock(view.latest.observed_at)}{/if}
      </p>
    </div>
    <div class="row">
      <button class="btn small" type="button" disabled={!view.source.enabled || view.collecting || readOnly || app.busy[`refresh:${id}`]} onclick={refresh}>
        <Icon name="refresh" size={14} />{view.collecting || app.busy[`refresh:${id}`] ? 'Collecte…' : 'Actualiser'}
      </button>
    </div>
  </div>

  <SourceStatus source={info} {stage} />

  <div class="row spread wrap">
    <Toggle
      checked={view.source.enabled}
      label="Surveiller cette source"
      hint={view.source.enabled
        ? 'Zanryo tente une lecture selon l’intervalle des réglages. Une source surveillée peut quand même échouer.'
        : 'En pause : la dernière mesure est conservée, signalée comme ancienne.'}
      disabled={readOnly || app.busy[`source:${id}`]}
      onchange={(value) => patch((s) => (s.enabled = value), value ? 'Surveillance reprise.' : 'Surveillance en pause.')}
    />
    <div class="row">
      <button class="btn quiet small" type="button" aria-expanded={advanced} onclick={() => (advanced = !advanced)}>
        <span class="chev" class:open={advanced}><Icon name="chevron" size={14} /></span>Avancé
      </button>
      <button class="btn quiet small danger" type="button" disabled={readOnly} onclick={() => (confirmRemove = true)}>
        <Icon name="trash" size={14} />Retirer
      </button>
    </div>
  </div>

  {#if advanced}
    <div class="advanced stack">
      {#if hubSources.length || view.source.hub_source_id}
        <label class="field"><span class="label">Responsable des alertes pour ce compte</span>
          <select class="input" value={view.source.hub_source_id ?? ''} disabled={readOnly || app.busy[`source:${id}`]}
            onchange={(event) => patch((s) => { s.hub_source_id = event.currentTarget.value || null; }, 'Responsable des alertes enregistré.')}>
            <option value="">Cet ordinateur (ou le Hub si synchronisation activée)</option>
            {#if view.source.hub_source_id && !hubSources.some((s) => s.id === view.source.hub_source_id)}<option value={view.source.hub_source_id}>Source Hub liée — actuellement indisponible</option>{/if}
            {#each hubSources as source}<option value={source.id}>Hub — même compte que « {source.label} »</option>{/each}
          </select>
          <span class="hint">Une liaison conserve la collecte locale, mais réserve les alertes au Hub et empêche une seconde synchronisation. Elle reste active si le Hub est inaccessible.</span>
        </label>
      {/if}
      <p class="faint small">
        Zanryo lit une session fournisseur <strong>déjà authentifiée</strong> ; il ne connecte aucun compte. Laissez vide pour la
        découverte automatique et le profil de cette machine.
      </p>
      <label class="field">
        <span class="label">Exécutable natif (facultatif)</span>
        <input class="input mono" bind:value={binary} placeholder="Découverte automatique" disabled={readOnly} spellcheck="false" />
        <span class="hint">Chemin vers le vrai exécutable ; les raccourcis .cmd, .bat et .ps1 sont refusés.</span>
      </label>
      <label class="field">
        <span class="label">Répertoire du profil (facultatif)</span>
        <input class="input mono" bind:value={home} placeholder="Profil de cette machine" disabled={readOnly} spellcheck="false" />
        <span class="hint">Chemin absolu d’un profil déjà connecté.</span>
      </label>
      {#if view.identity}
        <p class="faint small">Empreinte pseudonyme ({view.latest?.identity_kind === 'profile' ? 'profil, compte non fourni' : view.latest?.identity_kind === 'cli_cache' ? 'identité annoncée par la CLI' : 'compte'}) : <span class="mono">{view.identity.slice(0, 12)}…</span> (aucune adresse e-mail n’est conservée).</p>
      {/if}
      <div class="row">
        <button
          class="btn primary small"
          type="button"
          disabled={!advancedDirty || readOnly || app.busy[`source:${id}`]}
          onclick={() =>
            patch((s) => {
              s.binary = binary.trim();
              if (!s.provider || s.provider === 'codex') s.codex_home = home.trim() || null; else s.profile_dir = home.trim() || null;
            }, 'Réglages avancés enregistrés. Actualisez pour revérifier la source.')}
        >
          Enregistrer
        </button>
        {#if advancedDirty}
          <button
            class="btn quiet small"
            type="button"
            onclick={() => {
              binary = view.source.binary;
              home = (view.source.provider && view.source.provider !== 'codex' ? view.source.profile_dir : view.source.codex_home) ?? '';
            }}>Rétablir</button
          >
        {/if}
      </div>
    </div>
  {/if}
</article>

<ConfirmDialog bind:open={confirmRemove} title="Retirer cette source ?" confirmLabel="Retirer la source" danger onconfirm={remove}>
  <p>
    <strong>{view.source.label}</strong> ne sera plus collectée et sa dernière mesure disparaîtra de l’écran. L’historique local déjà
    enregistré et votre session {providerOf(info.provider).name} ne sont pas touchés.
  </p>
</ConfirmDialog>

<style>
  .row-card {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .off {
    opacity: 0.85;
  }
  .top {
    display: flex;
    gap: 14px;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
  }
  .ghost {
    appearance: none;
    width: 100%;
    background: transparent;
    border: 1px solid transparent;
    border-radius: 6px;
    padding: 3px 8px;
    margin-left: -9px;
    font: 600 18px/1.3 var(--font-display);
    color: var(--text);
    transition:
      border-color 0.18s,
      background 0.18s;
  }
  .ghost:hover:not(:disabled) {
    border-color: var(--line-2);
  }
  .ghost:focus-visible {
    outline: none;
    background: var(--field);
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
  }
  .top p {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }
  .chev {
    display: inline-flex;
    transition: transform 0.22s var(--ease);
  }
  .chev.open {
    transform: rotate(90deg);
  }
  .advanced {
    padding: 16px 18px;
    border-radius: var(--radius-sm);
    background: var(--field);
    border: 1px solid var(--line);
    gap: 14px;
  }
</style>
