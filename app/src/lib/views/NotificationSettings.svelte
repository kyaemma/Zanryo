<script lang="ts">
  import { onMount } from 'svelte';
  import { backend, type Delivery, type LocalNotificationPatch, type HubAlertPatch, type HubAlertSettings, type NotificationChannel } from '$lib/backend';
  import { app, errorMessage } from '$lib/store.svelte';
  import { hubConfigured } from '$lib/model';
  import { percent, ago } from '$lib/format';
  import { validDiscord, validTelegram, waitSeconds, resultLabel } from '$lib/notifications';
  import { tr } from '$lib/i18n.svelte';
  import Icon from '$lib/ui/Icon.svelte';
  import Toggle from '$lib/ui/Toggle.svelte';
  import Dialog from '$lib/ui/Dialog.svelte';
  import ConfirmDialog from '$lib/ui/ConfirmDialog.svelte';
  import SourceAlertRules from '$lib/ui/SourceAlertRules.svelte';
  import accordThreshold from '$lib/assets/accord-threshold.png';
  import accordExhausted from '$lib/assets/accord-exhausted.png';

  let { scope, connect }: { scope: 'desktop' | 'hub'; connect: () => void } = $props();
  const snapshot = $derived(app.snapshot!);
  const local = $derived(scope === 'desktop');
  const ready = $derived(local || hubConfigured(snapshot));
  const desktop = $derived(snapshot.notifications);
  const action = $derived(`notifications-${scope}`);
  const busy = $derived(!!app.busy[action] || (local && desktop.busy));
  let hub = $state<HubAlertSettings | null>(null);
  let loading = $state(false);
  let preview = $state(false);
  let example = $state<'threshold' | 'exhausted'>('threshold');
  let previewLoaded = $state(false);
  let loadError = $state('');
  let threshold = $state(80);
  let editing = $state<NotificationChannel | null>(null);
  let removing = $state<NotificationChannel | null>(null);
  let webhook = $state('');
  let token = $state('');
  let chat = $state('');
  let remember = $state(true);
  let testing = $state<NotificationChannel | null>(null);
  let now = $state(Date.now());
  let result = $state<Partial<Record<NotificationChannel, Delivery>>>({});
  let until = $state<Record<NotificationChannel, number>>({ discord: 0, telegram: 0 });
  const channels = $derived<{ id: NotificationChannel; name: string; detail: string }[]>([
    { id: 'discord', name: 'Discord', detail: tr('Un webhook dans le salon de votre choix.', 'A webhook in the channel of your choice.') },
    { id: 'telegram', name: 'Telegram', detail: tr('Votre bot, dans une conversation ou un groupe.', 'Your bot, in a conversation or a group.') },
  ]);
  const configured = (channel: NotificationChannel) => local ? desktop[channel].configured : !!hub?.[channel === 'discord' ? 'discord_configured' : 'telegram_configured'];
  const thresholdValid = $derived(Number.isFinite(threshold) && threshold > 0 && threshold <= 100);
  const thresholdDirty = $derived(threshold !== (local ? desktop.threshold : hub?.threshold));
  const valid = $derived(editing === 'discord' ? validDiscord(webhook.trim()) : validTelegram(token.trim(), chat.trim()));
  let generation = 0;
  let seenRevision = -1;

  function wipe() { webhook = token = chat = ''; }
  async function load() {
    const current = ++generation;
    loading = true;
    loadError = '';
    try {
      const value = await backend.getHubAlertSettings();
      if (current !== generation) return;
      hub = value;
      threshold = value.threshold;
    } catch (e) { if (current === generation) loadError = errorMessage(e); }
    finally { if (current === generation) loading = false; }
  }
  $effect(() => {
    if (local) return;
    const revision = snapshot.hub_revision;
    if (seenRevision === revision) return;
    seenRevision = revision;
    generation++;
    hub = null;
    editing = removing = null;
    wipe();
    result = {};
    until = { discord: 0, telegram: 0 };
    if (ready) void load();
  });
  onMount(() => {
    if (local) threshold = desktop.threshold;
    const timer = setInterval(() => now = Date.now(), 1000);
    return () => { clearInterval(timer); generation++; wipe(); };
  });

  async function patchHub(patch: HubAlertPatch) {
    const current = generation;
    const value = await backend.patchHubAlertSettings(patch);
    if (current !== generation) return;
    hub = value;
    threshold = value.threshold;
  }
  async function saveThreshold() {
    if (!thresholdValid) return;
    const revision = snapshot.snapshot_revision;
    await app.run(action, async () => {
      if (local) app.snapshot = await backend.saveNotifications({ threshold }, revision);
      else await patchHub({ threshold });
    }, tr('Seuil enregistré.', 'Threshold saved.'));
  }
  async function toggle(patch: LocalNotificationPatch) {
    const revision = snapshot.snapshot_revision;
    await app.run(action, async () => { app.snapshot = await backend.saveNotifications(patch, revision); });
  }
  async function saveFormat(discord_format: 'text' | 'image') {
    const saved = await app.run(action, () => patchHub({ discord_format }), tr('Format Discord enregistré. Aucun message envoyé.', 'Discord format saved. No message sent.'));
    if (!saved) await load();
  }
  async function saveDestination(e: SubmitEvent) {
    e.preventDefault();
    if (!editing || !valid) return;
    const channel = editing;
    const values = channel === 'discord' ? { webhook: webhook.trim() } : { token: token.trim(), chat_id: chat.trim() };
    wipe();
    const saved = await app.run(action, async () => {
      if (local) app.snapshot = await backend.setNotificationDestination({ channel, ...values, remember });
      else await patchHub(channel === 'discord' ? { discord_webhook: values.webhook } : { telegram: { token: values.token!, chat_id: values.chat_id! } });
    }, tr('Destination enregistrée. Aucun message de test n’a été envoyé.', 'Destination saved. No test message was sent.'));
    if (saved) { editing = null; result[channel] = undefined; }
    values.webhook = values.token = values.chat_id = '';
  }
  async function remove() {
    if (!removing) return;
    const channel = removing;
    await app.run(action, async () => {
      if (local) app.snapshot = await backend.removeNotificationDestination(channel);
      else await patchHub(channel === 'discord' ? { discord_webhook: null } : { telegram: null });
      result[channel] = undefined;
    }, tr('Destination retirée.', 'Destination removed.'));
  }
  async function test(channel: NotificationChannel) {
    // This is the only caller of the test IPC. A read, save or timer never sends a test.
    const current = generation;
    if (busy) return;
    testing = channel;
    now = Date.now();
    until[channel] = now + 60_000;
    const response = await app.run(action, () => local ? backend.testNotification(channel) : backend.testHubAlert(channel));
    testing = null;
    if (current !== generation) return;
    if (response) {
      result[channel] = response.value;
      now = Date.now();
      if (response.value.retry_after) until[channel] = Math.max(until[channel], now + response.value.retry_after * 1000);
    }
    if (local) await app.reload();
  }
</script>

<div class="stack settings">
  {#if !ready}
    <section class="panel empty">
      <span class="empty-icon"><Icon name="hub" size={26} /></span>
      <h2>{tr('Des alertes même PC éteint', 'Alerts even when the PC is off')}</h2>
      <p class="muted">{tr('Connectez votre Hub pour gérer ses destinations et recevoir ses alertes à distance.', 'Connect your Hub to manage its destinations and receive its alerts remotely.')}</p>
      <button type="button" class="btn primary" onclick={connect}>{tr('Connecter le Hub', 'Connect the Hub')}<Icon name="chevron" size={15} /></button>
    </section>
  {:else if !local && !hub}
    {#if loadError}
      <div class="callout bad" role="alert"><Icon name="warn" size={16} /><span>{loadError}</span></div>
      <div><button class="btn" type="button" onclick={load}>{tr('Relire les réglages', 'Read settings again')}</button></div>
    {:else}<p class="muted" role="status">{loading ? tr('Lecture des réglages du Hub…', 'Reading Hub settings…') : tr('En attente du Hub…', 'Waiting for the Hub…')}</p>{/if}
  {:else}
    {#if local}
      {#if snapshot.config.hub.enabled && snapshot.config.hub.sync_enabled && snapshot.has_hub_key}
        <p class="callout small">{tr('Les mesures synchronisées sont alertées uniquement par le Hub. Configurez ses destinations et ses règles ; une panne du Hub ne déclenche pas d’envoi local en double. Les mesures dont une durée de fenêtre est inconnue restent locales, avec leurs alertes sur cet ordinateur.', 'Synchronized measurements are alerted only by the Hub. Configure its destinations and rules; a Hub outage does not trigger a duplicate local send. Measurements with an unknown window length stay local, with their alerts on this computer.')}</p>
      {/if}
      {#if snapshot.config.sources.some((s) => s.hub_source_id)}
        <p class="faint small">{tr('Les sources liées à un compte suivi sur le Hub conservent leur historique local, mais leurs alertes sont gérées uniquement sur le Hub.', 'Sources linked to an account tracked on the Hub keep their local history, but their alerts are handled only on the Hub.')}</p>
      {/if}
      <section class="panel engine">
        <div class="engine-copy"><span class="engine-icon"><Icon name="bell" size={20} /></span><div><h2>{tr('Veille sur cet ordinateur', 'Standby on this computer')}</h2><p class="faint small">{tr('À chaque nouvelle collecte locale, même avec la fenêtre fermée dans le tray.', 'On each new local collection, even with the window closed to the tray.')}</p></div></div>
        <Toggle checked={desktop.enabled} label={desktop.enabled ? tr('Activée', 'Enabled') : tr('En pause', 'Paused')} disabled={busy || snapshot.read_only} onchange={(enabled) => toggle({ enabled })} />
      </section>
      {#if desktop.enabled && !desktop.discord.configured && !desktop.telegram.configured}
        <p class="callout"><Icon name="info" size={16} /><span>{tr('Ajoutez une destination ci-dessous pour recevoir vos premières alertes.', 'Add a destination below to receive your first alerts.')}</span></p>
      {/if}
    {:else if hub?.source === 'environment'}
      <p class="callout warn"><Icon name="info" size={16} /><span>{tr('Réglages hérités du serveur. Votre premier enregistrement crée les réglages de cet espace et remplace cet héritage, en reprenant ses destinations actuelles.', 'Settings inherited from the server. Your first save creates this space’s settings and replaces this inheritance, keeping its current destinations.')}</span></p>
    {/if}

    <section class="panel threshold" aria-labelledby={`threshold-${scope}`}>
      <div class="threshold-copy"><span class="eyebrow">{tr('Le bon moment', 'The right moment')}</span><h2 id={`threshold-${scope}`}>{tr('Vous prévenir avant la limite', 'Warn you before the limit')}</h2><p class="muted small">{tr('Quand une fenêtre atteint le seuil de quota utilisé.', 'When a window reaches the used-quota threshold.')}</p></div>
      <div class="threshold-control">
        <label class="threshold-number"><input type="number" min="1" max="100" step="0.5" bind:value={threshold} aria-label={tr('Seuil de quota utilisé en pourcent', 'Used quota threshold in percent')} disabled={busy || (local && snapshot.read_only)} /><span>% <small>{tr('utilisé', 'used')}</small></span></label>
        <input class="range" type="range" min="1" max="100" step="1" bind:value={threshold} aria-label={tr('Ajuster le seuil', 'Adjust the threshold')} style={`--level: ${thresholdValid ? threshold : 0}%`} disabled={busy || (local && snapshot.read_only)} />
        <div class="range-ends"><span>0 %</span><span>100 %</span></div>
        <div class="threshold-footer"><span class="faint small">{thresholdValid ? tr(`${percent(100 - threshold)} % de marge restante`, `${percent(100 - threshold)} % headroom left`) : tr('Choisissez un seuil supérieur à 0 et inférieur ou égal à 100 %.', 'Choose a threshold above 0 and up to 100 %.')}</span><button class="btn small" class:primary={thresholdDirty} type="button" disabled={!thresholdDirty || !thresholdValid || busy || (local && snapshot.read_only)} onclick={saveThreshold}>{tr('Enregistrer', 'Save')}</button></div>
      </div>
      {#if local}<div class="recovery"><Toggle checked={desktop.recovery} label={tr('Signaler le retour sous le seuil', 'Report the return under the threshold')} hint={tr('Un seul message lorsque la consommation repasse sous la limite choisie.', 'A single message when usage drops back under the chosen limit.')} disabled={busy || snapshot.read_only} onchange={(recovery) => toggle({ recovery })} /></div>{/if}
    </section>

    {#key `${scope}:${snapshot.hub_revision}`}<SourceAlertRules {scope} threshold={local ? desktop.threshold : hub?.threshold ?? 80} supported={hub?.source_rules_supported === true} />{/key}
    <div class="section-heading"><h2>{tr('Vos destinations', 'Your destinations')}</h2><span class="faint small">{local ? tr('Envois depuis ce PC', 'Sent from this PC') : tr('Envois depuis le Hub', 'Sent from the Hub')}</span></div>
    <div class="destinations">
      {#each channels as channel (channel.id)}
        {@const state = local ? desktop[channel.id] : null}
        {@const last = local ? state?.last_result : result[channel.id]}
        {@const wait = waitSeconds(state, until[channel.id], now)}
        <section class="panel destination" aria-labelledby={`${scope}-${channel.id}`}>
          <div class="destination-head"><span class="channel-icon" data-channel={channel.id}><Icon name={channel.id} size={23} /></span><span class="destination-state" class:on={configured(channel.id)}><i></i>{configured(channel.id) ? tr('Configurée', 'Configured') : tr('Non configurée', 'Not configured')}</span></div>
          <div><h2 id={`${scope}-${channel.id}`}>{channel.name}</h2><p class="faint small">{channel.detail}</p></div>
          {#if !local && channel.id === 'discord'}
            <div class="format">
              <label class="field"><span class="label">{tr('Format des alertes', 'Alert format')}</span><select class="input" value={hub?.discord_format ?? 'text'} disabled={busy || loading || !hub?.discord_format} onchange={(e) => { const wanted = e.currentTarget.value as 'text' | 'image'; e.currentTarget.value = hub?.discord_format ?? 'text'; void saveFormat(wanted); }}><option value="text">{tr('Texte classique', 'Classic text')}</option><option value="image">{tr('Carte illustrée Accord', 'Illustrated Accord card')}</option></select></label>
              {#if !hub?.discord_format}<p class="faint small">{tr('Format non configurable sur ce Hub. Le mode texte reste la référence rétrocompatible.', 'Format cannot be set on this Hub. Text mode remains the backward-compatible reference.')}</p>{/if}
              <button class="btn quiet small" type="button" onclick={() => { previewLoaded = false; preview = true; }}>{tr('Voir un aperçu Accord', 'View an Accord preview')}<Icon name="chevron" size={13} /></button>
              <p class="faint small">{tr('Le test de destination envoie un message fixe, sans carte Accord.', 'The destination test sends a fixed message, without an Accord card.')}</p>
            </div>
          {/if}
          {#if state?.warning}<p class="small warning" role="alert">{state.warning}</p>{/if}
          {#if configured(channel.id)}
            <p class="privacy"><Icon name="key" size={13} />{local ? state?.persisted ? tr('Secret dans le coffre système', 'Secret in the system vault') : tr('Secret pour cette session', 'Secret for this session') : tr('Secret conservé sur le Hub', 'Secret kept on the Hub')}</p>
            <div class="destination-actions"><button class="btn" type="button" disabled={busy || wait > 0 || last?.status === 'unavailable' || (local && snapshot.read_only)} onclick={() => test(channel.id)}><Icon name="send" size={14} />{testing === channel.id ? tr('Envoi…', 'Sending…') : wait > 0 ? tr(`Patienter ${wait} s`, `Wait ${wait} s`) : tr('Tester la destination', 'Test destination')}</button><button class="btn quiet small" type="button" disabled={busy || (local && snapshot.read_only)} onclick={() => { wipe(); editing = channel.id; }}>{tr('Modifier', 'Edit')}</button><button class="remove" type="button" aria-label={tr(`Retirer ${channel.name}`, `Remove ${channel.name}`)} title={tr('Retirer la destination', 'Remove destination')} disabled={busy || (local && snapshot.read_only)} onclick={() => removing = channel.id}><Icon name="trash" size={15} /></button></div>
          {:else}
            <p class="privacy">{local ? tr('Votre secret reste sur cet ordinateur.', 'Your secret stays on this computer.') : tr('Votre secret sera enregistré sur le Hub.', 'Your secret will be saved on the Hub.')}</p>
            <button class="btn configure" type="button" disabled={busy || (local && snapshot.read_only)} onclick={() => { wipe(); editing = channel.id; }}><Icon name="plus" size={14} />{tr('Configurer', 'Configure')} {channel.name}</button>
          {/if}
          {#if last}
            <div class="delivery" class:accepted={last.status === 'sent'} role="status"><Icon name={last.status === 'sent' ? 'check' : 'info'} size={14} /><div><strong>{resultLabel(last)}</strong><p>{last.message}</p>{#if state?.last_attempt}<span>{ago(state.last_attempt, now)}</span>{/if}</div></div>
          {/if}
        </section>
      {/each}
    </div>
    <div class="footnote"><Icon name="info" size={15} /><p>{local ? tr('La veille suit uniquement les sources locales. Elle s’arrête quand vous quittez Zanryo ou éteignez ce PC.', 'Standby only follows local sources. It stops when you quit Zanryo or turn this PC off.') : tr('Le Hub suit ses sources et les mesures qui lui sont synchronisées. Ses alertes continuent quand ce PC est éteint.', 'The Hub follows its sources and the measurements synced to it. Its alerts continue when this PC is off.')} {tr('Un test envoie un message fixe ; il ne déclenche aucune alerte de quota.', 'A test sends a fixed message; it does not trigger any quota alert.')}</p></div>
  {/if}
</div>

<Dialog bind:open={() => editing !== null, (v) => { if (!v) { editing = null; wipe(); } }} title={tr(`${editing === 'discord' ? 'Discord' : 'Telegram'} · ${local ? 'cet ordinateur' : 'Hub'}`, `${editing === 'discord' ? 'Discord' : 'Telegram'} · ${local ? 'this computer' : 'Hub'}`)} onclose={wipe}>
  <form class="stack" onsubmit={saveDestination}>
    <p class="muted small">{local ? tr('Cette destination sert uniquement à la veille de ce PC.', 'This destination is only used for standby on this PC.') : tr('Cette destination sert aux alertes de votre espace Hub.', 'This destination is used for alerts in your Hub space.')} {tr('Les secrets enregistrés ne sont jamais réaffichés.', 'Saved secrets are never shown again.')}</p>
    {#if editing === 'discord'}
      <label class="field"><span class="label">{tr('URL du webhook', 'Webhook URL')}</span><input class="input mono" type="password" bind:value={webhook} autocomplete="off" spellcheck="false" maxlength="2048" placeholder="https://discord.com/api/webhooks/…" /><span class="hint">{tr('Dans Discord : Paramètres du salon › Intégrations › Webhooks.', 'In Discord: channel settings › Integrations › Webhooks.')}</span></label>
      {#if webhook && !valid}<p class="small warning">{tr('Utilisez l’adresse complète discord.com/api/webhooks/ID/TOKEN, sans paramètres ni fragment.', 'Use the full address discord.com/api/webhooks/ID/TOKEN, without parameters or fragment.')}</p>{/if}
    {:else}
      <label class="field"><span class="label">{tr('Jeton du bot', 'Bot token')}</span><input class="input mono" type="password" bind:value={token} autocomplete="off" spellcheck="false" maxlength="256" placeholder="123456:ABC…" /><span class="hint">{tr('Créez votre bot avec BotFather, puis ouvrez une conversation avec lui.', 'Create your bot with BotFather, then open a conversation with it.')}</span></label>
      <label class="field"><span class="label">{tr('Identifiant du chat', 'Chat ID')}</span><input class="input mono" bind:value={chat} autocomplete="off" spellcheck="false" maxlength="65" placeholder={tr('-1001234567890 ou @canal', '-1001234567890 or @channel')} /><span class="hint">{tr('Identifiant numérique non nul ou nom public du canal. Le bot doit pouvoir y écrire.', 'Non-zero numeric ID or the public name of the channel. The bot must be able to post there.')}</span></label>
      {#if token && chat && !valid}<p class="small warning">{tr('Vérifiez le format du jeton et l’identifiant de la conversation.', 'Check the token format and the conversation ID.')}</p>{/if}
    {/if}
    {#if local}<Toggle bind:checked={remember} label={tr('Mémoriser dans le coffre système', 'Remember in the system vault')} hint={tr('Désactivé : secret en mémoire, à saisir après chaque redémarrage. Aucun repli en clair.', 'Off: secret kept in memory, to enter again after each restart. No plain-text fallback.')} />{/if}
    <p class="faint small">{tr('Enregistrer ne déclenche aucun envoi. Vous pourrez ensuite envoyer un test.', 'Saving sends nothing. You can then send a test.')}</p>
    <div class="row dialog-actions"><button class="btn quiet" type="button" onclick={() => { editing = null; wipe(); }}>{tr('Annuler', 'Cancel')}</button><button class="btn primary" disabled={!valid || busy}>{tr('Enregistrer la destination', 'Save destination')}</button></div>
  </form>
</Dialog>
<ConfirmDialog bind:open={() => removing !== null, (v) => { if (!v) removing = null; }} title={tr(`Retirer ${removing === 'discord' ? 'Discord' : 'Telegram'} ?`, `Remove ${removing === 'discord' ? 'Discord' : 'Telegram'}?`)} confirmLabel={tr('Retirer la destination', 'Remove destination')} danger {busy} onconfirm={remove}><p>{local ? tr('Ce PC', 'This PC') : tr('Le Hub', 'The Hub')}{tr(' n’enverra plus de notifications à cette destination. Son secret devra être saisi de nouveau pour la réactiver.', ' will no longer send notifications to this destination. Its secret will need to be entered again to reactivate it.')}</p></ConfirmDialog>

<Dialog bind:open={preview} title={tr('Accord · démonstration', 'Accord · demo')} wide>
  <div class="stack">
    <p class="muted small">{tr('Données fictives, exportées du renderer Accord du Hub. Cet aperçu local n’envoie rien et ne confirme pas une livraison Discord.', 'Fictional data, exported from the Hub’s Accord renderer. This local preview sends nothing and does not confirm a Discord delivery.')}</p>
    <div class="row"><button class="btn small" class:primary={example === 'threshold'} type="button" onclick={() => { example = 'threshold'; previewLoaded = false; }}>{tr('Seuil atteint', 'Threshold reached')}</button><button class="btn small" class:primary={example === 'exhausted'} type="button" onclick={() => { example = 'exhausted'; previewLoaded = false; }}>{tr('Quota épuisé', 'Quota exhausted')}</button></div>
    <figure class="accord" aria-busy={!previewLoaded}><img src={example === 'threshold' ? accordThreshold : accordExhausted} alt={example === 'threshold' ? tr('Démonstration Accord : Codex, fenêtre 5 h, 15 % restant, seuil 80 % utilisé.', 'Accord demo: Codex, 5 h window, 15 % left, 80 % threshold used.') : tr('Démonstration Accord : Codex, fenêtre 5 h, quota épuisé, reset inconnu.', 'Accord demo: Codex, 5 h window, quota exhausted, reset unknown.')} onload={() => previewLoaded = true} /><figcaption>{tr('DÉMONSTRATION · aucune mesure réelle', 'DEMO · no real measurement')}</figcaption></figure>
    <p class="faint small">{tr('Le Hub envoie les retours sous le seuil en texte. Si le renderer est indisponible, une alerte illustrée peut aussi être remplacée par du texte.', 'The Hub sends returns under the threshold as text. If the renderer is unavailable, an illustrated alert may also be replaced by text.')}</p>
  </div>
</Dialog>

<style>
  .format { display: flex; flex-direction: column; gap: 8px; }
  .accord { margin: 0; border: 1px solid var(--line-2); border-radius: var(--radius-sm); overflow: hidden; background: var(--bg); }
  .accord img { width: 100%; height: auto; display: block; aspect-ratio: 1200 / 640; }
  .accord figcaption { font: 10px var(--font-mono); color: var(--text-3); padding: 10px; text-align: center; border-top: 1px solid var(--line); }
  .settings { gap: 20px; }
  .engine, .engine-copy, .destination-head, .section-heading { display: flex; align-items: center; justify-content: space-between; gap: 18px; }
  .engine-copy { justify-content: flex-start; gap: 14px; }
  .engine-copy p { margin-top: 4px; max-width: 48ch; }
  .engine-icon { display: grid; place-items: center; color: var(--accent); width: 42px; height: 42px; background: var(--accent-wash); border-radius: 50%; flex: none; }
  .threshold { display: grid; grid-template-columns: 1fr 1.1fr; gap: 26px 40px; padding-top: 25px; }
  .threshold-copy { display: flex; flex-direction: column; gap: 8px; }
  .threshold-copy h2 { font-size: 18px; letter-spacing: -.02em; }
  .threshold-number { display: flex; align-items: baseline; gap: 5px; margin-top: -7px; }
  .threshold-number input { width: 102px; padding: 0; border: 0; background: transparent; color: var(--text); font: 500 42px/1.25 var(--font-display); letter-spacing: -.05em; font-variant-numeric: tabular-nums; }
  .threshold-number span { color: var(--text-2); font-size: 20px; }
  .threshold-number small { font-size: 12px; color: var(--text-3); margin-left: 5px; }
  .range { appearance: none; width: 100%; height: 4px; border-radius: 3px; margin: 14px 0 7px; background: linear-gradient(to right, var(--accent) var(--level), var(--line-2) var(--level)); cursor: pointer; }
  .range::-webkit-slider-thumb { appearance: none; width: 13px; height: 13px; border-radius: 50%; background: var(--accent-hi); border: 3px solid var(--surface); box-shadow: 0 0 0 1px var(--accent); }
  .range-ends { display: flex; justify-content: space-between; color: var(--text-3); font: 10px var(--font-mono); }
  .threshold-footer { display: flex; align-items: center; justify-content: space-between; gap: 10px; margin-top: 15px; }
  .recovery { grid-column: 1 / -1; padding-top: 18px; border-top: 1px solid var(--line); }
  .section-heading { margin-top: 6px; }
  .destinations { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 16px; }
  .destination { display: flex; flex-direction: column; gap: 17px; padding: 21px; }
  .destination h2 { font-size: 18px; margin-bottom: 4px; }
  .channel-icon { width: 42px; height: 42px; display: grid; place-items: center; background: var(--surface-2); border: 1px solid var(--line); border-radius: 12px; color: var(--text-2); }
  .destination-state { display: flex; align-items: center; gap: 6px; font-size: 11px; color: var(--text-3); }
  .destination-state i { width: 5px; height: 5px; border-radius: 50%; background: var(--idle); }
  .destination-state.on { color: var(--ok); }
  .destination-state.on i { background: currentColor; }
  .privacy { display: flex; gap: 6px; align-items: center; color: var(--text-3); font-size: 11.5px; }
  .destination-actions { display: flex; gap: 4px; align-items: center; flex-wrap: wrap; }
  .destination-actions .btn:first-child { flex: 1; white-space: nowrap; }
  .remove { display: grid; place-items: center; border: 0; background: transparent; color: var(--text-3); padding: 7px; border-radius: 4px; cursor: pointer; }
  .remove:hover { color: var(--bad); background: color-mix(in srgb, var(--bad) 8%, transparent); }
  .remove:disabled { opacity: .4; cursor: default; }
  .configure { justify-content: center; }
  .delivery { display: flex; align-items: flex-start; gap: 8px; padding-top: 13px; border-top: 1px solid var(--line); font-size: 11.5px; color: var(--text-3); }
  .delivery > :global(svg) { flex: none; margin-top: 2px; color: var(--warn); }
  .delivery.accepted > :global(svg) { color: var(--ok); }
  .delivery strong { color: var(--text-2); font-weight: 500; }
  .delivery p { margin-top: 3px; }
  .delivery span { display: block; margin-top: 4px; }
  .footnote { display: flex; gap: 9px; color: var(--text-3); font-size: 11.5px; padding: 0 3px; }
  .footnote > :global(svg) { flex: none; margin-top: 2px; }
  .warning { color: var(--warn); }
  .dialog-actions { justify-content: flex-end; padding-top: 8px; }
  .empty { display: flex; align-items: center; flex-direction: column; gap: 16px; text-align: center; padding: 46px 24px; }
  .empty p { max-width: 46ch; }
  .empty-icon { color: var(--accent); margin-bottom: 5px; }
  @media (max-width: 930px) { .engine { flex-wrap: wrap; } .threshold { grid-template-columns: 1fr; gap: 20px; } .destinations { grid-template-columns: 1fr; } }
</style>
