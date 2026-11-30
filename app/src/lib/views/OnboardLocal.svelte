<script lang="ts">
  import { backend } from '$lib/backend';
  import { app, errorMessage } from '$lib/store.svelte';
  import { localSources } from '$lib/model';
  import { stageOf, type StageKind } from '$lib/sourceState';
  import { tr } from '$lib/i18n.svelte';
  import SourcePanel from '$lib/ui/SourcePanel.svelte';
  import ReadingPreview from '$lib/ui/ReadingPreview.svelte';
  import SourceStatus from '$lib/ui/SourceStatus.svelte';
  import StepFrame from '$lib/ui/StepFrame.svelte';
  import SourceSetup from './SourceSetup.svelte';
  let { back, finish, other }: { back: () => void; finish: () => void; other: () => void } = $props();
  const steps = $derived([tr('Source', 'Source'), tr('Lecture', 'Reading')]);
  const snapshot = $derived(app.snapshot!);
  let addedId = $state<string | null>(null);
  let busy = $state(false);
  let error = $state('');
  const source = $derived(addedId ? localSources(snapshot).find((s) => s.id === addedId) ?? null : null);
  const stage = $derived(source ? stageOf(source) : null);
  const reading = $derived(!!source && (source.collecting || (source.health === 'missing' && !source.error)));
  const failed = $derived(!!source && !reading && (!!source.error || source.gauges.length === 0));
  const ready = $derived(!!source && !reading && !failed);

  // Le titre de l’échec dit ce qui bloque ; le détail technique reste replié.
  const failTitle = $derived<Partial<Record<StageKind, string>>>({
    cli: tr('La CLI est introuvable', 'The CLI was not found'),
    auth: tr('Connexion à l’abonnement requise', 'Subscription sign-in required'),
    quota: tr('Quotas indisponibles pour le moment', 'Quotas unavailable for now'),
    method: tr('Version de la CLI incompatible', 'CLI version not compatible'),
    identity: tr('Compte à vérifier', 'Account to check'),
  });

  async function retry() {
    if (!addedId || busy) return;
    busy = true; error = '';
    try { app.snapshot = await backend.refresh(addedId); }
    catch (e) { error = errorMessage(e); }
    finally { busy = false; }
  }
</script>

{#if !source}
  <StepFrame {steps} current={0} title={tr('Ajoutez votre source', 'Add your source')} lead={tr('Choisissez le fournisseur à suivre sur cet ordinateur.', 'Choose the provider to track on this computer.')} plain stickyFooter={false} {error} back={{ label: tr('Retour', 'Back'), run: back, disabled: busy }}>
    <SourceSetup target="local" embedded added={(id, target) => { if (target === 'local') addedId = id; }} />
    {#snippet actions()}<button class="btn quiet" type="button" onclick={finish}>{tr('Terminer', 'Finish')}</button>{/snippet}
  </StepFrame>
{:else if reading}
  <StepFrame {steps} current={1} title={tr('Première lecture', 'First reading')} lead={tr('Zanryo interroge le fournisseur, quelques secondes tout au plus.', 'Zanryo queries the provider, a few seconds at most.')} plain {error} back={{ label: tr('Continuer sans attendre', 'Continue without waiting'), run: finish, disabled: busy }}>
    {#if source}<ReadingPreview {source} />{/if}
    {#snippet actions()}
      <button class="btn" type="button" disabled={busy || source?.collecting} onclick={retry}>{tr('Lire maintenant', 'Read now')}</button>
    {/snippet}
  </StepFrame>
{:else if failed && source && stage}
  <StepFrame
    {steps}
    current={1}
    title={failTitle[stage.kind] ?? tr('La lecture n’a pas abouti', 'The reading did not succeed')}
    lead={tr('La source est enregistrée, mais aucun quota n’a encore pu être lu.', 'The source is saved, but no quota could be read yet.')}
    {error}
    back={{ label: tr('Gérer mes sources', 'Manage my sources'), run: finish, disabled: busy }}
  >
    <div class="fail {stage.tone}">
      <SourceStatus {source} {stage} />
    </div>
    {#snippet actions()}
      <button class="btn quiet" type="button" onclick={finish}>{tr('Terminer quand même', 'Finish anyway')}</button>
    {/snippet}
  </StepFrame>
{:else if ready}
  <StepFrame
    {steps}
    current={2}
    title={tr('Tout est prêt', 'All set')}
    lead={tr('Voici ce qu’il vous reste. Zanryo continue ensuite tout seul et vous alerte tant qu’il tourne.', 'Here is what you have left. Zanryo then keeps going on its own and alerts you while it runs.')}
    plain
    back={{ label: tr('Gérer mes sources', 'Manage my sources'), run: finish, disabled: busy }}
    {error}
  >
    {#if source}<SourcePanel {source} now={app.now} />{/if}
    <p class="faint small centered">{tr('Vous pourrez ajouter d’autres sources, ou un Hub, à tout moment.', 'You can add other sources, or a Hub, at any time.')}</p>
    {#snippet actions()}
      <button class="btn quiet" type="button" onclick={other}>{tr('Ajouter aussi un Hub', 'Also add a Hub')}</button>
      <button class="btn primary" type="button" onclick={finish}>{tr('Ouvrir mon tableau de bord', 'Open my dashboard')}</button>
    {/snippet}
  </StepFrame>
{/if}

<style>
  .centered { text-align: center; }
  .fail { padding: 14px 16px; border-radius: var(--radius-sm); border: 1px solid var(--line); border-left: 3px solid var(--text-3); background: var(--field); }
  .fail.warn { border-left-color: var(--warn); }
  .fail.bad { border-left-color: var(--bad); }
  .fail.info { border-left-color: var(--info); }
</style>
