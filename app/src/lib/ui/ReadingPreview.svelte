<script lang="ts">
  import type { QuotaSource } from '$lib/model';
  import { prefs } from '$lib/prefs.svelte';
  import { providerOf } from '$lib/providers';
  import ProviderMark from './ProviderMark.svelte';
  import { tr } from '$lib/i18n.svelte';

  /**
   * Première lecture : la carte de la source est déjà dessinée, seuls les chiffres manquent.
   * Aucune durée de fenêtre ni étape n’est affichée : rien n’est connu avant la réponse de la CLI.
   * Les jauges fantômes suivent le style choisi (anneaux ou barres) pour que le résultat prenne leur place.
   */
  let { source }: { source: QuotaSource } = $props();
  const name = $derived(providerOf(source.provider).name);
</script>

<section class="panel preview" role="status" aria-label={tr(`Lecture de « ${source.label} »`, `Reading “${source.label}”`)}>
  <header>
    <ProviderMark provider={source.provider} size={34} />
    <div class="grow">
      <h3>{source.label}</h3>
      <p class="meta"><span class="spinner" aria-hidden="true"></span>{tr('Cet ordinateur · lecture en cours', 'This computer · reading in progress')}</p>
    </div>
    <span class="lock" title={tr(`Votre session ${name} est consultée en lecture seule.`, `Your ${name} session is read-only.`)}>
      <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" aria-hidden="true">
        <rect x="5" y="11" width="14" height="10" rx="2" /><path d="M8 11V8a4 4 0 0 1 8 0v3" />
      </svg>
      {tr('Lecture seule', 'Read only')}
    </span>
  </header>
  <span class="sr-only">{tr(`Votre session ${name} est consultée en lecture seule.`, `Your ${name} session is read-only.`)}</span>

  <div class="gauges" class:bars={prefs.gauge === 'bars'} aria-hidden="true">
    {#each [0, 1] as i (i)}
      {#if prefs.gauge === 'rings'}
        <div class="ghost-ring">
          <svg viewBox="0 0 108 108" style:animation-delay="{-0.6 * i}s">
            <circle cx="54" cy="54" r="45" class="track" />
            <circle cx="54" cy="54" r="45" class="arc" />
          </svg>
          <div class="lines"><i class="title" style:width="38%"></i><i style:width="80%"></i><i style:width="55%"></i></div>
        </div>
      {:else}
        <div class="ghost-bar">
          <div class="head"><i style:width="22%"></i><i style:width="14%"></i></div>
          <div class="track"></div>
          <i style:width="46%"></i>
        </div>
      {/if}
    {/each}
  </div>
</section>

<style>
  .preview {
    position: relative;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 16px 20px 18px;
    text-align: left;
  }
  /* Reflet qui balaie la carte : le seul mouvement, discret. */
  .preview::after {
    content: '';
    position: absolute;
    inset: 0;
    pointer-events: none;
    background: linear-gradient(100deg, transparent 30%, rgba(255, 255, 255, 0.045) 50%, transparent 70%);
    transform: translateX(-100%);
    animation: sweep 1.8s ease-in-out infinite;
  }
  header {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  h3 {
    font: 600 16px/1.3 var(--font-display);
    overflow-wrap: anywhere;
  }
  .meta {
    display: flex;
    align-items: center;
    gap: 7px;
    margin-top: 1px;
    font-size: 12px;
    color: var(--text-3);
  }
  .spinner {
    width: 11px;
    height: 11px;
    border-radius: 50%;
    border: 1.6px solid var(--line-2, #3a3b45);
    border-top-color: var(--accent-hi);
    animation: spin 0.9s linear infinite;
  }
  .lock {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 22px;
    padding: 0 9px;
    border-radius: 999px;
    background: var(--accent-wash);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 30%, transparent);
    color: var(--accent-hi);
    font-size: 11px;
    font-weight: 600;
    white-space: nowrap;
  }
  .gauges {
    display: flex;
    flex-wrap: wrap;
    gap: 18px 34px;
    padding-top: 14px;
    border-top: 1px solid var(--line);
  }
  /* Même grille que les anneaux de SourcePanel : chaque fenêtre prend sa part de la carte, filet entre colonnes. */
  .gauges:not(.bars) {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(250px, 1fr));
    gap: 18px 0;
    margin-left: -25px;
    clip-path: inset(0 0 0 25px);
  }
  .gauges.bars {
    flex-direction: column;
    gap: 16px;
  }
  i {
    display: block;
    height: 10px;
    border-radius: 6px;
    background: color-mix(in srgb, var(--line) 80%, transparent);
  }
  .ghost-ring {
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 20px;
    padding: 2px 20px 2px 24px;
    border-left: 1px solid var(--line);
  }
  .ghost-ring svg {
    flex: none;
    width: 104px;
    height: 104px;
    animation: spin 2.2s linear infinite;
  }
  .ghost-ring circle {
    fill: none;
    stroke-width: 6;
  }
  .ghost-ring .track {
    stroke: color-mix(in srgb, var(--line) 75%, transparent);
  }
  .ghost-ring .arc {
    stroke: color-mix(in srgb, var(--accent) 35%, var(--line));
    stroke-linecap: round;
    stroke-dasharray: 50 233;
  }
  .lines .title {
    height: 14px;
    margin-bottom: 4px;
  }
  .lines {
    flex: 1;
    display: grid;
    gap: 9px;
  }
  .ghost-bar {
    display: flex;
    flex-direction: column;
    gap: 9px;
  }
  .ghost-bar .head {
    display: flex;
    justify-content: space-between;
  }
  .ghost-bar .track {
    position: relative;
    overflow: hidden;
    height: 8px;
    border-radius: 2px;
    background: var(--field);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .ghost-bar .track::before {
    content: '';
    position: absolute;
    top: 0;
    bottom: 0;
    width: 30%;
    background: linear-gradient(90deg, transparent, color-mix(in srgb, var(--accent) 35%, transparent), transparent);
    animation: slide 1.8s ease-in-out infinite;
  }
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  @keyframes sweep {
    to {
      transform: translateX(100%);
    }
  }
  @keyframes slide {
    from {
      left: -30%;
    }
    to {
      left: 100%;
    }
  }
</style>
