<script lang="ts">
  import { app } from '$lib/store.svelte';
  import Icon from '$lib/ui/Icon.svelte';
  import SourceRow from './SourceRow.svelte';
  import SourceSetup from './SourceSetup.svelte';
  const snapshot = $derived(app.snapshot!);
  // Sans source, l’ajout est la seule chose à faire : le panneau est ouvert d’emblée.
  let adding = $state(false);
  const open = $derived(adding || snapshot.sources.length === 0);
</script>

<div class="stack page">
  <header class="head">
    <div class="stack" style="gap: 4px">
      <span class="eyebrow">Sources locales</span>
      <h1>Sur cet ordinateur</h1>
      <p class="muted lede">
        Zanryo lit vos CLI déjà connectées, en lecture seule. La collecte continue fenêtre réduite ou masquée dans la zone de notification&nbsp;;
        quitter Zanryo l’arrête.
      </p>
    </div>
    {#if snapshot.sources.length > 0}
      <button class="btn" type="button" aria-expanded={open} onclick={() => (adding = !adding)}>
        <Icon name={open ? 'close' : 'plus'} size={15} />{open ? 'Fermer' : 'Ajouter une source'}
      </button>
    {/if}
  </header>

  {#if open}
    <!-- Seul un ajout local referme le panneau : un ajout Hub ouvre une fenêtre de connexion qui vit dans ce composant. -->
    <SourceSetup target="local" added={(_, where) => { if (where === 'local') adding = false; }} />
  {/if}

  {#each snapshot.sources as view (view.source.id)}
    <SourceRow {view} />
  {/each}
</div>

<style>
  .page { gap: 22px; }
  .head { display: flex; align-items: flex-end; justify-content: space-between; gap: 18px; flex-wrap: wrap; }
  .lede { max-width: 62ch; }
</style>
