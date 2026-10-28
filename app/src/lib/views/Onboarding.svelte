<script lang="ts">
  import Icon, { type IconName } from '$lib/ui/Icon.svelte';
  import OnboardHub from './OnboardHub.svelte';
  import OnboardLocal from './OnboardLocal.svelte';

  /** Première configuration : remplace toute l’interface tant que le parcours n’est pas terminé. */
  let { finish }: { finish: () => void } = $props();

  type Path = 'choose' | 'local' | 'hub';
  let path = $state<Path>('choose');

  const choices: { path: Path; icon: IconName; title: string; tag: string; text: string }[] = [
    {
      path: 'local',
      icon: 'sources',
      title: 'Application seule',
      tag: 'Local uniquement',
      text: 'Zanryo lit les quotas de votre abonnement Codex depuis cet ordinateur. Rien n’est envoyé ailleurs, aucun serveur n’est nécessaire.',
    },
    {
      path: 'hub',
      icon: 'hub',
      title: 'Avec un Hub',
      tag: 'Collecte continue et alertes',
      text: 'Un Hub auto-hébergé relève vos quotas en continu et vous alerte même PC éteint. Zanryo reste utilisable seul à tout moment.',
    },
  ];
</script>

<div class="onboard">
  <div class="inner">
    <div class="logo" class:small={path !== 'choose'} aria-hidden="true">
      <span class="tile"><span class="kanji">残</span></span>
      <span class="word">Zanryo</span>
    </div>

    {#key path}
      <div class="step">
        {#if path === 'choose'}
          <section class="choose" aria-labelledby="ob-choose">
            <div class="title">
              <h1 id="ob-choose">Comment voulez-vous utiliser Zanryo&nbsp;?</h1>
              <p class="muted">Ce n’est pas un choix définitif : vous pourrez ajouter un Hub ou des sources locales plus tard.</p>
            </div>

            <div class="choices">
              {#each choices as choice (choice.path)}
                <button type="button" class="choice" onclick={() => (path = choice.path)}>
                  <span class="ico"><Icon name={choice.icon} size={22} /></span>
                  <span class="tag">{choice.tag}</span>
                  <strong>{choice.title}</strong>
                  <span class="text">{choice.text}</span>
                  <span class="go" aria-hidden="true"><Icon name="chevron" size={16} /></span>
                </button>
              {/each}
            </div>

            <button class="btn quiet later" type="button" onclick={finish}>Passer pour l’instant</button>
          </section>
        {:else if path === 'local'}
          <OnboardLocal back={() => (path = 'choose')} {finish} other={() => (path = 'hub')} />
        {:else}
          <OnboardHub back={() => (path = 'choose')} {finish} other={() => (path = 'local')} />
        {/if}
      </div>
    {/key}
  </div>
</div>

<style>
  /* Occupe toute la fenêtre sous la barre de titre ; le contenu est centré, défilable si la fenêtre est basse. */
  .onboard {
    position: relative;
    z-index: 1;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    padding: 0 32px 36px;
  }
  .inner {
    margin: auto;
    width: min(760px, 100%);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 30px;
  }
  .step {
    width: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    animation: step-in 0.45s var(--ease) backwards;
  }
  @keyframes step-in {
    from {
      opacity: 0;
      transform: translateY(10px);
    }
  }

  .logo {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
    transition: gap 0.4s var(--ease);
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
    transition:
      width 0.45s var(--ease),
      height 0.45s var(--ease),
      border-radius 0.45s var(--ease);
  }
  .kanji {
    font: 400 38px/1 var(--font-kanji);
    background: linear-gradient(135deg, #fbd3e4, var(--berry));
    -webkit-background-clip: text;
    background-clip: text;
    color: transparent;
    transition: font-size 0.45s var(--ease);
  }
  .word {
    font: 400 13px/1 var(--font-display);
    letter-spacing: 0.34em;
    text-transform: uppercase;
    color: var(--text-2);
    padding-left: 0.34em;
  }
  .logo.small {
    gap: 10px;
  }
  .logo.small .tile {
    width: 50px;
    height: 50px;
    border-radius: 15px;
  }
  .logo.small .kanji {
    font-size: 28px;
  }

  .choose {
    width: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 30px;
    text-align: center;
  }
  .title {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .title h1 {
    font-size: 31px;
  }
  .title p {
    max-width: 52ch;
    margin-inline: auto;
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
  .later {
    color: var(--text-3);
  }
</style>
