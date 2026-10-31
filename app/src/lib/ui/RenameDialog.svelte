<script lang="ts">
  import { app } from '$lib/store.svelte';
  import { checkLabel, problemText } from '$lib/labels';
  import { renamer } from '$lib/rename.svelte';
  import Dialog from './Dialog.svelte';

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

  const problem = $derived(target && snapshot ? checkLabel(snapshot, target, value) : null);
  const unchanged = $derived(target !== null && value.trim() === target.label);
  const busy = $derived(target ? !!app.busy[`rename:${target.key}`] : false);
  const readOnly = $derived(!!snapshot?.read_only);
  const canSave = $derived(!problem && !unchanged && !busy && !readOnly);
  const canRestore = $derived(isHub && target?.hubLabel != null);

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    touched = true;
    if (!canSave) return;
    if (await renamer.save(value)) renamer.open = false;
  }
  async function restore() {
    if (await renamer.save(null)) renamer.open = false;
  }
</script>

<Dialog bind:open={renamer.open} title={isHub ? 'Nom d’affichage de la source' : 'Renommer la source'}>
  {#if target}
    <form class="stack" onsubmit={submit}>
      <label class="field" for={inputId}>
        <span class="label">Nom</span>
        <input
          id={inputId}
          class="input"
          bind:this={input}
          bind:value
          maxlength="120"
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
          {:else if isHub}
            Ce nom n’existe que dans Zanryo, sur cet ordinateur. Le Hub et vos autres appareils gardent le libellé d’origine
            {#if target.hubLabel}« {target.hubLabel} »{:else}de la source{/if}.
          {:else}
            Seul le nom change : l’historique, le compte lu et les réglages de collecte restent intacts.
          {/if}
        </span>
      </label>

      {#if readOnly}
        <p class="callout warn small">Stockage en lecture seule : le nom ne peut pas être enregistré pour l’instant.</p>
      {/if}

      <div class="row actions">
        {#if canRestore}
          <button class="btn quiet" type="button" disabled={busy || readOnly} onclick={restore}>Rétablir le nom d’origine</button>
        {/if}
        <span class="grow"></span>
        <button class="btn" type="button" onclick={() => (renamer.open = false)}>Annuler</button>
        <button class="btn primary" disabled={!canSave}>{busy ? 'Enregistrement…' : 'Enregistrer'}</button>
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
