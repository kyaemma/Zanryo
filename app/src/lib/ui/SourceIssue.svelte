<script lang="ts">
  import { collectionIssue } from '$lib/diagnostics';
  import Icon from './Icon.svelte';
  let { error }: { error: string } = $props();
  const issue = $derived(collectionIssue(error));
</script>

<div class="issue" role="status">
  <Icon name="warn" size={15} />
  <div><p>{issue.title}</p><details><summary>Comprendre le problème</summary><p>{issue.help}</p><code class="selectable">{issue.code}</code></details></div>
</div>

<style>
  .issue { display: flex; align-items: flex-start; gap: 9px; padding: 11px 13px; border: 1px solid var(--line); border-left: 2px solid var(--warn); border-radius: var(--radius-sm); background: var(--field); font-size: 12px; }
  .issue > :global(svg) { color: var(--warn); flex: none; margin-top: 2px; }
  summary { cursor: pointer; color: var(--text-3); margin-top: 4px; font-size: 11.5px; }
  details p { color: var(--text-2); margin-top: 8px; max-width: 70ch; }
  code { display: block; color: var(--text-3); margin-top: 7px; font-size: 10.5px; overflow-wrap: anywhere; }
</style>
