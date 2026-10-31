<script lang="ts">
  import type { HubTab } from '$lib/nav';
  import NotificationSettings from './NotificationSettings.svelte';
  let { goto }: { goto: (tab: HubTab) => void } = $props();
</script>

<NotificationSettings scope="hub" connect={() => goto('connection')} />
