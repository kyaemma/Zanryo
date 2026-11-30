<script lang="ts">
  import { app } from '$lib/store.svelte';
  import { hubConfigured } from '$lib/model';
  import { tr } from '$lib/i18n.svelte';
  import type { View } from '$lib/nav';
  import Icon from '$lib/ui/Icon.svelte';
  import NotificationSettings from './NotificationSettings.svelte';
  let { go }: { go: (view: View) => void } = $props();
  let scope = $state<'desktop' | 'hub'>('desktop');
  const settings = $derived(app.snapshot!.notifications);
  const active = $derived(settings.enabled && (settings.discord.configured || settings.telegram.configured));
  const connected = $derived(hubConfigured(app.snapshot!));
  function switchKey(e: KeyboardEvent) {
    if (['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(e.key)) {
      e.preventDefault();
      scope = e.key === 'Home' ? 'desktop' : e.key === 'End' ? 'hub' : scope === 'desktop' ? 'hub' : 'desktop';
      document.getElementById(`emitter-${scope}`)?.focus();
    }
  }
</script>

<div class="stack page">
  <header><span class="eyebrow">Notifications</span><h1>{tr('Gardez une longueur d’avance.', 'Stay one step ahead.')}</h1><p class="muted">{tr('Vos quotas évoluent. Choisissez où recevoir le signal.', 'Your quotas change. Choose where to receive the signal.')}</p></header>
  <div class="emitters" role="tablist" aria-label={tr('Émetteur des notifications', 'Notification sender')} tabindex="-1" onkeydown={switchKey}>
    <button class:active={scope === 'desktop'} role="tab" id="emitter-desktop" aria-selected={scope === 'desktop'} aria-controls="notification-panel" tabindex={scope === 'desktop' ? 0 : -1} type="button" onclick={() => scope = 'desktop'}><Icon name="desktop" size={20} /><span><strong>{tr('Cet ordinateur', 'This computer')}</strong><small>{tr('Sources locales · Zanryo ouvert', 'Local sources · Zanryo open')}</small></span><i class:on={active} title={active ? tr('Veille activée', 'Standby on') : tr('Veille en pause', 'Standby paused')}></i></button>
    <button class:active={scope === 'hub'} role="tab" id="emitter-hub" aria-selected={scope === 'hub'} aria-controls="notification-panel" tabindex={scope === 'hub' ? 0 : -1} type="button" onclick={() => scope = 'hub'}><Icon name="hub" size={20} /><span><strong>{tr('Votre Hub', 'Your Hub')}</strong><small>{tr('À distance · même PC éteint', 'Remote · even when this PC is off')}</small></span><i class:on={connected} title={connected ? tr('Hub configuré', 'Hub configured') : tr('Hub non connecté', 'Hub not connected')}></i></button>
  </div>
  <div id="notification-panel" role="tabpanel" aria-labelledby={`emitter-${scope}`}>
    {#key scope}<NotificationSettings {scope} connect={() => go('hub')} />{/key}
  </div>
</div>

<style>
  .page { gap: 26px; }
  header { display: flex; flex-direction: column; gap: 8px; }
  header h1 { margin-top: 3px; }
  .emitters { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; }
  .emitters button { position: relative; display: flex; align-items: center; gap: 13px; padding: 17px 19px; color: var(--text-3); background: color-mix(in srgb, var(--rail) 75%, transparent); border: 1px solid var(--line); border-radius: var(--radius); cursor: pointer; text-align: left; font-family: var(--font-ui); transition: border-color .18s, background .18s; }
  .emitters button:hover { border-color: var(--line-2); color: var(--text-2); }
  .emitters button.active { border-color: var(--accent-line); background: color-mix(in srgb, var(--surface) 94%, var(--accent)); color: var(--accent); }
  .emitters span { display: flex; flex-direction: column; gap: 3px; }
  .emitters strong { font-size: 13px; color: var(--text-2); font-weight: 600; }
  .emitters .active strong { color: var(--text); }
  .emitters small { font-size: 11px; color: var(--text-3); }
  .emitters i { margin-left: auto; width: 5px; height: 5px; background: var(--idle); border-radius: 50%; flex: none; }
  .emitters i.on { background: var(--ok); }
  @media (max-width: 820px) { .emitters button { padding: 14px 12px; gap: 9px; } .emitters small { max-width: 20ch; } }
</style>
