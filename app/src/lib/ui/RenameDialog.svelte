<script lang="ts">
  import { app } from '$lib/store.svelte';
  import { checkLabel, defaultLabel, problemText } from '$lib/labels';
  import { renamer } from '$lib/rename.svelte';
  import Dialog from './Dialog.svelte';
  import { tr } from '$lib/i18n.svelte';

  const target = $derived(renamer.target);
  const isHub = $derived(target !== null && target.origin !== 'local');
  const snapshot = $derived(app.snapshot);

  let value = $state('');
  let touched = $state(false);
  let input = $state<HTMLInputElement>();
  const inputId = $props.id();

  // Le brouillon repart du nom courant à chaque ouverture, jamais d’une saisie précédente.
  $effect(() => {
    if (renamer.open && target) {
      value = target.label;
      touched = false;
      // Le champ est monté avec la boîte de dialogue : le focus et la sélection se posent juste après.
      queueMicrotask(() => setTimeout(() => { input?.focus(); input?.select(); }, 0));
    }
  });

  // Un champ vidé n’est pas une erreur : la source reprend son nom par défaut.
  const fallback = $derived(target && snapshot ? defaultLabel(snapshot, target) : '');
  const empty = $derived(value.trim() === '');
  const effective = $derived(empty ? fallback : value);
  const problem = $derived(target && snapshot ? checkLabel(snapshot, target, effective) : null);
  const unchanged = $derived(target !== null && effective.trim() === target.label);
  const busy = $derived(target ? !!app.busy[`rename:${target.key}`] : false);
  const readOnly = $derived(!!snapshot?.read_only);
  const canSave = $derived(!problem && !unchanged && !busy && !readOnly);
  const canRestore = $derived(isHub && target?.hubLabel != null);

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    touched = true;
    if (!canSave) return;
    // Source du Hub vidée : on retire l’alias plutôt que d’en enregistrer un identique à l’original.
    if (await renamer.save(empty && isHub ? null : effective)) renamer.open = false;
  }
  async function restore() {
    if (await renamer.save(null)) renamer.open = false;
  }
</script>

<Dialog bind:open={renamer.open} title={isHub ? tr('Nom d’affichage de la source', 'Display name of the source') : tr('Renommer la source', 'Rename source')}>
  {#if target}
    <form class="stack" onsubmit={submit}>
      <label class="field" for={inputId}>
        <span class="label">{tr('Nom', 'Name')}</span>
        <input
          id={inputId}
          class="input"
          bind:this={input}
          bind:value
          maxlength="120"
          placeholder={fallback}
          autocomplete="off"
          spellcheck="false"
          disabled={busy || readOnly}
          aria-invalid={touched && problem ? true : undefined}
          aria-describedby={`${inputId}-hint`}
          oninput={() => (touched = true)}
        />
        <span class="hint" id={`${inputId}-hint`} class:bad={touched && !!problem} role={touched && problem ? 'alert' : undefined}>
          {#if touched && problem}
            {problemText[problem]}
          {:else if empty && !unchanged}
            {tr(
              `Laissé vide, la source reprend son nom ${isHub ? 'd’origine' : 'par défaut'} « ${fallback} ».`,
              `Left empty, the source goes back to its ${isHub ? 'original' : 'default'} name “${fallback}”.`
            )}
          {:else if isHub}
            {tr(
              `Ce nom n’existe que dans Zanryo, sur cet ordinateur. Le Hub et vos autres appareils gardent le libellé d’origine ${target.hubLabel ? `« ${target.hubLabel} »` : 'de la source'}.`,
              `This name only exists in Zanryo, on this computer. The Hub and your other devices keep the original label ${target.hubLabel ? `“${target.hubLabel}”` : 'of the source'}.`
            )}
          {:else}
            {tr(
              'Seul le nom change : l’historique, le compte lu et les réglages de collecte restent intacts.',
              'Only the name changes: the history, the account being read and the collection settings stay intact.'
            )}
          {/if}
        </span>
      </label>

      {#if readOnly}
        <p class="callout warn small">{tr('Stockage en lecture seule : le nom ne peut pas être enregistré pour l’instant.', 'Read-only storage: the name can’t be saved for now.')}</p>
      {/if}

      <div class="row actions">
        {#if canRestore}
          <button class="btn quiet" type="button" disabled={busy || readOnly} onclick={restore}>{tr('Rétablir le nom d’origine', 'Restore original name')}</button>
        {/if}
        <span class="grow"></span>
        <button class="btn" type="button" onclick={() => (renamer.open = false)}>{tr('Annuler', 'Cancel')}</button>
        <button class="btn primary" disabled={!canSave}>{busy ? tr('Enregistrement…', 'Saving…') : tr('Enregistrer', 'Save')}</button>
      </div>
    </form>
  {/if}
</Dialog>

<style>
  .hint.bad {
    color: var(--bad);
  }
  .actions {
    padding-top: 2px;
    flex-wrap: wrap;
  }
</style>
