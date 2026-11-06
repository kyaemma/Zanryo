<script lang="ts">
  import Icon, { type IconName } from '$lib/ui/Icon.svelte';
  import Logo from '$lib/ui/Logo.svelte';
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
      text: 'Zanryo lit les quotas de vos abonnements compatibles depuis cet ordinateur. Rien n’est envoyé ailleurs, aucun serveur n’est nécessaire.',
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
      <span class="symbol"><Logo size={72} /></span>
      <span class="word">Zanryo <span class="sign">残量</span></span>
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
    gap: 28px;
  }
  .step {
    width: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    animation: step-in 0.28s var(--ease) backwards;
  }
  @keyframes step-in {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
  }

  /* Le symbole se réduit une fois le parcours engagé : la place revient au formulaire. */
  .logo {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
  }
  .symbol {
    display: grid;
    place-items: center;
    width: 72px;
    height: 72px;
    transition:
      width 0.3s var(--ease),
      height 0.3s var(--ease);
  }
  .symbol :global(.logo) {
    width: 100%;
    height: 100%;
  }
  .word {
    display: inline-flex;
    align-items: center;
    gap: 12px;
    font: 600 12px/1 var(--font-display);
    letter-spacing: 0.3em;
    text-transform: uppercase;
    color: var(--text);
  }
  .sign {
    padding-left: 12px;
    border-left: 1px solid var(--line-2);
    font: 400 12px/1 var(--font-kanji);
    letter-spacing: 0.12em;
    color: var(--text-3);
  }
  .logo.small .symbol {
    width: 48px;
    height: 48px;
  }

  .choose {
    width: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 28px;
    text-align: center;
  }
  .title {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .title h1 {
    font-size: 28px;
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
    border: 1px solid var(--line);
    background: var(--surface);
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.35);
    transition:
      border-color 0.14s,
      background 0.14s;
  }
  .choice:hover {
    border-color: var(--line-2);
    background: var(--surface-2);
  }
  .choice:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
    border-radius: var(--radius);
  }
  .ico {
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    margin-bottom: 6px;
    border-radius: var(--radius-sm);
    color: var(--text);
    background: var(--field);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .tag {
    font-size: 10.5px;
    font-weight: 600;
    letter-spacing: 0.12em;
    text-transform: uppercase;
    color: var(--text-3);
  }
  strong {
    font: 600 20px/1.25 var(--font-display);
  }
  .text {
    font-size: 13.5px;
    line-height: 1.55;
    color: var(--text-2);
    padding-right: 30px;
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
    box-shadow: inset 0 0 0 1px var(--line-2);
    transition:
      transform 0.18s var(--ease),
      color 0.14s,
      background 0.14s,
      box-shadow 0.14s;
  }
  /* L’accent n’apparaît que sur l’élément visé : la flèche de la carte survolée. */
  .choice:hover .go,
  .choice:focus-visible .go {
    transform: translateX(2px);
    color: var(--accent-ink);
    background: var(--accent);
    box-shadow: none;
  }
  .later {
    color: var(--text-3);
  }

  /* Fenêtre basse : le symbole passe à côté du titre, tout se resserre. */
  @media (max-height: 680px) {
    .onboard {
      padding-bottom: 20px;
    }
    .inner {
      gap: 16px;
    }
    .logo {
      flex-direction: row;
      gap: 14px;
    }
    .symbol,
    .logo.small .symbol {
      width: 36px;
      height: 36px;
    }
    .choose {
      gap: 18px;
    }
    .title {
      gap: 6px;
    }
    .title h1 {
      font-size: 22px;
    }
    .choice {
      padding: 16px 18px 18px;
      gap: 6px;
    }
    .ico {
      width: 34px;
      height: 34px;
      margin-bottom: 2px;
    }
  }
  @media (max-width: 760px) {
    .onboard {
      padding-inline: 20px;
    }
  }
</style>
