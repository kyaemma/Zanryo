<script lang="ts">
  import { onMount } from 'svelte';
  import { backend } from '$lib/backend';
  import { app } from '$lib/store.svelte';
  import Dialog from './Dialog.svelte';
  import { tr } from '$lib/i18n.svelte';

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

<Dialog bind:open title={tr('Zanryo continue en arrière-plan', 'Zanryo keeps running in the background')}>
  <div class="stack body">
    <p>
      {tr(
        'Fermer la fenêtre ne quitte plus Zanryo : il reste dans la zone de notification pour continuer à relever vos quotas. Réduire la fenêtre ne l’arrête jamais non plus.',
        'Closing the window no longer quits Zanryo: it stays in the notification area to keep tracking your quotas. Minimizing the window never stops it either.'
      )}
    </p>
    <p class="faint small">
      {tr(
        'Pour l’arrêter : clic droit sur l’icône, puis « Quitter Zanryo ». Ce comportement se change dans les Réglages. Cette information ne s’affiche qu’une fois.',
        'To stop it: right-click the icon, then “Quit Zanryo”. This behavior can be changed in Settings. This notice appears only once.'
      )}
    </p>
  </div>
  <div class="row actions">
    <button class="btn quiet" type="button" onclick={() => (open = false)}>{tr('Annuler', 'Cancel')}</button>
    <span class="grow"></span>
    <button class="btn" type="button" onclick={quit} disabled={!!app.busy['close-quit']}>{tr('Quitter Zanryo', 'Quit Zanryo')}</button>
    <button class="btn primary" type="button" onclick={hide} disabled={!!app.busy['close-hide']}>{tr('Continuer en arrière-plan', 'Keep running in the background')}</button>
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
