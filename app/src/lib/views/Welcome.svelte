<script lang="ts">
  import Icon, { type IconName } from '$lib/ui/Icon.svelte';
  import type { View } from '$lib/nav';

  let { go }: { go: (view: View) => void } = $props();

  const choices: { view: View; icon: IconName; title: string; tag: string; text: string }[] = [
    {
      view: 'sources',
      icon: 'sources',
      title: 'Application seule',
      tag: 'Local uniquement',
      text: 'Zanryo lit les quotas de votre abonnement Codex depuis cet ordinateur. Rien n’est envoyé ailleurs, aucun serveur n’est nécessaire.',
    },
    {
      view: 'hub',
      icon: 'hub',
      title: 'Avec un Hub',
      tag: 'Collecte continue et alertes',
      text: 'Un Hub auto-hébergé relève vos quotas en continu et vous alerte même PC éteint. Zanryo reste utilisable seul à tout moment.',
    },
  ];
</script>

<section class="welcome" aria-labelledby="w-title">
  <div class="logo" aria-hidden="true">
    <span class="tile"><span class="kanji">残</span></span>
    <span class="word">Zanryo</span>
  </div>

  <div class="title">
    <h1 id="w-title">Comment voulez-vous utiliser Zanryo&nbsp;?</h1>
    <p class="muted">Vous pourrez changer d’avis plus tard, dans le Hub ou les Sources locales.</p>
  </div>

  <div class="choices">
    {#each choices as choice (choice.view)}
      <button type="button" class="choice" onclick={() => go(choice.view)}>
        <span class="ico"><Icon name={choice.icon} size={22} /></span>
        <span class="tag">{choice.tag}</span>
        <strong>{choice.title}</strong>
        <span class="text">{choice.text}</span>
        <span class="go" aria-hidden="true"><Icon name="chevron" size={16} /></span>
      </button>
    {/each}
  </div>
</section>

<style>
  .welcome {
    max-width: 760px;
    margin: 0 auto;
    padding-top: clamp(8px, 4vh, 40px);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 34px;
    text-align: center;
  }
  .logo {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
  }
  .tile {
    display: grid;
    place-items: center;
    width: 68px;
    height: 68px;
    border-radius: 20px;
    background: linear-gradient(155deg, rgba(246, 185, 210, 0.2), rgba(168, 41, 99, 0.16));
    box-shadow:
      inset 0 0 0 1px rgba(246, 185, 210, 0.34),
      inset 0 1px 0 rgba(255, 232, 245, 0.25),
      0 18px 36px -18px rgba(216, 66, 127, 0.8);
  }
  .kanji {
    font: 400 38px/1 var(--font-kanji);
    background: linear-gradient(135deg, #fbd3e4, var(--berry));
    -webkit-background-clip: text;
    background-clip: text;
    color: transparent;
  }
  .word {
    font: 400 13px/1 var(--font-display);
    letter-spacing: 0.34em;
    text-transform: uppercase;
    color: var(--text-2);
    padding-left: 0.34em;
  }
  .title {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .choices {
    width: 100%;
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(270px, 1fr));
    gap: 16px;
  }
  .choice {
    appearance: none;
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    padding: 22px 22px 24px;
    text-align: left;
    color: var(--text);
    font: inherit;
    cursor: pointer;
    border-radius: var(--radius);
    border: 1px solid var(--edge);
    background: linear-gradient(160deg, rgba(255, 255, 255, 0.05), transparent 42%), var(--glass);
    backdrop-filter: blur(14px) saturate(1.2);
    -webkit-backdrop-filter: blur(14px) saturate(1.2);
    box-shadow:
      0 16px 36px -22px rgba(0, 0, 0, 0.7),
      inset 0 1px 0 rgba(255, 224, 240, 0.08);
    transition:
      transform 0.3s var(--ease),
      border-color 0.25s,
      background 0.3s var(--ease),
      box-shadow 0.3s var(--ease);
  }
  .choice:hover {
    transform: translateY(-3px);
    border-color: rgba(246, 185, 210, 0.5);
    background: linear-gradient(160deg, rgba(246, 185, 210, 0.12), transparent 50%), var(--glass-hi);
    box-shadow:
      0 24px 44px -22px rgba(216, 66, 127, 0.55),
      inset 0 1px 0 rgba(255, 224, 240, 0.14);
  }
  .choice:active {
    transform: translateY(-1px);
  }
  .choice:focus-visible {
    outline: 2px solid var(--rose);
    outline-offset: 3px;
  }
  .ico {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    margin-bottom: 6px;
    border-radius: 12px;
    color: var(--rose);
    background: rgba(246, 185, 210, 0.1);
    box-shadow: inset 0 0 0 1px rgba(246, 185, 210, 0.22);
  }
  .tag {
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.14em;
    text-transform: uppercase;
    color: var(--rose-2);
  }
  strong {
    font: 400 21px/1.25 var(--font-display);
  }
  .text {
    font-size: 13.5px;
    line-height: 1.55;
    color: var(--text-2);
    padding-right: 26px;
  }
  .go {
    position: absolute;
    right: 18px;
    bottom: 20px;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 50%;
    color: var(--text-2);
    box-shadow: inset 0 0 0 1px var(--edge-hi);
    transition:
      transform 0.3s var(--ease),
      color 0.2s,
      background 0.2s,
      box-shadow 0.2s;
  }
  .choice:hover .go {
    transform: translateX(3px);
    color: #fff;
    background: linear-gradient(135deg, var(--berry), var(--berry-deep));
    box-shadow: none;
  }
</style>
