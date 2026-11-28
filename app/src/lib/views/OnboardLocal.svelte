<script lang="ts">
  import { backend } from '$lib/backend';
  import { app, errorMessage } from '$lib/store.svelte';
  import { localSources } from '$lib/model';
  import { providerOf } from '$lib/providers';
  import { stageOf, type StageKind } from '$lib/sourceState';
  import Icon from '$lib/ui/Icon.svelte';
  import SourcePanel from '$lib/ui/SourcePanel.svelte';
  import SourceStatus from '$lib/ui/SourceStatus.svelte';
  import StepFrame from '$lib/ui/StepFrame.svelte';
  import SourceSetup from './SourceSetup.svelte';
  let { back, finish, other }: { back: () => void; finish: () => void; other: () => void } = $props();
  const steps = ['Source', 'Lecture'];
  const snapshot = $derived(app.snapshot!);
  let addedId = $state<string | null>(null);
  let busy = $state(false);
  let error = $state('');
  const source = $derived(addedId ? localSources(snapshot).find((s) => s.id === addedId) ?? null : null);
  const stage = $derived(source ? stageOf(source) : null);
  const reading = $derived(!!source && (source.collecting || (source.health === 'missing' && !source.error)));
  const failed = $derived(!!source && !reading && (!!source.error || source.gauges.length === 0));
  const ready = $derived(!!source && !reading && !failed);
  const name = $derived(source ? providerOf(source.provider).name : '');

  // Le titre de l’échec dit ce qui bloque ; le détail technique reste replié.
  const failTitle: Partial<Record<StageKind, string>> = {
    cli: 'La CLI est introuvable',
    auth: 'Connexion à l’abonnement requise',
    quota: 'Quotas indisponibles pour le moment',
    method: 'Version de la CLI incompatible',
    identity: 'Compte à vérifier',
  };

  async function retry() {
    if (!addedId || busy) return;
    busy = true; error = '';
    try { app.snapshot = await backend.refresh(addedId); }
    catch (e) { error = errorMessage(e); }
    finally { busy = false; }
  }
</script>

{#if !source}
  <StepFrame {steps} current={0} title="Ajoutez votre source" lead="Choisissez le fournisseur à suivre sur cet ordinateur." plain stickyFooter={false} {error} back={{ label: 'Retour', run: back, disabled: busy }}>
    <SourceSetup target="local" embedded added={(id, target) => { if (target === 'local') addedId = id; }} />
    {#snippet actions()}<button class="btn quiet" type="button" onclick={finish}>Terminer</button>{/snippet}
  </StepFrame>
{:else if reading}
  <StepFrame {steps} current={1} title="Première lecture" lead="Zanryo interroge le fournisseur, quelques secondes tout au plus." {error} back={{ label: 'Continuer sans attendre', run: finish, disabled: busy }}>
    <div class="reading" role="status">
      <span class="spin"><Icon name="refresh" size={22} /></span>
      <div class="stack" style="gap: 3px">
        <strong>Lecture de « {source?.label} »…</strong>
        <span class="faint small">Votre session {name} est consultée en lecture seule.</span>
      </div>
    </div>
    {#snippet actions()}
      <button class="btn" type="button" disabled={busy || source?.collecting} onclick={retry}>Lire maintenant</button>
    {/snippet}
  </StepFrame>
{:else if failed && source && stage}
  <StepFrame
    {steps}
    current={1}
    title={failTitle[stage.kind] ?? 'La lecture n’a pas abouti'}
    lead="La source est enregistrée, mais aucun quota n’a encore pu être lu."
    {error}
    back={{ label: 'Gérer mes sources', run: finish, disabled: busy }}
  >
    <div class="fail {stage.tone}">
      <SourceStatus {source} {stage} />
    </div>
    {#snippet actions()}
      <button class="btn quiet" type="button" onclick={finish}>Terminer quand même</button>
    {/snippet}
  </StepFrame>
{:else if ready}
  <StepFrame
    {steps}
    current={2}
    title="Tout est prêt"
    lead="Voici ce qu’il vous reste. Zanryo continue ensuite tout seul et vous alerte tant qu’il tourne."
    plain
    back={{ label: 'Gérer mes sources', run: finish, disabled: busy }}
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
  .reading { display: flex; align-items: center; gap: 16px; padding: 20px 0; }
  .centered { text-align: center; }
  .fail { padding: 14px 16px; border-radius: var(--radius-sm); border: 1px solid var(--line); border-left: 3px solid var(--text-3); background: var(--field); }
  .fail.warn { border-left-color: var(--warn); }
  .fail.bad { border-left-color: var(--bad); }
  .fail.info { border-left-color: var(--info); }
</style>
