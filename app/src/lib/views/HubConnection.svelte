<script lang="ts">
  import { backend } from '$lib/backend';
  import { app } from '$lib/store.svelte';
  import { ago, plural } from '$lib/format';
  import { normalizeHubUrl } from '$lib/hubUrl';
  import { prefs } from '$lib/prefs.svelte';
  import { remoteSources } from '$lib/model';
  import { tr } from '$lib/i18n.svelte';
  import Icon from '$lib/ui/Icon.svelte';
  import Toggle from '$lib/ui/Toggle.svelte';

  const snapshot = $derived(app.snapshot!);
  const hub = $derived(snapshot.config.hub);
  const readOnly = $derived(snapshot.read_only);

  const savedUrl = $derived(hub.url);
  const savedEnabled = $derived(hub.enabled);
  const savedSync = $derived(hub.sync_enabled);
  const savedInsecure = $derived(hub.allow_insecure_local);

  let url = $state('');
  let enabled = $state(false);
  let sync = $state(false);
  let insecure = $state(false);
  let key = $state('');
  let remember = $state(true);

  $effect(() => {
    url = savedUrl;
    enabled = savedEnabled;
    sync = savedSync;
    insecure = savedInsecure;
  });
  // Une clé saisie ne survit pas à la fermeture de l’écran.
  $effect(() => () => (key = ''));

  const dirty = $derived(url.trim() !== savedUrl || enabled !== savedEnabled || sync !== savedSync || insecure !== savedInsecure);
  const urlChanges = $derived(url.trim() !== savedUrl && snapshot.has_hub_key);
  const plainHttp = $derived(/^http:\/\//i.test(url.trim()));
  // Relevés poussés au Hub par d’autres ordinateurs (ceux de ce PC ont la même identité qu’une source locale).
  const others = $derived.by(() => {
    const own = new Set(snapshot.sources.map((v) => v.identity).filter(Boolean));
    return remoteSources(snapshot).filter((s) => s.origin === 'client' && !own.has(s.id)).length;
  });
  const keyShapeOk = $derived(key.startsWith('zry_') && key.length === 47);

  const step1 = $derived(savedUrl !== '' && savedEnabled);
  const step2 = $derived(snapshot.has_hub_key);
  const step3 = $derived(snapshot.remote.checked_at !== null && !snapshot.remote.error);

  async function saveSettings(event: SubmitEvent) {
    event.preventDefault();
    url = normalizeHubUrl(url);
    if (/^http:\/\//i.test(url) && !insecure) {
      app.fail(tr('Adresse en HTTP : cochez « J’accepte d’utiliser HTTP sur mon réseau local » pour l’enregistrer.', 'HTTP address: tick “I accept using HTTP on my local network” to save it.'));
      return;
    }
    await app.changeConfig(
      'hub-config',
      {
        kind: 'hub',
        url: url.trim() !== savedUrl ? url.trim() : undefined,
        enabled: enabled !== savedEnabled ? enabled : undefined,
        sync_enabled: sync !== savedSync ? sync : undefined,
        allow_insecure_local: insecure !== savedInsecure ? insecure : undefined,
      },
      urlChanges
        ? tr('Adresse enregistrée. La clé et la file de synchronisation de l’ancien Hub ont été retirées.', 'Address saved. The key and sync queue of the old Hub have been removed.')
        : tr('Réglages du Hub enregistrés.', 'Hub settings saved.'),
    );
  }

  async function saveKey(event: SubmitEvent) {
    event.preventDefault();
    const value = key;
    key = '';
    await app.run(
      'hub-key',
      async () => (app.snapshot = await backend.setHubKey(value, remember)),
      value ? tr('Clé enregistrée.', 'Key saved.') : tr('Clé retirée.', 'Key removed.'),
    );
  }

  const removeKey = () => app.run('hub-key', async () => (app.snapshot = await backend.setHubKey('', false)), tr('Clé retirée.', 'Key removed.'));
  const test = () =>
    app.run('hub-test', async () => (app.snapshot = await backend.testHub()), tr('Connexion confirmée : le Hub répond et la clé est acceptée.', 'Connection confirmed: the Hub responds and the key is accepted.'));
</script>

<div class="stack">
  <div class="modes">
    <div class="mode">
      <h3><Icon name="sources" size={16} /> {tr('Synchroniser vos relevés locaux', 'Sync your local readings')}</h3>
      <p class="faint small">
        {tr('Desktop collecte sur ce PC puis transmet ses mesures au Hub (relevé « client-reported », non vérifié). Il ne collecte que PC allumé : ce n’est pas un collecteur du Hub.', 'Desktop collects on this PC, then sends its measurements to the Hub (“client-reported” reading, not verified). It only collects while the PC is on: it is not a Hub collector.')}
      </p>
    </div>
    <div class="mode">
      <h3><Icon name="cloud" size={16} /> {tr('Collecte autonome sur le Hub', 'Autonomous collection on the Hub')}</h3>
      <p class="faint small">
        {tr('Ajoutez Codex, Claude Code, Antigravity ou Grok Build dans Sources → Mon Hub.', 'Add Codex, Claude Code, Antigravity or Grok Build in Sources → My Hub.')}
        {tr('Le Hub conserve leurs sessions et relève les quotas même lorsque ce PC est éteint.', 'The Hub keeps their sessions and reads quotas even when this PC is off.')}
      </p>
    </div>
  </div>

  <ol class="steps">
    <!-- 1 · adresse -->
    <li class:done={step1}>
      <span class="dot" aria-hidden="true">{#if step1}<Icon name="check" size={13} />{:else}1{/if}</span>
      <form class="panel stack" onsubmit={saveSettings}>
        <div class="stack" style="gap: 3px">
          <h2>{tr('Adresse du Hub', 'Hub address')}</h2>
          <p class="faint small">{tr('L’origine de votre Hub auto-hébergé, sans chemin ni identifiants.', 'The origin of your self-hosted Hub, without path or credentials.')}</p>
        </div>
        <label class="field">
          <span class="label">URL</span>
          <input class="input" type="text" inputmode="url" bind:value={url} onblur={() => (url = normalizeHubUrl(url))} placeholder={tr('hub.exemple.fr ou 192.168.1.10:7007', 'hub.example.com or 192.168.1.10:7007')} spellcheck="false" autocomplete="off" disabled={readOnly} />
        </label>
        {#if plainHttp}
          <div class="callout warn">
            <Icon name="warn" size={16} />
            <div class="stack" style="gap: 8px">
              <span>{tr('HTTP n’est accepté que vers localhost ou une adresse réseau privée, et seulement si vous acceptez le risque : le trafic n’est pas chiffré.', 'HTTP is only accepted for localhost or a private network address, and only if you accept the risk: traffic is not encrypted.')}</span>
              <Toggle bind:checked={insecure} label={tr('J’accepte d’utiliser HTTP sur mon réseau local', 'I accept using HTTP on my local network')} />
            </div>
          </div>
        {/if}
        <div class="stack" style="gap: 14px">
          <Toggle bind:checked={enabled} label={tr('Activer la connexion au Hub', 'Enable the Hub connection')} hint={tr('Consultation des sources et des quotas du Hub, au plus une fois par minute.', 'Reads the Hub’s sources and quotas, at most once a minute.')} disabled={readOnly} />
          <Toggle
            bind:checked={sync}
            label={tr('Envoyer mes futures mesures locales au Hub', 'Send my future local measurements to the Hub')}
            hint={tr('Seules les prochaines collectes sont transmises, jamais l’historique. Aucun secret fournisseur ne quitte ce PC.', 'Only the next collections are sent, never the history. No provider secret leaves this PC.')}
            disabled={readOnly || !enabled}
          />
          <!-- Préférence d’affichage, appliquée tout de suite : hors du bouton « Enregistrer ». -->
          <Toggle
            checked={prefs.otherDesktops}
            onchange={(on: boolean) => prefs.setOtherDesktops(on)}
            label={tr('Afficher les relevés de mes autres ordinateurs', 'Show readings from my other computers')}
            hint={others > 0
              ? tr(`${plural(others, 'source reçue', 'sources reçues')} d’un autre Zanryo Desktop. Les relevés de ce PC restent sur leurs cartes locales.`, `${plural(others, 'source received', 'sources received')} from another Zanryo Desktop. This PC’s readings stay on its local cards.`)
              : tr('Mesures envoyées au Hub par un autre Zanryo Desktop. Les relevés de ce PC restent sur leurs cartes locales.', 'Measurements sent to the Hub by another Zanryo Desktop. This PC’s readings stay on its local cards.')}
          />
        </div>
        {#if urlChanges}
          <p class="callout warn"><Icon name="warn" size={16} /><span>{tr('Changer l’adresse retire la clé enregistrée et la file de synchronisation de l’ancien Hub. L’historique local est conservé.', 'Changing the address removes the saved key and the sync queue of the old Hub. Local history is kept.')}</span></p>
        {/if}
        <div class="row">
          <button class="btn primary" disabled={!dirty || readOnly || app.busy['hub-config']}>{tr('Enregistrer', 'Save')}</button>
          {#if dirty}<span class="faint small">{tr('Modifications non enregistrées', 'Unsaved changes')}</span>{/if}
        </div>
      </form>
    </li>

    <!-- 2 · clé -->
    <li class:done={step2}>
      <span class="dot" aria-hidden="true">{#if step2}<Icon name="check" size={13} />{:else}2{/if}</span>
      <form class="panel stack" onsubmit={saveKey}>
        <div class="stack" style="gap: 3px">
          <h2>{tr('Clé privée de votre espace', 'Private key for your space')}</h2>
          <p class="faint small">{tr('Commence par', 'Starts with')} <span class="mono">zry_</span>. {tr('Elle ouvre votre espace privé : ne la partagez pas. Elle n’est jamais réaffichée.', 'It opens your private space: do not share it. It is never shown again.')}</p>
        </div>
        <p class="keystate">
          <Icon name="key" size={16} />
          {#if !snapshot.has_hub_key}
            <span>{tr('Aucune clé enregistrée.', 'No key saved.')}</span>
          {:else if snapshot.key_persisted}
            <span>{tr('Clé conservée dans le', 'Key kept in the')} <strong>{tr('coffre de votre système', 'system vault')}</strong>.</span>
          {:else}
            <span>{tr('Clé', 'Key')} <strong>{tr('temporaire en mémoire', 'temporary, in memory')}</strong>{tr(' : à ressaisir au prochain lancement.', ': to enter again at the next launch.')}</span>
          {/if}
        </p>
        {#if snapshot.secret_warning}
          <p class="callout warn selectable" role="status"><Icon name="warn" size={16} /><span>{snapshot.secret_warning}</span></p>
        {/if}
        <label class="field">
          <span class="label">{snapshot.has_hub_key ? tr('Remplacer la clé', 'Replace the key') : tr('Coller la clé', 'Paste the key')}</span>
          <input class="input mono" type="password" bind:value={key} autocomplete="off" spellcheck="false" placeholder="zry_…" disabled={readOnly} />
          {#if key && !keyShapeOk}<span class="hint">{tr('Format attendu : zry_ suivi de 43 caractères.', 'Expected format: zry_ followed by 43 characters.')}</span>{/if}
        </label>
        <Toggle
          bind:checked={remember}
          label={tr('Mémoriser dans le coffre du système', 'Remember in the system vault')}
          hint={savedUrl === '' ? tr('Enregistrez d’abord l’adresse du Hub.', 'Save the Hub address first.') : tr('Sinon la clé reste en mémoire jusqu’à la fermeture de Zanryo.', 'Otherwise the key stays in memory until Zanryo closes.')}
          disabled={readOnly || savedUrl === ''}
        />
        <div class="row">
          <button class="btn primary" disabled={!keyShapeOk || readOnly || app.busy['hub-key']}>{tr('Enregistrer la clé', 'Save key')}</button>
          {#if snapshot.has_hub_key}
            <button class="btn quiet danger" type="button" disabled={readOnly || app.busy['hub-key']} onclick={removeKey}>{tr('Retirer la clé', 'Remove key')}</button>
          {/if}
        </div>
      </form>
    </li>

    <!-- 3 · test -->
    <li class:done={step3}>
      <span class="dot" aria-hidden="true">{#if step3}<Icon name="check" size={13} />{:else}3{/if}</span>
      <div class="panel stack">
        <div class="stack" style="gap: 3px">
          <h2>{tr('Tester la connexion', 'Test the connection')}</h2>
          <p class="faint small">{tr('Lit vos sources et quotas avec la clé, puis envoie les mesures dues si la synchronisation est active.', 'Reads your sources and quotas with the key, then sends due measurements if sync is on.')}</p>
        </div>
        <div class="row wrap">
          <button
            class="btn primary"
            type="button"
            disabled={!step1 || !step2 || snapshot.hub_busy || readOnly || app.busy['hub-test']}
            onclick={test}
          >
            <Icon name="link" size={15} />{snapshot.hub_busy || app.busy['hub-test'] ? tr('Connexion…', 'Connecting…') : tr('Tester la connexion', 'Test connection')}
          </button>
          {#if !step1 || !step2}
            <span class="faint small">{!step1 ? tr('Activez et enregistrez l’adresse', 'Turn on and save the address') : tr('Enregistrez la clé', 'Save the key')}{tr(' d’abord.', ' first.')}</span>
          {/if}
        </div>
        {#if snapshot.remote.error}
          <p class="callout bad selectable" role="alert"><Icon name="warn" size={16} /><span>{snapshot.remote.error}</span></p>
        {:else if snapshot.remote.checked_at}
          <p class="callout ok">
            <Icon name="check" size={16} />
            <span>{tr('Dernière consultation', 'Last check')} {ago(snapshot.remote.checked_at, app.now)} · {plural(snapshot.remote.sources.length, tr('source visible', 'visible source'), tr('sources visibles', 'visible sources'))}.</span>
          </p>
        {/if}
        <div class="queue">
          <p class="small">
            <strong>{tr('File de synchronisation :', 'Sync queue:')}</strong>
            {#if snapshot.pending_count === 0}{tr('vide.', 'empty.')}{:else}{plural(snapshot.pending_count, tr('mesure en attente', 'measure pending'), tr('mesures en attente', 'measures pending'))}{#if snapshot.blocked_count}{tr(', dont', ', including')} {snapshot.blocked_count} {tr(snapshot.blocked_count > 1 ? 'bloquées' : 'bloquée', 'blocked')}{/if}.{/if}
          </p>
          {#if snapshot.sync_error}<p class="callout warn selectable small"><Icon name="warn" size={15} /><span>{snapshot.sync_error}</span></p>{/if}
          <p class="faint small">{tr('La gestion de la file se trouve dans les Réglages.', 'Queue management is in Settings.')}</p>
        </div>
      </div>
    </li>
  </ol>
</div>

<style>
  .modes {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(250px, 1fr));
    gap: 14px;
  }
  .mode {
    padding: 14px 16px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--line);
    background: var(--field);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .mode h3 {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--text);
  }
  .steps {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 16px;
    position: relative;
  }
  .steps li {
    display: grid;
    grid-template-columns: 30px 1fr;
    gap: 14px;
    position: relative;
  }
  .steps li:not(:last-child)::before {
    content: '';
    position: absolute;
    left: 14px;
    top: 34px;
    bottom: -18px;
    width: 1px;
    background: linear-gradient(var(--line-2), transparent);
  }
  .dot {
    margin-top: 18px;
    width: 29px;
    height: 29px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    font: 600 12.5px/1 var(--font-ui);
    color: var(--text-2);
    border: 1px solid var(--line-2);
    background: var(--surface);
  }
  .done .dot {
    color: var(--accent);
    border-color: var(--accent-line);
    background: var(--accent-wash);
  }
  .keystate {
    display: flex;
    gap: 10px;
    align-items: center;
    font-size: 13px;
    color: var(--text-2);
  }
  .queue {
    padding-top: 12px;
    border-top: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
</style>
