<script lang="ts">
  import { app } from '$lib/store.svelte';
  import SourceRow from './SourceRow.svelte';
  import SourceSetup from './SourceSetup.svelte';
  const snapshot = $derived(app.snapshot!);
</script>

<div class="stack page">
  <header class="stack" style="gap: 4px">
    <span class="eyebrow">Sources locales</span>
    <h1>Sur cet ordinateur</h1>
    <p class="muted lede">
      Zanryo lit les sessions fournisseur déjà connectées sur cette machine, en lecture seule. La collecte continue quand la fenêtre est
      réduite, et aussi fenêtre masquée dans la zone de notification ; quitter Zanryo l’arrête.
    </p>
  </header>

  {#if snapshot.sources.length === 0}
    <div class="panel flat empty">
      <h3>Aucune source pour l’instant</h3>
      <p class="muted small">Ajoutez une session ci-dessous : les quotas apparaîtront dans l’aperçu après la première collecte.</p>
    </div>
  {/if}

  {#each snapshot.sources as view (view.source.id)}
    <SourceRow {view} />
  {/each}

  <SourceSetup target="local" />
</div>

<style>
  .page { gap: 22px; }
  .lede { max-width: 62ch; }
  .empty { display: flex; flex-direction: column; gap: 4px; }
</style>
