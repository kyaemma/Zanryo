<script lang="ts">
  import { backend, type SourceView } from '$lib/backend';
  import { app } from '$lib/store.svelte';
  import { ago, clock } from '$lib/format';
  import { tr } from '$lib/i18n.svelte';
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
  let removal: { id: string; snapshotRevision: number } | null = null;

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

  async function saveLabel() {
    if (!labelDirty) return;
    if (!labelValid) {
      label = view.source.label;
      app.fail(tr('Le libellé doit contenir entre 1 et 120 octets.', 'The label must be between 1 and 120 bytes.'));
      return;
    }
    const done = await app.run(`source:${id}`, async () => (app.snapshot = await backend.renameSource(id, label.trim())), tr('Libellé enregistré.', 'Label saved.'));
    if (!done) label = view.source.label;
  }
  const refresh = () => app.run(`refresh:${id}`, async () => (app.snapshot = await backend.refresh(id)));
  function startRemoval() {
    if (!app.snapshot) return;
    removal = { id, snapshotRevision: app.snapshot.snapshot_revision };
    confirmRemove = true;
  }
  async function remove() {
    if (!removal) return;
    await app.changeConfig(`remove:${removal.id}`, { kind: 'remove_source', id: removal.id }, tr('Source retirée.', 'Source removed.'), removal.snapshotRevision);
  }
</script>

<article class="panel row-card" class:off={!view.source.enabled}>
  <div class="top">
    <ProviderMark provider={info.provider} size={36} />
    <div class="grow stack" style="gap: 4px">
      <input
        class="ghost"
        aria-label={tr('Libellé de la source', 'Source label')}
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
        {#if view.collecting}{tr('Collecte en cours…', 'Collecting…')}{:else}{tr('dernier essai ', 'last try ')}{ago(view.last_attempt, app.now)}{/if}
        {#if view.latest}<span aria-hidden="true">·</span> {tr('mesure du ', 'reading from ')}{clock(view.latest.observed_at)}{/if}
      </p>
    </div>
    <div class="row">
      <button class="btn small" type="button" disabled={!view.source.enabled || view.collecting || readOnly || app.busy[`refresh:${id}`]} onclick={refresh}>
        <Icon name="refresh" size={14} />{view.collecting || app.busy[`refresh:${id}`] ? tr('Collecte…', 'Collecting…') : tr('Actualiser', 'Refresh')}
      </button>
    </div>
  </div>

  <SourceStatus source={info} {stage} />

  <div class="row spread wrap">
    <Toggle
      checked={view.source.enabled}
      label={tr('Surveiller cette source', 'Monitor this source')}
      hint={view.source.enabled
        ? tr('Zanryo tente une lecture selon l’intervalle des réglages. Une source surveillée peut quand même échouer.', 'Zanryo tries a reading at the interval set in Settings. A monitored source can still fail.')
        : tr('En pause : la dernière mesure est conservée, signalée comme ancienne.', 'Paused: the last reading is kept and marked as old.')}
      disabled={readOnly || app.busy[`source:${id}`]}
      onchange={(value) => app.changeConfig(`source:${id}`, { kind: 'source_enabled', id, enabled: value }, value ? tr('Surveillance reprise.', 'Monitoring resumed.') : tr('Surveillance en pause.', 'Monitoring paused.'))}
    />
    <div class="row">
      <button class="btn quiet small" type="button" aria-expanded={advanced} onclick={() => (advanced = !advanced)}>
        <span class="chev" class:open={advanced}><Icon name="chevron" size={14} /></span>{tr('Avancé', 'Advanced')}
      </button>
      <button class="btn quiet small danger" type="button" disabled={readOnly} onclick={startRemoval}>
        <Icon name="trash" size={14} />{tr('Retirer', 'Remove')}
      </button>
    </div>
  </div>

  {#if advanced}
    <div class="advanced stack">
      {#if hubSources.length || view.source.hub_source_id}
        <label class="field"><span class="label">{tr('Responsable des alertes pour ce compte', 'Alert owner for this account')}</span>
          <select class="input" value={view.source.hub_source_id ?? ''} disabled={readOnly || app.busy[`source:${id}`]}
            onchange={(event) => app.changeConfig(`source:${id}`, {
              kind: 'source_link', id, hub_source_id: event.currentTarget.value || null, hub_context_revision: app.snapshot!.hub_context_revision,
            }, tr('Responsable des alertes enregistré.', 'Alert owner saved.'))}>
            <option value="">{tr('Cet ordinateur (ou le Hub si synchronisation activée)', 'This computer (or the Hub if sync is on)')}</option>
            {#if view.source.hub_source_id && !hubSources.some((s) => s.id === view.source.hub_source_id)}<option value={view.source.hub_source_id}>{tr('Source Hub liée — actuellement indisponible', 'Linked Hub source — currently unavailable')}</option>{/if}
            {#each hubSources as source}<option value={source.id}>{tr('Hub — même compte que « ', 'Hub — same account as “')}{source.label}{tr(' »', '”')}</option>{/each}
          </select>
          <span class="hint">{tr('Une liaison conserve la collecte locale, mais réserve les alertes au Hub et empêche une seconde synchronisation. Elle reste active si le Hub est inaccessible.', 'A link keeps local collection, but reserves alerts for the Hub and prevents a second sync. It stays active if the Hub is unreachable.')}</span>
        </label>
      {/if}
      <p class="faint small">
        {tr('Zanryo lit une session fournisseur ', 'Zanryo reads an already signed-in provider session; ')}<strong>{tr('déjà authentifiée', 'already signed in')}</strong>{tr(' ; il ne connecte aucun compte. Laissez vide pour la découverte automatique et le profil de cette machine.', '. It does not sign in any account. Leave empty for automatic discovery and this machine’s profile.')}
      </p>
      <label class="field">
        <span class="label">{tr('Exécutable natif (facultatif)', 'Native executable (optional)')}</span>
        <input class="input mono" bind:value={binary} placeholder={tr('Découverte automatique', 'Automatic discovery')} disabled={readOnly} spellcheck="false" />
        <span class="hint">{tr('Chemin vers le vrai exécutable ; les raccourcis .cmd, .bat et .ps1 sont refusés.', 'Path to the real executable; .cmd, .bat and .ps1 shortcuts are refused.')}</span>
      </label>
      <label class="field">
        <span class="label">{tr('Répertoire du profil (facultatif)', 'Profile directory (optional)')}</span>
        <input class="input mono" bind:value={home} placeholder={tr('Profil de cette machine', 'This machine’s profile')} disabled={readOnly} spellcheck="false" />
        <span class="hint">{tr('Chemin absolu d’un profil déjà connecté.', 'Absolute path to an already signed-in profile.')}</span>
      </label>
      {#if view.identity}
        <p class="faint small">{tr('Empreinte pseudonyme (', 'Pseudonymous fingerprint (')}{view.latest?.identity_kind === 'profile' ? tr('profil, compte non fourni', 'profile, account not provided') : view.latest?.identity_kind === 'cli_cache' ? tr('identité annoncée par la CLI', 'identity reported by the CLI') : tr('compte', 'account')}{tr(') : ', '): ')}<span class="mono">{view.identity.slice(0, 12)}…</span>{tr(' (aucune adresse e-mail n’est conservée).', ' (no email address is stored).')}</p>
      {/if}
      <div class="row">
        <button
          class="btn primary small"
          type="button"
          disabled={!advancedDirty || readOnly || app.busy[`source:${id}`]}
          onclick={() =>
            app.changeConfig(`source:${id}`, {
              kind: 'source_profile', id,
              binary: binary.trim() !== savedBinary ? binary.trim() : undefined,
              profile: home.trim() !== savedHome ? home.trim() : undefined,
            }, tr('Réglages avancés enregistrés. Actualisez pour revérifier la source.', 'Advanced settings saved. Refresh to check the source again.'))}
        >
          {tr('Enregistrer', 'Save')}
        </button>
        {#if advancedDirty}
          <button
            class="btn quiet small"
            type="button"
            onclick={() => {
              binary = view.source.binary;
              home = (view.source.provider && view.source.provider !== 'codex' ? view.source.profile_dir : view.source.codex_home) ?? '';
            }}>{tr('Rétablir', 'Revert')}</button
          >
        {/if}
      </div>
    </div>
  {/if}
</article>

<ConfirmDialog bind:open={confirmRemove} title={tr('Retirer cette source ?', 'Remove this source?')} confirmLabel={tr('Retirer la source', 'Remove source')} danger onconfirm={remove}>
  <p>
    <strong>{view.source.label}</strong>{tr(' ne sera plus collectée et sa dernière mesure disparaîtra de l’écran. L’historique local déjà enregistré et votre session ', ' will no longer be collected and its last reading will disappear from the screen. The saved local history and your session with ')}{providerOf(info.provider).name}{tr(' ne sont pas touchés.', ' are not touched.')}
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
