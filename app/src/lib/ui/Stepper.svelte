<script lang="ts">
  import Icon from './Icon.svelte';
  import { tr } from '$lib/i18n.svelte';

  /** `current` : index de l’étape en cours ; `steps.length` signifie « tout est fait ». */
  let { steps, current }: { steps: string[]; current: number } = $props();
</script>

<ol class="stepper" aria-label={tr('Progression', 'Progress')}>
  {#each steps as step, i (step)}
    <li class:done={i < current} class:now={i === current} aria-current={i === current ? 'step' : undefined}>
      <span class="dot" aria-hidden="true">{#if i < current}<Icon name="check" size={12} />{:else}{i + 1}{/if}</span>
      <span class="lab">{step}</span>
    </li>
  {/each}
</ol>

<style>
  .stepper {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 0;
  }
  li {
    display: flex;
    align-items: center;
    gap: 9px;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--text-3);
    transition: color 0.3s;
  }
  li:not(:last-child)::after {
    content: '';
    width: 38px;
    height: 1px;
    margin-inline: 14px;
    background: var(--line-2);
    transition: background 0.3s;
  }
  li.done:not(:last-child)::after {
    background: var(--accent-line);
  }
  .dot {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    font-size: 11.5px;
    border: 1px solid var(--line-2);
    background: var(--surface);
    transition:
      background 0.2s,
      border-color 0.2s,
      color 0.2s;
  }
  li.now {
    color: var(--text);
  }
  li.now .dot {
    color: var(--text);
    border-color: var(--accent);
  }
  li.done {
    color: var(--text-2);
  }
  li.done .dot {
    color: var(--accent);
    border-color: var(--accent-line);
    background: var(--accent-wash);
  }
</style>
