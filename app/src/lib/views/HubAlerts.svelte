<script lang="ts">
  import { onMount } from 'svelte';
  import { backend, type HubAlertPatch, type HubAlertSettings } from '$lib/backend';
  import { app, errorMessage } from '$lib/store.svelte';
  import { percent } from '$lib/format';
  import { remaining } from '$lib/gauge';
  import { hubConfigured } from '$lib/model';
  import ConfirmDialog from '$lib/ui/ConfirmDialog.svelte';
  import Icon from '$lib/ui/Icon.svelte';
  import type { HubTab } from '$lib/nav';

  let { goto }: { goto: (tab: HubTab) => void } = $props();

  const snapshot = $derived(app.snapshot!);
  const ready = $derived(hubConfigured(snapshot));

  let settings = $state<HubAlertSettings | null>(null);
  let loadError = $state('');
  let loading = $state(false);

  let threshold = $state(80);
  let webhook = $state('');
  let token = $state('');
  let chat = $state('');
  let editDiscord = $state(false);
  let editTelegram = $state(false);
  let confirm = $state<'discord' | 'telegram' | null>(null);

  const thresholdValid = $derived(Number.isFinite(threshold) && threshold > 0 && threshold <= 100);
  const thresholdDirty = $derived(settings !== null && threshold !== settings.threshold);
  const webhookOk = $derived(/^https:\/\/\S+$/.test(webhook.trim()));
  const telegramOk = $derived(token.trim() !== '' && chat.trim() !== '');

  async function load() {
    if (!ready) return;
    loading = true;
    loadError = '';
    try {
      settings = await backend.getHubAlertSettings();
      threshold = settings.threshold;
    } catch (e) {
      loadError = errorMessage(e);
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    void load();
    // Aucun secret saisi ne survit à la fermeture de l’onglet.
    return () => {
      webhook = token = chat = '';
    };
  });

  function wipe() {
    webhook = '';
    token = '';
    chat = '';
    editDiscord = false;
    editTelegram = false;
  }

  /** Un champ omis reste inchangé côté Hub ; null désactive. Les secrets sont vidés après usage. */
  async function send(patch: HubAlertPatch, success: string) {
    const result = await app.run('alerts', () => backend.patchHubAlertSettings(patch), success);
    wipe();
    if (result) {
      settings = result.value;
      threshold = result.value.threshold;
    }
    return result !== null;
  }

  const saveThreshold = () => send({ threshold }, 'Seuil enregistré.');
  const saveDiscord = (e: SubmitEvent) => {
    e.preventDefault();
    return send({ discord_webhook: webhook.trim() }, 'Destination Discord enregistrée.');
  };
  const saveTelegram = (e: SubmitEvent) => {
    e.preventDefault();
    return send({ telegram: { token: token.trim(), chat_id: chat.trim() } }, 'Destination Telegram enregistrée.');
  };
</script>

<div class="stack">
  <div class="callout">
    <Icon name="bell" size={16} />
    <span>
      Ces alertes sont <strong>envoyées par le Hub</strong>, même quand ce PC est éteint. Les notifications natives de Desktop et la
      zone de notification ne sont pas encore disponibles.
    </span>
  </div>

  {#if !ready}
    <div class="panel flat stack">
      <h3>Connectez d’abord votre Hub</h3>
      <p class="muted small">Les réglages d’alerte vivent sur le Hub : il faut une adresse activée et une clé valides.</p>
      <div class="row"><button class="btn primary" type="button" onclick={() => goto('connection')}>Ouvrir la connexion</button></div>
    </div>
  {:else if loading && !settings}
    <p class="muted"><Icon name="refresh" size={15} /> Lecture des réglages sur le Hub…</p>
  {:else if loadError && !settings}
    <div class="callout bad selectable" role="alert"><Icon name="warn" size={16} /><span>{loadError}</span></div>
    <div class="row"><button class="btn" type="button" onclick={load}><Icon name="refresh" size={15} />Réessayer</button></div>
  {:else if settings}
    {#if settings.source === 'environment'}
      <p class="callout warn">
        <Icon name="warn" size={16} />
        <span>Les alertes suivent pour l’instant les réglages d’environnement du Hub. Le premier enregistrement crée une configuration propre à votre espace qui les <strong>remplace</strong> : vérifiez ensuite vos destinations.</span>
      </p>
    {:else if settings.source === 'none'}
      <p class="callout">
        <Icon name="info" size={16} />
        <span>Aucune alerte n’est configurée. Le premier enregistrement crée la configuration de votre espace.</span>
      </p>
    {/if}

    <section class="panel stack" aria-labelledby="al-th">
      <div class="stack" style="gap: 3px">
        <h2 id="al-th">Seuil d’alerte</h2>
        <p class="faint small">Le Hub vous prévient quand une fenêtre de quota atteint ce pourcentage <strong>utilisé</strong>.</p>
      </div>
      <div class="row wrap">
        <input class="range" type="range" min="1" max="100" step="1" bind:value={threshold} aria-label="Seuil en pourcent" disabled={app.busy['alerts']} />
        <label class="num">
          <input class="input" type="number" min="1" max="100" step="0.5" bind:value={threshold} aria-label="Seuil exact en pourcent" disabled={app.busy['alerts']} />
          <span>%</span>
        </label>
        <button class="btn primary" type="button" disabled={!thresholdDirty || !thresholdValid || app.busy['alerts']} onclick={saveThreshold}>Enregistrer</button>
      </div>
      {#if thresholdValid}
        <p class="faint small">Alerte à {percent(threshold)} % utilisé, soit quand il reste {percent(remaining(threshold) ?? 0)} % ou moins.</p>
      {:else}
        <p class="faint small">Entre 1 et 100 %.</p>
      {/if}
    </section>

    <section class="panel stack" aria-labelledby="al-dc">
      <div class="row spread wrap">
        <div class="stack" style="gap: 3px">
          <h2 id="al-dc">Discord</h2>
          <p class="faint small">
            {#if settings.discord_configured}<span class="on">● Destination configurée</span> — l’adresse du webhook n’est jamais réaffichée.{:else}Aucune destination Discord.{/if}
          </p>
        </div>
        {#if !editDiscord}
          <div class="row">
            <button class="btn small" type="button" onclick={() => (editDiscord = true)}>
              <Icon name={settings.discord_configured ? 'edit' : 'plus'} size={14} />{settings.discord_configured ? 'Remplacer' : 'Ajouter'}
            </button>
            {#if settings.discord_configured}
              <button class="btn small danger" type="button" disabled={app.busy['alerts']} onclick={() => (confirm = 'discord')}>Désactiver</button>
            {/if}
          </div>
        {/if}
      </div>
      {#if editDiscord}
        <form class="stack" onsubmit={saveDiscord}>
          <label class="field">
            <span class="label">URL du webhook Discord</span>
            <input class="input mono" type="password" bind:value={webhook} autocomplete="off" spellcheck="false" placeholder="https://discord.com/api/webhooks/…" />
            <span class="hint">Discord : Paramètres du salon › Intégrations › Webhooks. Cette adresse est un secret.</span>
          </label>
          <div class="row">
            <button class="btn primary" disabled={!webhookOk || app.busy['alerts']}>{settings.discord_configured ? 'Remplacer' : 'Enregistrer'}</button>
            <button class="btn quiet" type="button" onclick={wipe}>Annuler</button>
          </div>
        </form>
      {/if}
    </section>

    <section class="panel stack" aria-labelledby="al-tg">
      <div class="row spread wrap">
        <div class="stack" style="gap: 3px">
          <h2 id="al-tg">Telegram</h2>
          <p class="faint small">
            {#if settings.telegram_configured}<span class="on">● Destination configurée</span> — le jeton n’est jamais réaffiché.{:else}Aucune destination Telegram.{/if}
          </p>
        </div>
        {#if !editTelegram}
          <div class="row">
            <button class="btn small" type="button" onclick={() => (editTelegram = true)}>
              <Icon name={settings.telegram_configured ? 'edit' : 'plus'} size={14} />{settings.telegram_configured ? 'Remplacer' : 'Ajouter'}
            </button>
            {#if settings.telegram_configured}
              <button class="btn small danger" type="button" disabled={app.busy['alerts']} onclick={() => (confirm = 'telegram')}>Désactiver</button>
            {/if}
          </div>
        {/if}
      </div>
      {#if editTelegram}
        <form class="stack" onsubmit={saveTelegram}>
          <label class="field">
            <span class="label">Jeton du bot</span>
            <input class="input mono" type="password" bind:value={token} autocomplete="off" spellcheck="false" placeholder="123456:ABC…" />
          </label>
          <label class="field">
            <span class="label">Identifiant du chat</span>
            <input class="input mono" bind:value={chat} autocomplete="off" spellcheck="false" placeholder="123456789" />
            <span class="hint">Remplacer demande toujours le jeton <em>et</em> l’identifiant du chat.</span>
          </label>
          <div class="row">
            <button class="btn primary" disabled={!telegramOk || app.busy['alerts']}>{settings.telegram_configured ? 'Remplacer' : 'Enregistrer'}</button>
            <button class="btn quiet" type="button" onclick={wipe}>Annuler</button>
          </div>
        </form>
      {/if}
    </section>

    <p class="faint small">Aucun test d’envoi n’est proposé : le Hub n’expose pas encore cette action.</p>
  {/if}
</div>

<ConfirmDialog
  bind:open={() => confirm !== null, (value) => !value && (confirm = null)}
  title={confirm === 'discord' ? 'Désactiver Discord ?' : 'Désactiver Telegram ?'}
  confirmLabel="Désactiver"
  danger
  busy={app.busy['alerts']}
  onconfirm={() => send(confirm === 'discord' ? { discord_webhook: null } : { telegram: null }, confirm === 'discord' ? 'Discord désactivé.' : 'Telegram désactivé.')}
>
  <p>Le Hub oubliera cette destination et n’y enverra plus d’alerte. Pour la réactiver, il faudra saisir de nouveau son secret.</p>
</ConfirmDialog>

<style>
  .range {
    flex: 1 1 200px;
    accent-color: var(--accent);
    min-width: 120px;
  }
  .num {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--text-2);
  }
  .num .input {
    width: 84px;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .on {
    color: var(--ok);
  }
</style>
