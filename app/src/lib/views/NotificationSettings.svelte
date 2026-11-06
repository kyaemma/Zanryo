<script lang="ts">
  import { onMount } from 'svelte';
  import { backend, type Delivery, type HubAlertPatch, type HubAlertSettings, type NotificationChannel } from '$lib/backend';
  import { app, errorMessage } from '$lib/store.svelte';
  import { hubConfigured } from '$lib/model';
  import { percent, ago } from '$lib/format';
  import { validDiscord, validTelegram, waitSeconds, resultLabel } from '$lib/notifications';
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
  const channels: { id: NotificationChannel; name: string; detail: string }[] = [
    { id: 'discord', name: 'Discord', detail: 'Un webhook dans le salon de votre choix.' },
    { id: 'telegram', name: 'Telegram', detail: 'Votre bot, dans une conversation ou un groupe.' },
  ];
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
    await app.run(action, async () => {
      if (local) app.snapshot = await backend.saveNotifications(desktop.enabled, threshold, desktop.recovery);
      else await patchHub({ threshold });
    }, 'Seuil enregistré.');
  }
  async function toggle(enabled: boolean, recovery = desktop.recovery) {
    await app.run(action, async () => { app.snapshot = await backend.saveNotifications(enabled, desktop.threshold, recovery); });
  }
  async function saveFormat(discord_format: 'text' | 'image') {
    const saved = await app.run(action, () => patchHub({ discord_format }), 'Format Discord enregistré. Aucun message envoyé.');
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
    }, 'Destination enregistrée. Aucun message de test n’a été envoyé.');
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
    }, 'Destination retirée.');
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
      <h2>Des alertes même PC éteint</h2>
      <p class="muted">Connectez votre Hub pour gérer ses destinations et recevoir ses alertes à distance.</p>
      <button type="button" class="btn primary" onclick={connect}>Connecter le Hub<Icon name="chevron" size={15} /></button>
    </section>
  {:else if !local && !hub}
    {#if loadError}
      <div class="callout bad" role="alert"><Icon name="warn" size={16} /><span>{loadError}</span></div>
      <div><button class="btn" type="button" onclick={load}>Relire les réglages</button></div>
    {:else}<p class="muted" role="status">{loading ? 'Lecture des réglages du Hub…' : 'En attente du Hub…'}</p>{/if}
  {:else}
    {#if local}
      {#if snapshot.config.hub.enabled && snapshot.config.hub.sync_enabled && snapshot.has_hub_key}
        <p class="callout small">Les mesures synchronisées sont alertées uniquement par le Hub. Configurez ses destinations et ses règles ; une panne du Hub ne déclenche pas d’envoi local en double. Les mesures dont une durée de fenêtre est inconnue restent locales, avec leurs alertes sur cet ordinateur.</p>
      {/if}
      {#if snapshot.config.sources.some((s) => s.hub_source_id)}
        <p class="faint small">Les sources liées à un compte suivi sur le Hub conservent leur historique local, mais leurs alertes sont gérées uniquement sur le Hub.</p>
      {/if}
      <section class="panel engine">
        <div class="engine-copy"><span class="engine-icon"><Icon name="bell" size={20} /></span><div><h2>Veille sur cet ordinateur</h2><p class="faint small">À chaque nouvelle collecte locale, même avec la fenêtre fermée dans le tray.</p></div></div>
        <Toggle checked={desktop.enabled} label={desktop.enabled ? 'Activée' : 'En pause'} disabled={busy || snapshot.read_only} onchange={(v) => toggle(v)} />
      </section>
      {#if desktop.enabled && !desktop.discord.configured && !desktop.telegram.configured}
        <p class="callout"><Icon name="info" size={16} /><span>Ajoutez une destination ci-dessous pour recevoir vos premières alertes.</span></p>
      {/if}
    {:else if hub?.source === 'environment'}
      <p class="callout warn"><Icon name="info" size={16} /><span>Réglages hérités du serveur. Votre premier enregistrement crée les réglages de cet espace et remplace cet héritage, en reprenant ses destinations actuelles.</span></p>
    {/if}

    <section class="panel threshold" aria-labelledby={`threshold-${scope}`}>
      <div class="threshold-copy"><span class="eyebrow">Le bon moment</span><h2 id={`threshold-${scope}`}>Vous prévenir avant la limite</h2><p class="muted small">Quand une fenêtre atteint le seuil de quota utilisé.</p></div>
      <div class="threshold-control">
        <label class="threshold-number"><input type="number" min="1" max="100" step="0.5" bind:value={threshold} aria-label="Seuil de quota utilisé en pourcent" disabled={busy || (local && snapshot.read_only)} /><span>% <small>utilisé</small></span></label>
        <input class="range" type="range" min="1" max="100" step="1" bind:value={threshold} aria-label="Ajuster le seuil" style={`--level: ${thresholdValid ? threshold : 0}%`} disabled={busy || (local && snapshot.read_only)} />
        <div class="range-ends"><span>0 %</span><span>100 %</span></div>
        <div class="threshold-footer"><span class="faint small">{thresholdValid ? `${percent(100 - threshold)} % de marge restante` : 'Choisissez un seuil supérieur à 0 et inférieur ou égal à 100 %.'}</span><button class="btn small" class:primary={thresholdDirty} type="button" disabled={!thresholdDirty || !thresholdValid || busy || (local && snapshot.read_only)} onclick={saveThreshold}>Enregistrer</button></div>
      </div>
      {#if local}<div class="recovery"><Toggle checked={desktop.recovery} label="Signaler le retour sous le seuil" hint="Un seul message lorsque la consommation repasse sous la limite choisie." disabled={busy || snapshot.read_only} onchange={(v) => toggle(desktop.enabled, v)} /></div>{/if}
    </section>

    {#key `${scope}:${snapshot.hub_revision}`}<SourceAlertRules {scope} threshold={local ? desktop.threshold : hub?.threshold ?? 80} supported={hub?.source_rules_supported === true} />{/key}
    <div class="section-heading"><h2>Vos destinations</h2><span class="faint small">{local ? 'Envois depuis ce PC' : 'Envois depuis le Hub'}</span></div>
    <div class="destinations">
      {#each channels as channel (channel.id)}
        {@const state = local ? desktop[channel.id] : null}
        {@const last = local ? state?.last_result : result[channel.id]}
        {@const wait = waitSeconds(state, until[channel.id], now)}
        <section class="panel destination" aria-labelledby={`${scope}-${channel.id}`}>
          <div class="destination-head"><span class="channel-icon" data-channel={channel.id}><Icon name={channel.id} size={23} /></span><span class="destination-state" class:on={configured(channel.id)}><i></i>{configured(channel.id) ? 'Configurée' : 'Non configurée'}</span></div>
          <div><h2 id={`${scope}-${channel.id}`}>{channel.name}</h2><p class="faint small">{channel.detail}</p></div>
          {#if !local && channel.id === 'discord'}
            <div class="format">
              <label class="field"><span class="label">Format des alertes</span><select class="input" value={hub?.discord_format ?? 'text'} disabled={busy || loading || !hub?.discord_format} onchange={(e) => { const wanted = e.currentTarget.value as 'text' | 'image'; e.currentTarget.value = hub?.discord_format ?? 'text'; void saveFormat(wanted); }}><option value="text">Texte classique</option><option value="image">Carte illustrée Accord</option></select></label>
              {#if !hub?.discord_format}<p class="faint small">Format non configurable sur ce Hub. Le mode texte reste la référence rétrocompatible.</p>{/if}
              <button class="btn quiet small" type="button" onclick={() => { previewLoaded = false; preview = true; }}>Voir un aperçu Accord<Icon name="chevron" size={13} /></button>
              <p class="faint small">Le test de destination envoie un message fixe, sans carte Accord.</p>
            </div>
          {/if}
          {#if state?.warning}<p class="small warning" role="alert">{state.warning}</p>{/if}
          {#if configured(channel.id)}
            <p class="privacy"><Icon name="key" size={13} />{local ? state?.persisted ? 'Secret dans le coffre système' : 'Secret pour cette session' : 'Secret conservé sur le Hub'}</p>
            <div class="destination-actions"><button class="btn" type="button" disabled={busy || wait > 0 || last?.status === 'unavailable' || (local && snapshot.read_only)} onclick={() => test(channel.id)}><Icon name="send" size={14} />{testing === channel.id ? 'Envoi…' : wait > 0 ? `Patienter ${wait} s` : 'Tester la destination'}</button><button class="btn quiet small" type="button" disabled={busy || (local && snapshot.read_only)} onclick={() => { wipe(); editing = channel.id; }}>Modifier</button><button class="remove" type="button" aria-label={`Retirer ${channel.name}`} title="Retirer la destination" disabled={busy || (local && snapshot.read_only)} onclick={() => removing = channel.id}><Icon name="trash" size={15} /></button></div>
          {:else}
            <p class="privacy">{local ? 'Votre secret reste sur cet ordinateur.' : 'Votre secret sera enregistré sur le Hub.'}</p>
            <button class="btn configure" type="button" disabled={busy || (local && snapshot.read_only)} onclick={() => { wipe(); editing = channel.id; }}><Icon name="plus" size={14} />Configurer {channel.name}</button>
          {/if}
          {#if last}
            <div class="delivery" class:accepted={last.status === 'sent'} role="status"><Icon name={last.status === 'sent' ? 'check' : 'info'} size={14} /><div><strong>{resultLabel(last)}</strong><p>{last.message}</p>{#if state?.last_attempt}<span>{ago(state.last_attempt, now)}</span>{/if}</div></div>
          {/if}
        </section>
      {/each}
    </div>
    <div class="footnote"><Icon name="info" size={15} /><p>{local ? 'La veille suit uniquement les sources locales. Elle s’arrête quand vous quittez Zanryo ou éteignez ce PC.' : 'Le Hub suit ses sources et les mesures qui lui sont synchronisées. Ses alertes continuent quand ce PC est éteint.'} Un test envoie un message fixe ; il ne déclenche aucune alerte de quota.</p></div>
  {/if}
</div>

<Dialog bind:open={() => editing !== null, (v) => { if (!v) { editing = null; wipe(); } }} title={`${editing === 'discord' ? 'Discord' : 'Telegram'} · ${local ? 'cet ordinateur' : 'Hub'}`} onclose={wipe}>
  <form class="stack" onsubmit={saveDestination}>
    <p class="muted small">{local ? 'Cette destination sert uniquement à la veille de ce PC.' : 'Cette destination sert aux alertes de votre espace Hub.'} Les secrets enregistrés ne sont jamais réaffichés.</p>
    {#if editing === 'discord'}
      <label class="field"><span class="label">URL du webhook</span><input class="input mono" type="password" bind:value={webhook} autocomplete="off" spellcheck="false" maxlength="2048" placeholder="https://discord.com/api/webhooks/…" /><span class="hint">Dans Discord : Paramètres du salon › Intégrations › Webhooks.</span></label>
      {#if webhook && !valid}<p class="small warning">Utilisez l’adresse complète discord.com/api/webhooks/ID/TOKEN, sans paramètres ni fragment.</p>{/if}
    {:else}
      <label class="field"><span class="label">Jeton du bot</span><input class="input mono" type="password" bind:value={token} autocomplete="off" spellcheck="false" maxlength="256" placeholder="123456:ABC…" /><span class="hint">Créez votre bot avec BotFather, puis ouvrez une conversation avec lui.</span></label>
      <label class="field"><span class="label">Identifiant du chat</span><input class="input mono" bind:value={chat} autocomplete="off" spellcheck="false" maxlength="65" placeholder="-1001234567890 ou @canal" /><span class="hint">Identifiant numérique non nul ou nom public du canal. Le bot doit pouvoir y écrire.</span></label>
      {#if token && chat && !valid}<p class="small warning">Vérifiez le format du jeton et l’identifiant de la conversation.</p>{/if}
    {/if}
    {#if local}<Toggle bind:checked={remember} label="Mémoriser dans le coffre système" hint="Désactivé : secret en mémoire, à saisir après chaque redémarrage. Aucun repli en clair." />{/if}
    <p class="faint small">Enregistrer ne déclenche aucun envoi. Vous pourrez ensuite envoyer un test.</p>
    <div class="row dialog-actions"><button class="btn quiet" type="button" onclick={() => { editing = null; wipe(); }}>Annuler</button><button class="btn primary" disabled={!valid || busy}>Enregistrer la destination</button></div>
  </form>
</Dialog>
<ConfirmDialog bind:open={() => removing !== null, (v) => { if (!v) removing = null; }} title={`Retirer ${removing === 'discord' ? 'Discord' : 'Telegram'} ?`} confirmLabel="Retirer la destination" danger {busy} onconfirm={remove}><p>{local ? 'Ce PC' : 'Le Hub'} n’enverra plus de notifications à cette destination. Son secret devra être saisi de nouveau pour la réactiver.</p></ConfirmDialog>

<Dialog bind:open={preview} title="Accord · démonstration" wide>
  <div class="stack">
    <p class="muted small">Données fictives, exportées du renderer Accord du Hub. Cet aperçu local n’envoie rien et ne confirme pas une livraison Discord.</p>
    <div class="row"><button class="btn small" class:primary={example === 'threshold'} type="button" onclick={() => { example = 'threshold'; previewLoaded = false; }}>Seuil atteint</button><button class="btn small" class:primary={example === 'exhausted'} type="button" onclick={() => { example = 'exhausted'; previewLoaded = false; }}>Quota épuisé</button></div>
    <figure class="accord" aria-busy={!previewLoaded}><img src={example === 'threshold' ? accordThreshold : accordExhausted} alt={example === 'threshold' ? 'Démonstration Accord : Codex, fenêtre 5 h, 15 % restant, seuil 80 % utilisé.' : 'Démonstration Accord : Codex, fenêtre 5 h, quota épuisé, reset inconnu.'} onload={() => previewLoaded = true} /><figcaption>DÉMONSTRATION · aucune mesure réelle</figcaption></figure>
    <p class="faint small">Le Hub envoie les retours sous le seuil en texte. Si le renderer est indisponible, une alerte illustrée peut aussi être remplacée par du texte.</p>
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
