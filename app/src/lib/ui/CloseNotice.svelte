<script lang="ts">
  import { onMount } from 'svelte';
  import { backend } from '$lib/backend';
  import { app } from '$lib/store.svelte';
  import Dialog from './Dialog.svelte';

  /**
   * Information unique avant de masquer la fenêtre : fermer ne quitte plus Zanryo. Elle n’apparaît que
   * lorsque l’icône de la zone de notification existe vraiment (décidé côté natif).
   */
  let open = $state(false);

  onMount(() => {
    if (!app.native) return;
    let disposed = false;
    let off: (() => void) | undefined;
    backend
      .onCloseNotice(() => (open = true))
      .then((stop) => (disposed ? stop() : (off = stop)))
      .catch(() => {});
    return () => {
      disposed = true;
      off?.();
    };
  });

  async function hide() {
    const done = await app.run('close-hide', async () => (app.snapshot = await backend.confirmCloseToTray()));
    if (done) open = false;
  }
  const quit = () => app.run('close-quit', () => backend.quitApp());
</script>

<Dialog bind:open title="Zanryo continue en arrière-plan">
  <div class="stack body">
    <p>
      Fermer la fenêtre ne quitte plus Zanryo : il reste dans la zone de notification pour continuer à relever vos quotas.
      Réduire la fenêtre ne l’arrête jamais non plus.
    </p>
    <p class="faint small">
      Pour l’arrêter : clic droit sur l’icône, puis « Quitter Zanryo ». Ce comportement se change dans les Réglages. Cette information
      ne s’affiche qu’une fois.
    </p>
  </div>
  <div class="row actions">
    <button class="btn quiet" type="button" onclick={() => (open = false)}>Annuler</button>
    <span class="grow"></span>
    <button class="btn" type="button" onclick={quit} disabled={!!app.busy['close-quit']}>Quitter Zanryo</button>
    <button class="btn primary" type="button" onclick={hide} disabled={!!app.busy['close-hide']}>Continuer en arrière-plan</button>
  </div>
</Dialog>

<style>
  .body {
    gap: 10px;
    font-size: 13.5px;
    color: var(--text-2);
  }
  .actions {
    flex-wrap: wrap;
    padding-top: 4px;
  }
</style>
