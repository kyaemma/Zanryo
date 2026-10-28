<script lang="ts">
  let {
    checked = $bindable(false),
    label,
    hint,
    disabled = false,
    onchange,
  }: { checked?: boolean; label: string; hint?: string; disabled?: boolean; onchange?: (value: boolean) => void } = $props();
</script>

<label class="toggle" class:disabled>
  <input type="checkbox" role="switch" bind:checked {disabled} onchange={() => onchange?.(checked)} />
  <span class="track" aria-hidden="true"><span class="thumb"></span></span>
  <span class="text">
    <span class="label">{label}</span>
    {#if hint}<span class="hint">{hint}</span>{/if}
  </span>
</label>

<style>
  .toggle {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    cursor: pointer;
  }
  .toggle.disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
  input {
    position: absolute;
    opacity: 0;
    width: 1px;
    height: 1px;
  }
  .track {
    flex: none;
    position: relative;
    width: 38px;
    height: 22px;
    margin-top: 1px;
    border-radius: 999px;
    background: rgba(255, 224, 240, 0.1);
    border: 1px solid var(--edge-hi);
    transition:
      background 0.22s var(--ease),
      border-color 0.22s var(--ease);
  }
  .thumb {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--text-2);
    transition:
      transform 0.22s var(--ease),
      background 0.22s var(--ease);
  }
  input:checked + .track {
    background: linear-gradient(135deg, var(--rose-2), var(--berry));
    border-color: transparent;
  }
  input:checked + .track .thumb {
    transform: translateX(16px);
    background: #fff;
  }
  input:focus-visible + .track {
    outline: 2px solid var(--rose);
    outline-offset: 3px;
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .label {
    font-size: 13.5px;
    font-weight: 500;
    color: var(--text);
  }
  .hint {
    font-size: 12px;
    color: var(--text-3);
  }
</style>
