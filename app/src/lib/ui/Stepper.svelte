<script lang="ts">
  import Icon from './Icon.svelte';

  /** `current` : index de l’étape en cours ; `steps.length` signifie « tout est fait ». */
  let { steps, current }: { steps: string[]; current: number } = $props();
</script>

<ol class="stepper" aria-label="Progression">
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
    background: var(--edge-hi);
    transition: background 0.4s var(--ease);
  }
  li.done:not(:last-child)::after {
    background: linear-gradient(90deg, var(--rose-2), var(--edge-hi));
  }
  .dot {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    font-size: 11.5px;
    border: 1px solid var(--edge-hi);
    background: rgba(26, 10, 32, 0.6);
    transition:
      background 0.3s,
      border-color 0.3s,
      color 0.3s,
      box-shadow 0.3s;
  }
  li.now {
    color: var(--text);
  }
  li.now .dot {
    color: var(--rose);
    border-color: rgba(246, 185, 210, 0.7);
    box-shadow: 0 0 14px -2px rgba(236, 134, 178, 0.7);
  }
  li.done {
    color: var(--text-2);
  }
  li.done .dot {
    color: #2a0a1c;
    border-color: transparent;
    background: linear-gradient(135deg, var(--rose), var(--rose-2));
  }
</style>
