<script lang="ts">
  import type { QuotaSource } from '$lib/model';
  import { prefs } from '$lib/prefs.svelte';
  import { windowChoices } from '$lib/visibility';
  import { tr } from '$lib/i18n.svelte';

  /** Une ligne par fenêtre mesurée de la source : cochée = affichée. */
  let { source }: { source: QuotaSource } = $props();
  const choices = $derived(windowChoices(source));
</script>

{#if choices.length === 0}
  <p class="faint small">{tr('Aucune fenêtre mesurée pour l’instant : elles apparaîtront ici après la première lecture.', 'No window measured yet: they will appear here after the first reading.')}</p>
{:else}
  <ul class="choices" aria-label={tr(`Fenêtres affichées pour ${source.label}`, `Windows shown for ${source.label}`)}>
    {#each choices as choice (choice.id)}
      <li>
        <label class:off={prefs.hiddenSet.has(choice.id)}>
          <input
            type="checkbox"
            checked={!prefs.hiddenSet.has(choice.id)}
            onchange={(e) => prefs.setWindowShown(choice.id, e.currentTarget.checked)}
          />
          <span class="name">{choice.label}</span>
          {#if choice.detail}<span class="detail mono">{choice.detail}</span>{/if}
        </label>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .choices {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  label {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: 32px;
    padding: 0 12px 0 10px;
    border-radius: 999px;
    border: 1px solid var(--line-2);
    background: var(--field);
    font-size: 13px;
    color: var(--text);
    cursor: pointer;
    transition:
      border-color 0.14s,
      color 0.14s,
      opacity 0.14s;
  }
  label:hover {
    border-color: color-mix(in srgb, var(--line-2) 60%, var(--text) 40%);
  }
  label.off {
    color: var(--text-3);
    border-style: dashed;
  }
  label:has(input:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  input {
    accent-color: var(--accent);
    margin: 0;
  }
  .name {
    font-weight: 600;
  }
  .detail {
    font-size: 11.5px;
    color: var(--text-3);
  }
</style>
