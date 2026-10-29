<script lang="ts">
  import { onMount } from 'svelte';
  import { backend, type Config } from '$lib/backend';
  import { app, errorMessage } from '$lib/store.svelte';
  import { localSources } from '$lib/model';
  import Icon from '$lib/ui/Icon.svelte';
  import SourcePanel from '$lib/ui/SourcePanel.svelte';
  import StepFrame from '$lib/ui/StepFrame.svelte';

  let { back, finish, other }: { back: () => void; finish: () => void; other: () => void } = $props();

  const steps = ['Source', 'Lecture'];
  const snapshot = $derived(app.snapshot!);

  let label = $state('Codex');
  let binary = $state('');
  let home = $state('');
  let advanced = $state(false);
  let busy = $state(false);
  let error = $state('');
  /** La source créée par ce parcours : tant qu’elle existe, on est à l’étape « Lecture ». */
  let addedId = $state<string | null>(null);
  let field = $state<HTMLInputElement>();

  const source = $derived(addedId ? (localSources(snapshot).find((s) => s.id === addedId) ?? null) : null);
  const reading = $derived(!!source && (source.collecting || (source.health === 'missing' && !source.error)));
  const failed = $derived(!!source && !reading && (source.health === 'error' || (!!source.error && source.gauges.length === 0)));
  const ready = $derived(!!source && !reading && !failed);

  onMount(() => field?.focus());

  /** Applique une modification de configuration ; l’erreur reste dans le cadre, lisible. */
  async function save(change: (config: Config) => void): Promise<boolean> {
    busy = true;
    error = '';
    try {
      const config = structuredClone($state.snapshot(snapshot.config));
      change(config);
      app.snapshot = await backend.saveConfig(config);
      return true;
    } catch (e) {
      error = errorMessage(e);
      void app.reload();
      return false;
    } finally {
      busy = false;
    }
  }

  async function add(event: SubmitEvent) {
    event.preventDefault();
    if (busy || label.trim() === '') return;
    const id = crypto.randomUUID();
    const name = label.trim();
    const ok = await save((config) =>
      config.sources.push({ id, label: name, enabled: true, binary: binary.trim(), codex_home: home.trim() || null }),
    );
    // Le planificateur lance la première collecte ; la configuration, elle, est déjà enregistrée.
    if (ok) addedId = id;
  }

  /** Retour depuis la lecture : la source créée par ce parcours est retirée pour pouvoir la corriger. */
  async function undo() {
    const id = addedId;
    if (!id) return;
    if (await save((config) => (config.sources = config.sources.filter((s) => s.id !== id)))) {
      addedId = null;
      error = '';
    }
  }

  async function retry() {
    if (!addedId || busy) return;
    busy = true;
    error = '';
    try {
      app.snapshot = await backend.refresh(addedId);
    } catch (e) {
      error = errorMessage(e);
      void app.reload();
    } finally {
      busy = false;
    }
  }
</script>

{#if !source}
  <StepFrame
    {steps}
    current={0}
    title="Ajoutez votre session Codex"
    lead="Zanryo lit la session Codex déjà connectée sur cet ordinateur, en lecture seule. Rien n’est envoyé ailleurs."
    {error}
    back={{ label: 'Retour', run: back, disabled: busy }}
  >
    <form id="ob-local" class="stack" onsubmit={add}>
      <label class="field">
        <span class="label">Nom de la source</span>
        <input class="input" bind:this={field} bind:value={label} required maxlength="120" placeholder="Codex perso" disabled={busy} />
        <span class="hint">Un libellé pour vous y retrouver, par exemple « Codex perso ».</span>
      </label>

      <div>
        <button class="btn quiet small" type="button" aria-expanded={advanced} onclick={() => (advanced = !advanced)}>
          <span class="chev" class:open={advanced}><Icon name="chevron" size={14} /></span>Options avancées
        </button>
      </div>
      {#if advanced}
        <div class="stack adv">
          <label class="field">
            <span class="label">Binaire Codex (facultatif)</span>
            <input class="input mono" bind:value={binary} placeholder="Découverte automatique" spellcheck="false" disabled={busy} />
            <span class="hint">Seulement si Zanryo ne trouve pas codex.exe tout seul.</span>
          </label>
          <label class="field">
            <span class="label">CODEX_HOME (facultatif)</span>
            <input class="input mono" bind:value={home} placeholder="Profil de cette machine" spellcheck="false" disabled={busy} />
            <span class="hint">Chemin absolu d’un profil déjà authentifié.</span>
          </label>
        </div>
      {/if}
      <p class="note faint small"><Icon name="info" size={14} />Codex doit être installé et connecté sur ce PC (commande <span class="mono">codex login</span>).</p>
    </form>
    {#snippet actions()}
      <button class="btn primary" type="submit" form="ob-local" disabled={busy || label.trim() === ''}>
        <Icon name="plus" size={15} />{busy ? 'Ajout…' : 'Ajouter et lire mes quotas'}
      </button>
    {/snippet}
  </StepFrame>
{:else if reading}
  <StepFrame {steps} current={1} title="Première lecture" lead="Zanryo interroge Codex, quelques secondes tout au plus." {error} back={{ label: 'Retour', run: undo, disabled: busy }}>
    <div class="reading" role="status">
      <span class="spin"><Icon name="refresh" size={22} /></span>
      <div class="stack" style="gap: 3px">
        <strong>Lecture de « {source?.label} »…</strong>
        <span class="faint small">Votre session Codex est consultée en lecture seule.</span>
      </div>
    </div>
    {#snippet actions()}
      <button class="btn" type="button" disabled={busy || source?.collecting} onclick={retry}>Lire maintenant</button>
    {/snippet}
  </StepFrame>
{:else if failed}
  <StepFrame
    {steps}
    current={1}
    title="La lecture n’a pas abouti"
    lead="La source est enregistrée, mais Codex n’a pas répondu comme prévu."
    {error}
    back={{ label: 'Modifier la source', run: undo, disabled: busy }}
  >
    <p class="callout bad selectable" role="alert">
      <Icon name="warn" size={16} />
      <span>{source?.error ?? 'Aucune mesure n’a pu être lue.'}</span>
    </p>
    <div class="check">
      <p class="eyebrow">À vérifier</p>
      <ul class="tips faint small">
        <li>Que Codex est installé et que vous êtes connecté (<span class="mono">codex login</span>).</li>
        <li>Si Codex est installé ailleurs, indiquez son chemin dans les options avancées.</li>
      </ul>
    </div>
    {#snippet actions()}
      <button class="btn quiet" type="button" onclick={finish}>Terminer quand même</button>
      <button class="btn primary" type="button" disabled={busy || source?.collecting} onclick={retry}><Icon name="refresh" size={15} />Réessayer</button>
    {/snippet}
  </StepFrame>
{:else if ready}
  <StepFrame
    {steps}
    current={2}
    title="Tout est prêt"
    lead="Voici ce qu’il vous reste. La collecte continue ensuite toute seule."
    plain
    back={{ label: 'Modifier la source', run: undo, disabled: busy }}
    {error}
  >
    {#if source}<SourcePanel {source} now={app.now} />{/if}
    <p class="faint small centered">Vous pourrez ajouter d’autres sources, ou un Hub, à tout moment.</p>
    {#snippet actions()}
      <button class="btn quiet" type="button" onclick={other}>Ajouter aussi un Hub</button>
      <button class="btn primary" type="button" onclick={finish}>Ouvrir mon tableau de bord</button>
    {/snippet}
  </StepFrame>
{/if}

<style>
  .adv {
    gap: 14px;
  }
  .chev {
    display: inline-flex;
    transition: transform 0.22s var(--ease);
  }
  .chev.open {
    transform: rotate(90deg);
  }
  .note {
    display: flex;
    gap: 8px;
    align-items: flex-start;
  }
  .note :global(svg) {
    flex: none;
    margin-top: 2px;
  }
  .reading {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 6px 2px;
  }
  .spin {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    flex: none;
    border-radius: 50%;
    color: var(--text-2);
    background: var(--field);
    box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .spin :global(svg) {
    animation: spin 1.2s linear infinite;
  }
  /* Pistes génériques : sous l’erreur précise, plus discrètes. */
  .check {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-top: 12px;
    border-top: 1px solid var(--line);
  }
  .tips {
    margin: 0;
    padding-left: 18px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .centered {
    text-align: center;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
