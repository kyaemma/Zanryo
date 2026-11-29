<script lang="ts">
  import { backend } from '$lib/backend';
  import { app } from '$lib/store.svelte';
  import type { QuotaSource } from '$lib/model';
  import { providerOf } from '$lib/providers';
  import ConfirmDialog from './ConfirmDialog.svelte';
  import Icon from './Icon.svelte';

  /** Bouton « Supprimer » d’une source, quelle que soit son origine, avec une confirmation qui dit ce qui part. */
  let { source }: { source: QuotaSource } = $props();
  let open = $state(false);
  const busyKey = $derived(`remove:${source.key}`);
  const provider = $derived(providerOf(source.provider).name);

  async function remove() {
    if (source.origin === 'local') {
      await app.saveConfig(busyKey, (config) => (config.sources = config.sources.filter((s) => s.id !== source.id)), `${source.label} retirée.`);
    } else {
      await app.run(busyKey, async () => (app.snapshot = await backend.deleteHubSource(source.id)), `${source.label} supprimée du Hub.`);
    }
    open = false;
  }
</script>

<button
  class="btn quiet small"
  type="button"
  aria-label={`Supprimer ${source.label}`}
  title="Supprimer"
  disabled={app.snapshot?.read_only || !!app.busy[busyKey]}
  onclick={() => (open = true)}
>
  <Icon name="trash" size={14} />
</button>

<ConfirmDialog
  bind:open
  title={source.origin === 'local' ? 'Retirer cette source ?' : 'Supprimer cette source du Hub ?'}
  confirmLabel={source.origin === 'local' ? 'Retirer' : 'Supprimer'}
  danger
  busy={!!app.busy[busyKey]}
  onconfirm={remove}
>
  {#if source.origin === 'local'}
    <p><strong>{source.label}</strong> ne sera plus lue sur ce PC. Votre session {provider} n’est pas touchée.</p>
  {:else if source.origin === 'hub'}
    <p>
      Le Hub arrête de collecter <strong>{source.label}</strong>, efface son historique et la session {provider} qu’il gardait. Pour la
      suivre à nouveau, il faudra reconnecter le compte.
    </p>
  {:else}
    <p>
      Les relevés <strong>{source.label}</strong> envoyés par un autre ordinateur sont effacés du Hub. S’il les envoie encore, ils
      reviendront : coupez d’abord l’envoi sur cet ordinateur-là.
    </p>
  {/if}
</ConfirmDialog>
