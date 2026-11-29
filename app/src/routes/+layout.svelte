<script lang="ts">
  import '../app.css';
  import type { Snippet } from 'svelte';
  import { i18n } from '$lib/i18n.svelte';

  let { children }: { children: Snippet } = $props();
  // Langue du document : lecteurs d’écran, césure et correcteur suivent la langue choisie.
  $effect(() => {
    document.documentElement.lang = i18n.locale;
  });
</script>

{@render children()}
