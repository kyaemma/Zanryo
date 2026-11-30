<script lang="ts">
  import { app } from '$lib/store.svelte';
  import { countdown } from '$lib/format';
  import { remoteSources } from '$lib/model';
  import { providerOf } from '$lib/providers';
  import { hubFlows, type HubFlow } from '$lib/hubFlow.svelte';
  import { tr } from '$lib/i18n.svelte';
  import CopyCode from '$lib/ui/CopyCode.svelte';
  import FillRing from '$lib/ui/FillRing.svelte';
  import Icon from '$lib/ui/Icon.svelte';
  import ProviderMark from '$lib/ui/ProviderMark.svelte';

  /** Carte d’une source Hub en cours d’ajout : elle passe d’une étape à l’autre sur place. */
  let { flow }: { flow: HubFlow } = $props();

  const p = $derived(providerOf(flow.provider));
  const source = $derived(app.snapshot ? remoteSources(app.snapshot).find((s) => s.id === flow.id) : undefined);
  const login = $derived(flow.login);
  const host = $derived(login?.verification_url ? safeHost(login.verification_url) : '');
  const device = $derived(login?.state === 'pending' && !!login.user_code);
  const pasting = $derived(login?.state === 'awaiting_code');
  const working = $derived(flow.stage === 'prepare' || flow.stage === 'reading' || (flow.stage === 'connect' && !device && !pasting));
  let code = $state('');
  let now = $state(Date.now());
  $effect(() => {
    if (flow.stage !== 'connect') return;
    const t = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(t);
  });
  const left = $derived(login?.expires_at ? Math.max(0, Date.parse(login.expires_at) - now) : null);

  const chip = $derived(
    flow.stage === 'live'
      ? { text: tr('En direct', 'Live'), tone: 'ok' }
      : flow.stage === 'problem'
        ? { text: tr('À reprendre', 'To resume'), tone: 'warn' }
        : flow.stage === 'reading'
          ? { text: tr('Première lecture', 'First reading'), tone: 'wait' }
          : flow.stage === 'prepare'
            ? { text: tr('Préparation', 'Preparing'), tone: 'wait' }
            : { text: tr('À connecter', 'To connect'), tone: 'wait' },
  );
  const subtitle = $derived(
    {
      prepare: tr(`Installation de ${p.name} sur le Hub`, `Installing ${p.name} on the Hub`),
      connect: device || pasting ? tr('Connexion du compte', 'Connecting the account') : tr('Le Hub ouvre la connexion…', 'The Hub is opening the sign-in…'),
      reading: tr('Compte autorisé · lecture des quotas', 'Account authorized · reading quotas'),
      live: tr('Mon Hub · première mesure à l’instant', 'My Hub · first measurement just now'),
      problem: flow.problem === 'read' ? tr('Compte connecté · aucune mesure', 'Account connected · no measurement') : tr('Ajout interrompu', 'Adding stopped'),
    }[flow.stage],
  );
  const retryLabel = $derived(
    flow.problem === 'read'
      ? tr('Lire les quotas', 'Read quotas')
      : flow.problem === 'login'
        ? tr('Relancer la connexion', 'Restart sign-in')
        : flow.problem === 'prepare'
          ? tr('Réessayer la préparation', 'Retry preparation')
          : tr('Réessayer', 'Retry'),
  );

  function safeHost(url: string): string {
    try {
      return new URL(url).hostname;
    } catch {
      return '';
    }
  }
  function submit(event: SubmitEvent) {
    event.preventDefault();
    const value = code;
    code = '';
    void flow.submitCode(value);
  }
  // Huit éclats autour de la coche, calculés une fois.
  const sparks = Array.from({ length: 8 }, (_, i) => {
    const a = (i / 8) * Math.PI * 2 + 0.3;
    return { x: Math.cos(a) * 30, y: Math.sin(a) * 30 };
  });
</script>

<article class="flow" class:live={flow.stage === 'live'} class:problem={flow.stage === 'problem'} style:--tone={p.tone} aria-label={tr(`Ajout de ${flow.label}`, `Adding ${flow.label}`)}>
  {#if working}<span class="strip" aria-hidden="true"><i></i></span>{/if}
  <header class="top">
    <span class="markwrap">
      <ProviderMark provider={flow.provider} size={38} />
      {#if flow.stage === 'live'}
        <span class="okbadge" aria-hidden="true"><Icon name="check" size={12} /></span>
        {#each sparks as s, i (i)}<span class="spark" aria-hidden="true" style:--dx="{s.x}px" style:--dy="{s.y}px"></span>{/each}
      {/if}
    </span>
    <div class="who">
      <strong class="selectable">{flow.label}</strong>
      <span class="faint small" role="status">{subtitle}</span>
    </div>
    <span class="chip {chip.tone}">{#if chip.tone === 'ok'}<Icon name="check" size={12} />{/if}{chip.text}</span>
    {#if flow.stage === 'live' || flow.stage === 'problem'}
      <button class="btn quiet small icon" type="button" aria-label={tr('Ranger la carte', 'Put the card away')} title={tr('Ranger', 'Put away')} onclick={() => hubFlows.dismiss(flow)}><Icon name="close" size={14} /></button>
    {/if}
  </header>

  {#if flow.stage === 'prepare'}
    <p class="step muted small">
      {#if flow.version}<Icon name="check" size={14} />{tr(' CLI prête · ', ' CLI ready · ')}{flow.version}{:else}{tr('Téléchargement et vérification de la version officielle…', 'Downloading and verifying the official version…')}{/if}
    </p>
  {:else if flow.stage === 'connect'}
    {#if device && login?.user_code}
      <div class="step stack">
        <span class="muted small">{tr('Saisissez ce code sur', 'Enter this code at')} <strong>{host}</strong></span>
        <div class="row wrap">
          <CopyCode code={login.user_code} />
          <button class="btn primary" type="button" onclick={() => flow.openBrowser()}><Icon name="link" size={15} />{tr('Ouvrir', 'Open')} {host}</button>
        </div>
      </div>
    {:else if pasting}
      <div class="step stack">
        <div class="row wrap">
          <button class="btn primary" type="button" onclick={() => flow.openBrowser()}><Icon name="link" size={15} />{tr('Ouvrir', 'Open')} {host || p.name}</button>
          <span class="faint small">{tr('Autorisez', 'Authorize')} {p.name}{tr(', puis collez le code obtenu.', ', then paste the code you got.')}</span>
        </div>
        <form class="paste" onsubmit={submit}>
          <label class="field grow">
            <span class="label">{tr('Code donné par', 'Code provided by')} {p.name}</span>
            <input class="input mono" type="password" bind:value={code} autocomplete="off" spellcheck="false" maxlength="1024" disabled={flow.busy} />
          </label>
          <button class="btn" disabled={flow.busy || !code.trim()}>{tr('Valider', 'Confirm')}</button>
        </form>
      </div>
    {/if}
    {#if device || pasting}
      <div class="row foot">
        {#if left !== null}<span class="faint small">{tr('Expire dans', 'Expires in')} {countdown(left)}</span>{/if}
        <button class="btn quiet small" type="button" disabled={flow.busy} onclick={() => flow.cancel()}>{tr('Annuler', 'Cancel')}</button>
      </div>
    {/if}
  {:else if flow.stage === 'reading'}
    <div class="gauges">
      <FillRing now={app.now} mode="ghost" />
      <FillRing now={app.now} mode="ghost" />
    </div>
  {:else if flow.stage === 'live'}
    <div class="gauges">
      {#each source?.gauges ?? [] as gauge (gauge.key)}
        <FillRing {gauge} health={source?.health} now={app.now} mode="fill" />
      {/each}
    </div>
    <p class="liveline small"><span class="beat" aria-hidden="true"></span>{tr('Prochaine lecture dans', 'Next reading in')} {flow.interval ?? 15} {tr('min, même PC éteint', 'min, even when the PC is off')}</p>
  {:else if flow.stage === 'problem'}
    <div class="step stack">
      <p class="callout warn small selectable" role="alert"><Icon name="warn" size={15} /><span>{flow.error}</span></p>
      <div class="row"><button class="btn" type="button" disabled={flow.busy} onclick={() => flow.retry()}>{retryLabel}</button></div>
    </div>
  {/if}
  {#if flow.error && flow.stage === 'connect'}<p class="faint small selectable">{flow.error}</p>{/if}
</article>

<style>
  .flow {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 16px 18px;
    border-radius: var(--radius);
    border: 1px solid var(--accent-line);
    background: var(--surface);
    overflow: hidden;
    transition: border-color 0.6s;
  }
  .flow.live {
    border-color: var(--line);
    animation: glow 1.9s var(--ease) 0.9s;
  }
  .flow.problem {
    border-color: color-mix(in srgb, var(--warn) 40%, var(--line));
  }
  @keyframes glow {
    0% {
      box-shadow: 0 0 0 0 transparent;
    }
    30% {
      box-shadow:
        0 0 0 5px color-mix(in srgb, var(--accent) 20%, transparent),
        0 0 42px color-mix(in srgb, var(--accent) 22%, transparent);
    }
    100% {
      box-shadow: 0 0 0 0 transparent;
    }
  }
  .strip {
    position: absolute;
    inset: 0 0 auto;
    height: 3px;
    background: var(--line);
    overflow: hidden;
  }
  .strip i {
    position: absolute;
    inset: 0 auto 0 0;
    width: 32%;
    border-radius: 99px;
    background: var(--accent);
    animation: slide 1.25s var(--ease) infinite;
  }
  @keyframes slide {
    from {
      left: -32%;
    }
    to {
      left: 100%;
    }
  }
  .top {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .who {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .who strong {
    font-size: 14px;
  }
  .markwrap {
    position: relative;
    display: grid;
  }
  .okbadge {
    position: absolute;
    right: -5px;
    bottom: -5px;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: var(--ok);
    color: #0b2a1b;
    box-shadow: 0 0 0 3px var(--surface);
    animation: pop 0.5s var(--ease) 0.9s both;
  }
  .spark {
    position: absolute;
    left: 50%;
    top: 50%;
    width: 5px;
    height: 5px;
    margin: -2.5px;
    border-radius: 50%;
    background: var(--accent-hi);
    opacity: 0;
    animation: spark 0.9s var(--ease) 1s forwards;
  }
  @keyframes pop {
    from {
      transform: scale(0);
    }
    70% {
      transform: scale(1.2);
    }
    to {
      transform: scale(1);
    }
  }
  @keyframes spark {
    0% {
      opacity: 1;
      transform: translate(0, 0) scale(1);
    }
    100% {
      opacity: 0;
      transform: translate(var(--dx), var(--dy)) scale(0.4);
    }
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 3px 10px;
    border-radius: 999px;
    font-size: 12px;
    font-weight: 600;
    white-space: nowrap;
  }
  .chip.wait {
    background: var(--accent-wash);
    color: var(--accent-hi);
  }
  .chip.ok {
    background: color-mix(in srgb, var(--ok) 14%, transparent);
    color: var(--ok);
  }
  .chip.warn {
    background: color-mix(in srgb, var(--warn) 14%, transparent);
    color: var(--warn);
  }
  .icon {
    padding: 6px;
  }
  .step {
    gap: 10px;
    margin: 0;
  }
  p.step {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .wrap {
    flex-wrap: wrap;
  }
  .foot {
    gap: 14px;
  }
  .paste {
    display: flex;
    align-items: flex-end;
    gap: 10px;
    flex-wrap: wrap;
  }
  .paste .grow {
    flex: 1;
    min-width: 240px;
  }
  .gauges {
    display: flex;
    flex-wrap: wrap;
    gap: 16px 30px;
  }
  .liveline {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    color: var(--text-2);
    animation: rise 0.4s var(--ease) 1.3s both;
  }
  .beat {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--ok);
    animation: beat 2.2s ease-in-out infinite;
  }
  @keyframes beat {
    0%,
    100% {
      box-shadow: 0 0 0 0 color-mix(in srgb, var(--ok) 45%, transparent);
    }
    60% {
      box-shadow: 0 0 0 6px transparent;
    }
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .strip i,
    .beat {
      animation: none;
    }
    .flow.live,
    .okbadge,
    .spark,
    .liveline {
      animation-duration: 0.01ms;
      animation-delay: 0s;
    }
  }
</style>
