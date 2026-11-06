<script lang="ts">
  import { backend } from '$lib/backend';
  import { app, errorMessage } from '$lib/store.svelte';
  import { localSources } from '$lib/model';
  import Icon from '$lib/ui/Icon.svelte';
  import SourcePanel from '$lib/ui/SourcePanel.svelte';
  import StepFrame from '$lib/ui/StepFrame.svelte';
  import SourceSetup from './SourceSetup.svelte';
  let { back, finish, other }: { back: () => void; finish: () => void; other: () => void } = $props();
  const steps = ['Source', 'Lecture'];
  const snapshot = $derived(app.snapshot!);
  let addedId = $state<string | null>(null);
  let busy = $state(false);
  let error = $state('');
  const source = $derived(addedId ? localSources(snapshot).find((s) => s.id === addedId) ?? null : null);
  const reading = $derived(!!source && (source.collecting || (source.health === 'missing' && !source.error)));
  const failed = $derived(!!source && !reading && (!!source.error || source.gauges.length === 0));
  const ready = $derived(!!source && !reading && !failed);
  async function retry() {
    if (!addedId || busy) return;
    busy = true; error = '';
    try { app.snapshot = await backend.refresh(addedId); }
    catch (e) { error = errorMessage(e); }
    finally { busy = false; }
  }
</script>

{#if !source}
  <StepFrame {steps} current={0} title="Ajoutez votre source" lead="Choisissez le fournisseur et le lieu de collecte." plain stickyFooter={false} {error} back={{ label: 'Retour', run: back, disabled: busy }}>
    <SourceSetup target="local" added={(id, target) => { if (target === 'local') addedId = id; }} />
    {#snippet actions()}<button class="btn quiet" type="button" onclick={finish}>Terminer</button>{/snippet}
  </StepFrame>
{:else if reading}
  <StepFrame {steps} current={1} title="Première lecture" lead="Zanryo interroge le fournisseur, quelques secondes tout au plus." {error} back={{ label: 'Retour', run: finish, disabled: busy }}>
    <div class="reading" role="status">
      <span class="spin"><Icon name="refresh" size={22} /></span>
      <div class="stack" style="gap: 3px">
        <strong>Lecture de « {source?.label} »…</strong>
        <span class="faint small">Votre session fournisseur est consultée en lecture seule.</span>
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
    lead="La source est enregistrée, mais le fournisseur n’a pas répondu comme prévu."
    {error}
    back={{ label: 'Gérer mes sources', run: finish, disabled: busy }}
  >
    <p class="callout bad selectable" role="alert">
      <Icon name="warn" size={16} />
      <span>{source?.error ?? 'Aucune mesure n’a pu être lue.'}</span>
    </p>
    <div class="check">
      <p class="eyebrow">À vérifier</p>
      <ul class="tips faint small">
        <li>Que la CLI est installée et connectée directement avec votre abonnement.</li>
        <li>Si la CLI est installée ailleurs, indiquez son chemin dans les options avancées.</li>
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
  .tips { padding-left: 20px; }
  .centered { text-align: center; }
  .check { display: grid; gap: 8px; }
</style>
