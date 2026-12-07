<script lang="ts">
  import { backend } from '$lib/backend';
  import { app } from '$lib/store.svelte';
  import type { QuotaSource } from '$lib/model';
  import { providerOf } from '$lib/providers';
  import ConfirmDialog from './ConfirmDialog.svelte';
  import Icon from './Icon.svelte';
  import { tr } from '$lib/i18n.svelte';

  /** Bouton « Supprimer » d’une source, quelle que soit son origine, avec une confirmation qui dit ce qui part. */
  let { source }: { source: QuotaSource } = $props();
  let open = $state(false);
  let removal: { source: QuotaSource; snapshotRevision: number; hubContextRevision: number } | null = null;
  const busyKey = $derived(`remove:${source.key}`);
  const provider = $derived(providerOf(source.provider).name);

  function confirmRemoval() {
    const snapshot = app.snapshot;
    if (!snapshot) return;
    removal = { source, snapshotRevision: snapshot.snapshot_revision, hubContextRevision: snapshot.hub_context_revision };
    open = true;
  }

  async function remove() {
    if (!removal) return;
    const { source: selected, snapshotRevision, hubContextRevision } = removal;
    const key = `remove:${selected.key}`;
    if (selected.origin === 'local') {
      await app.changeConfig(key, { kind: 'remove_source', id: selected.id }, tr(`${selected.label} retirée.`, `${selected.label} removed.`), snapshotRevision);
    } else {
      await app.run(key, async () => (app.snapshot = await backend.deleteHubSource(selected.id, hubContextRevision)), tr(`${selected.label} supprimée du Hub.`, `${selected.label} deleted from the Hub.`));
    }
    open = false;
  }
</script>

<button
  class="btn quiet small"
  type="button"
  aria-label={tr(`Supprimer ${source.label}`, `Remove ${source.label}`)}
  title={tr('Supprimer', 'Remove')}
  disabled={app.snapshot?.read_only || !!app.busy[busyKey]}
  onclick={confirmRemoval}
>
  <Icon name="trash" size={14} />
</button>

<ConfirmDialog
  bind:open
  title={source.origin === 'local' ? tr('Retirer cette source ?', 'Remove this source?') : tr('Supprimer cette source du Hub ?', 'Delete this source from the Hub?')}
  confirmLabel={source.origin === 'local' ? tr('Retirer', 'Remove') : tr('Supprimer', 'Delete')}
  danger
  busy={!!app.busy[busyKey]}
  onconfirm={remove}
>
  {#if source.origin === 'local'}
    <p>
      <strong>{source.label}</strong>
      {tr(`ne sera plus lue sur ce PC. Votre session ${provider} n’est pas touchée.`, `will no longer be read on this PC. Your ${provider} session is not affected.`)}
    </p>
  {:else if source.origin === 'hub'}
    <p>
      {tr('Le Hub arrête de collecter ', 'The Hub stops collecting ')}<strong>{source.label}</strong>{tr(
        `, efface son historique et la session ${provider} qu’il gardait. Pour la suivre à nouveau, il faudra reconnecter le compte.`,
        `, deletes its history and the ${provider} session it kept. To follow it again, the account will need to be reconnected.`
      )}
    </p>
  {:else}
    <p>
      {tr('Les relevés ', 'Readings ')}<strong>{source.label}</strong>{tr(
        ' envoyés par un autre ordinateur sont effacés du Hub. S’il les envoie encore, ils reviendront : coupez d’abord l’envoi sur cet ordinateur-là.',
        ' sent from another computer are deleted from the Hub. If that computer keeps sending them, they will come back: stop sending from that computer first.'
      )}
    </p>
  {/if}
</ConfirmDialog>
