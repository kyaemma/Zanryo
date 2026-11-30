<script lang="ts">
  import { backend } from '$lib/backend';
  import type { QuotaSource } from '$lib/model';
  import { providerOf } from '$lib/providers';
  import type { Stage } from '$lib/sourceState';
  import { app } from '$lib/store.svelte';
  import Icon from './Icon.svelte';
  import { tr } from '$lib/i18n.svelte';

  /**
   * Message d’état d’une source et sa prochaine action. « Rechercher la CLI » relance la vraie
   * détection native, puis une lecture si la CLI est trouvée ; rien n’est simulé.
   */
  let { source, stage }: { source: Pick<QuotaSource, 'id' | 'origin' | 'provider' | 'collecting'>; stage: Stage } = $props();

  const local = $derived(source.origin === 'local');
  const busy = $derived(source.collecting || !!app.busy[`refresh:${source.id}`] || !!app.busy[`detect:${source.id}`]);
  const blocked = $derived(!app.snapshot || app.snapshot.read_only || busy);
  let notFound = $state(false);

  const retry = () => app.run(`refresh:${source.id}`, async () => (app.snapshot = await backend.refresh(source.id)));

  async function detect() {
    notFound = false;
    const config = app.snapshot?.config.sources.find((s) => s.id === source.id);
    if (!config) return;
    const result = await app.run(`detect:${source.id}`, () => backend.providerAvailability($state.snapshot(config)));
    if (!result) return;
    if (result.value.available) await retry();
    else notFound = true;
  }
</script>

{#if stage.message || stage.technical}
  <div class="status {stage.tone}" role="status">
    {#if stage.message}<p>{stage.message}</p>{/if}
    {#if notFound}
      <p class="again">
        {tr(
          `Toujours introuvable. Si vous venez d’installer ${providerOf(source.provider).cli}, redémarrez Zanryo pour qu’il la voie ; sinon indiquez son chemin dans les options avancées de la source.`,
          `Still not found. If you just installed ${providerOf(source.provider).cli}, restart Zanryo so it can see it; otherwise, enter its path in the advanced options of the source.`
        )}
      </p>
    {/if}
    {#if (local && stage.action) || stage.technical}
      <div class="actions">
        {#if local && stage.action === 'detect'}
          <button class="btn small" type="button" disabled={blocked} onclick={detect}>
            <Icon name="refresh" size={14} />{app.busy[`detect:${source.id}`] ? tr('Recherche…', 'Searching…') : tr('Rechercher la CLI', 'Look for the CLI')}
          </button>
        {:else if local && stage.action === 'retry'}
          <button class="btn small" type="button" disabled={blocked} onclick={retry}>
            <Icon name="refresh" size={14} />{busy ? tr('Lecture…', 'Reading…') : tr('Réessayer', 'Try again')}
          </button>
        {/if}
        {#if stage.technical}
          <details>
            <summary>{tr('Détails techniques', 'Technical details')}</summary>
            <p>{stage.technical.help}</p>
            <code class="selectable">{stage.technical.code}</code>
          </details>
        {/if}
      </div>
    {/if}
  </div>
{/if}

<style>
  .status {
    --c: var(--text-3);
    display: flex;
    flex-direction: column;
    gap: 10px;
    font-size: 12.5px;
    line-height: 1.5;
    color: var(--text-2);
  }
  .status > p {
    max-width: 70ch;
  }
  .again {
    color: var(--warn);
  }
  .actions {
    display: flex;
    align-items: flex-start;
    flex-wrap: wrap;
    gap: 6px 14px;
  }
  details {
    padding-top: 5px;
  }
  summary {
    cursor: pointer;
    color: var(--text-3);
    font-size: 11.5px;
  }
  summary:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
    border-radius: 3px;
  }
  details p {
    color: var(--text-2);
    margin-top: 8px;
    max-width: 70ch;
    font-size: 12px;
  }
  code {
    display: block;
    color: var(--text-3);
    margin-top: 6px;
    font-size: 10.5px;
    overflow-wrap: anywhere;
  }
</style>
