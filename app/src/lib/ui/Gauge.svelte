<script lang="ts">
  import type { Health, QuotaGauge } from '$lib/model';
  import { prefs } from '$lib/prefs.svelte';
  import GaugeBar from './GaugeBar.svelte';
  import GaugeRing from './GaugeRing.svelte';

  /** Une fenêtre de quota, dans la forme choisie dans les Réglages (barres par défaut). */
  /** `detail` : affiche l’identifiant de la fenêtre, utile seulement quand deux fenêtres ont la même durée. */
  let props: { gauge: QuotaGauge | null; health: Health; now: number; emptyText?: string; detail?: boolean } = $props();
</script>

{#if prefs.gauge === 'rings'}
  <GaugeRing {...props} />
{:else}
  <GaugeBar {...props} />
{/if}
