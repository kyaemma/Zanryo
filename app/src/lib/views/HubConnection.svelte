<script lang="ts">
  import { backend } from '$lib/backend';
  import { app } from '$lib/store.svelte';
  import { ago, plural } from '$lib/format';
  import { normalizeHubUrl } from '$lib/hubUrl';
  import { prefs } from '$lib/prefs.svelte';
  import { remoteSources } from '$lib/model';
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
      app.fail('Adresse en HTTP : cochez « J’accepte d’utiliser HTTP sur mon réseau local » pour l’enregistrer.');
      return;
    }
    await app.saveConfig(
      'hub-config',
      (config) => {
        config.hub = { url: url.trim(), enabled, sync_enabled: sync, allow_insecure_local: insecure };
      },
      urlChanges ? 'Adresse enregistrée. La clé et la file de synchronisation de l’ancien Hub ont été retirées.' : 'Réglages du Hub enregistrés.',
    );
  }

  async function saveKey(event: SubmitEvent) {
    event.preventDefault();
    const value = key;
    key = '';
    await app.run(
      'hub-key',
      async () => (app.snapshot = await backend.setHubKey(value, remember)),
      value ? 'Clé enregistrée.' : 'Clé retirée.',
    );
  }

  const removeKey = () => app.run('hub-key', async () => (app.snapshot = await backend.setHubKey('', false)), 'Clé retirée.');
  const test = () =>
    app.run('hub-test', async () => (app.snapshot = await backend.testHub()), 'Connexion confirmée : le Hub répond et la clé est acceptée.');
</script>

<div class="stack">
  <div class="modes">
    <div class="mode">
      <h3><Icon name="sources" size={16} /> Synchroniser vos relevés locaux</h3>
      <p class="faint small">
        Desktop collecte sur ce PC puis transmet ses mesures au Hub (relevé « client-reported », non vérifié). Il ne collecte que PC
        allumé : ce n’est pas un collecteur du Hub.
      </p>
    </div>
    <div class="mode">
      <h3><Icon name="cloud" size={16} /> Collecte autonome sur le Hub</h3>
      <p class="faint small">
        Ajoutez Codex, Claude Code, Antigravity ou Grok Build dans Sources → Mon Hub.
        Le Hub conserve leurs sessions et relève les quotas même lorsque ce PC est éteint.
      </p>
    </div>
  </div>

  <ol class="steps">
    <!-- 1 · adresse -->
    <li class:done={step1}>
      <span class="dot" aria-hidden="true">{#if step1}<Icon name="check" size={13} />{:else}1{/if}</span>
      <form class="panel stack" onsubmit={saveSettings}>
        <div class="stack" style="gap: 3px">
          <h2>Adresse du Hub</h2>
          <p class="faint small">L’origine de votre Hub auto-hébergé, sans chemin ni identifiants.</p>
        </div>
        <label class="field">
          <span class="label">URL</span>
          <input class="input" type="text" inputmode="url" bind:value={url} onblur={() => (url = normalizeHubUrl(url))} placeholder="hub.exemple.fr ou 192.168.1.10:7007" spellcheck="false" autocomplete="off" disabled={readOnly} />
        </label>
        {#if plainHttp}
          <div class="callout warn">
            <Icon name="warn" size={16} />
            <div class="stack" style="gap: 8px">
              <span>HTTP n’est accepté que vers localhost ou une adresse réseau privée, et seulement si vous acceptez le risque : le trafic n’est pas chiffré.</span>
              <Toggle bind:checked={insecure} label="J’accepte d’utiliser HTTP sur mon réseau local" />
            </div>
          </div>
        {/if}
        <div class="stack" style="gap: 14px">
          <Toggle bind:checked={enabled} label="Activer la connexion au Hub" hint="Consultation des sources et des quotas du Hub, au plus une fois par minute." disabled={readOnly} />
          <Toggle
            bind:checked={sync}
            label="Envoyer mes futures mesures locales au Hub"
            hint="Seules les prochaines collectes sont transmises, jamais l’historique. Aucun secret fournisseur ne quitte ce PC."
            disabled={readOnly || !enabled}
          />
          <!-- Préférence d’affichage, appliquée tout de suite : hors du bouton « Enregistrer ». -->
          <Toggle
            checked={prefs.otherDesktops}
            onchange={(on: boolean) => prefs.setOtherDesktops(on)}
            label="Afficher les relevés de mes autres ordinateurs"
            hint={others > 0
              ? `${plural(others, 'source reçue', 'sources reçues')} d’un autre Zanryo Desktop. Les relevés de ce PC restent sur leurs cartes locales.`
              : 'Mesures envoyées au Hub par un autre Zanryo Desktop. Les relevés de ce PC restent sur leurs cartes locales.'}
          />
        </div>
        {#if urlChanges}
          <p class="callout warn"><Icon name="warn" size={16} /><span>Changer l’adresse retire la clé enregistrée et la file de synchronisation de l’ancien Hub. L’historique local est conservé.</span></p>
        {/if}
        <div class="row">
          <button class="btn primary" disabled={!dirty || readOnly || app.busy['hub-config']}>Enregistrer</button>
          {#if dirty}<span class="faint small">Modifications non enregistrées</span>{/if}
        </div>
      </form>
    </li>

    <!-- 2 · clé -->
    <li class:done={step2}>
      <span class="dot" aria-hidden="true">{#if step2}<Icon name="check" size={13} />{:else}2{/if}</span>
      <form class="panel stack" onsubmit={saveKey}>
        <div class="stack" style="gap: 3px">
          <h2>Clé privée de votre espace</h2>
          <p class="faint small">Commence par <span class="mono">zry_</span>. Elle ouvre votre espace privé : ne la partagez pas. Elle n’est jamais réaffichée.</p>
        </div>
        <p class="keystate">
          <Icon name="key" size={16} />
          {#if !snapshot.has_hub_key}
            <span>Aucune clé enregistrée.</span>
          {:else if snapshot.key_persisted}
            <span>Clé conservée dans le <strong>coffre de votre système</strong>.</span>
          {:else}
            <span>Clé <strong>temporaire en mémoire</strong> : à ressaisir au prochain lancement.</span>
          {/if}
        </p>
        {#if snapshot.secret_warning}
          <p class="callout warn selectable" role="status"><Icon name="warn" size={16} /><span>{snapshot.secret_warning}</span></p>
        {/if}
        <label class="field">
          <span class="label">{snapshot.has_hub_key ? 'Remplacer la clé' : 'Coller la clé'}</span>
          <input class="input mono" type="password" bind:value={key} autocomplete="off" spellcheck="false" placeholder="zry_…" disabled={readOnly} />
          {#if key && !keyShapeOk}<span class="hint">Format attendu : zry_ suivi de 43 caractères.</span>{/if}
        </label>
        <Toggle
          bind:checked={remember}
          label="Mémoriser dans le coffre du système"
          hint={savedUrl === '' ? 'Enregistrez d’abord l’adresse du Hub.' : 'Sinon la clé reste en mémoire jusqu’à la fermeture de Zanryo.'}
          disabled={readOnly || savedUrl === ''}
        />
        <div class="row">
          <button class="btn primary" disabled={!keyShapeOk || readOnly || app.busy['hub-key']}>Enregistrer la clé</button>
          {#if snapshot.has_hub_key}
            <button class="btn quiet danger" type="button" disabled={readOnly || app.busy['hub-key']} onclick={removeKey}>Retirer la clé</button>
          {/if}
        </div>
      </form>
    </li>

    <!-- 3 · test -->
    <li class:done={step3}>
      <span class="dot" aria-hidden="true">{#if step3}<Icon name="check" size={13} />{:else}3{/if}</span>
      <div class="panel stack">
        <div class="stack" style="gap: 3px">
          <h2>Tester la connexion</h2>
          <p class="faint small">Lit vos sources et quotas avec la clé, puis envoie les mesures dues si la synchronisation est active.</p>
        </div>
        <div class="row wrap">
          <button
            class="btn primary"
            type="button"
            disabled={!step1 || !step2 || snapshot.hub_busy || readOnly || app.busy['hub-test']}
            onclick={test}
          >
            <Icon name="link" size={15} />{snapshot.hub_busy || app.busy['hub-test'] ? 'Connexion…' : 'Tester la connexion'}
          </button>
          {#if !step1 || !step2}
            <span class="faint small">{!step1 ? 'Activez et enregistrez l’adresse' : 'Enregistrez la clé'} d’abord.</span>
          {/if}
        </div>
        {#if snapshot.remote.error}
          <p class="callout bad selectable" role="alert"><Icon name="warn" size={16} /><span>{snapshot.remote.error}</span></p>
        {:else if snapshot.remote.checked_at}
          <p class="callout ok">
            <Icon name="check" size={16} />
            <span>Dernière consultation {ago(snapshot.remote.checked_at, app.now)} · {plural(snapshot.remote.sources.length, 'source visible', 'sources visibles')}.</span>
          </p>
        {/if}
        <div class="queue">
          <p class="small">
            <strong>File de synchronisation :</strong>
            {#if snapshot.pending_count === 0}vide.{:else}{plural(snapshot.pending_count, 'mesure en attente', 'mesures en attente')}{#if snapshot.blocked_count}, dont {snapshot.blocked_count} bloquée{snapshot.blocked_count > 1 ? 's' : ''}{/if}.{/if}
          </p>
          {#if snapshot.sync_error}<p class="callout warn selectable small"><Icon name="warn" size={15} /><span>{snapshot.sync_error}</span></p>{/if}
          <p class="faint small">La gestion de la file se trouve dans les Réglages.</p>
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
