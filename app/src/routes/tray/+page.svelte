<script lang="ts">
  import { onMount } from 'svelte';
  import { backend } from '$lib/backend';
  import { app } from '$lib/store.svelte';
  import { tr } from '$lib/i18n.svelte';
  import { percent } from '$lib/format';
  import { hubConfigured } from '$lib/model';
  import { prefs, type GaugeStyle } from '$lib/prefs.svelte';
  import { providerOf } from '$lib/providers';
  import { collectableIds, isRefreshing, refreshAll, refreshing } from '$lib/refresh';
  import { trayView, type TrayRow } from '$lib/trayModel';
  import GlobalStatus from '$lib/ui/GlobalStatus.svelte';
  import Icon from '$lib/ui/Icon.svelte';
  import Logo from '$lib/ui/Logo.svelte';

  /**
   * Mini-fenêtre de la zone de notification. Elle ne collecte rien : elle relit le snapshot du
   * backend natif quand elle devient visible, puis à chaque changement signalé par Rust.
   * Deux onglets : les quotas (le plus serré en tête) et quelques réglages déjà présents dans l’application.
   */
  const view = $derived(app.snapshot ? trayView(app.snapshot, app.now, prefs.hiddenSet, prefs.otherDesktops) : null);
  const snapshot = $derived(app.snapshot);

  type Tab = 'quotas' | 'settings';
  let tab = $state<Tab>('quotas');

  let root = $state<HTMLElement>();
  let open = $state<HTMLButtonElement>();
  let visible = $state(false);

  // Chaque ligne n’affiche que sa fenêtre la plus contrainte : le détail reste dans l’application.
  interface Line {
    row: TrayRow;
    left: number | null;
    fill: string;
    ink: string;
    alpha: number;
    sub: string;
    tone: 'muted' | 'warn' | 'bad' | 'info';
    title: string;
  }

  function line(row: TrayRow): Line {
    const g = row.gauges[0];
    const tone = providerOf(row.provider).tone;
    const level = g?.level ?? 'none';
    const fill = !g || g.stale ? 'var(--idle)' : level === 'critical' ? 'var(--bad)' : level === 'low' ? 'var(--warn)' : tone;
    const ink = !g || g.stale ? 'var(--text-2)' : level === 'critical' ? 'var(--bad)' : level === 'low' ? 'var(--warn)' : 'var(--text)';
    const where = row.origin === 'local' ? '' : row.origin === 'hub' ? 'Hub · ' : tr('Via un Desktop · ', 'Via a Desktop · ');
    let sub: string;
    let subTone: Line['tone'] = 'muted';
    if (row.health === 'disabled') sub = tr('En pause', 'Paused');
    else if (row.health === 'error') {
      // Même état que dans l’application : un quota absent n’est pas une panne.
      sub = `${row.stage.label}${g ? tr(' · dernière valeur', ' · last value') : ''}`;
      subTone = row.stage.tone === 'info' ? 'info' : row.stage.tone === 'warn' ? 'warn' : 'bad';
    } else if (!g || g.left === null) sub = row.measured ?? tr('Aucune mesure pour l’instant', 'No reading yet');
    else if (g.stale) {
      sub = tr(`Données anciennes · ${g.window}`, `Stale data · ${g.window}`);
      subTone = 'warn';
    } else sub = `${g.window} · ${g.reset}`;
    return {
      row,
      left: g?.left ?? null,
      fill,
      ink,
      alpha: !g || g.stale || row.health === 'error' ? 0.55 : 1,
      sub: where + sub,
      tone: subTone,
      title: g?.title ?? sub,
    };
  }

  const lines = $derived(view ? view.rows.map(line) : []);
  // Le quota le plus serré parmi les mesures à jour, sinon parmi toutes les mesures connues.
  const hero = $derived.by(() => {
    const measured = lines.filter((l) => l.left !== null && l.row.health !== 'disabled');
    const fresh = measured.filter((l) => !l.row.gauges[0]?.stale && l.row.health !== 'error');
    const pool = fresh.length ? fresh : measured;
    return pool.reduce<Line | null>((best, l) => (best === null || l.left! < best.left! ? l : best), null);
  });
  const others = $derived(lines.filter((l) => l !== hero));
  const attention = $derived(view?.summary.tone === 'bad');

  const ring = (r: number, left: number | null) => {
    const c = 2 * Math.PI * r;
    return `${((c * (left ?? 0)) / 100).toFixed(2)} ${c.toFixed(2)}`;
  };

  // Réglages rapides : uniquement des réglages qui existent déjà dans l’application.
  const alerts = $derived(snapshot?.notifications);
  const alertsBusy = $derived(!!app.busy['notifications-desktop'] || !!alerts?.busy || !!snapshot?.read_only);
  const toggleAlerts = () => {
    const current = snapshot;
    if (!current) return;
    void app.run('notifications-desktop', async () => {
      app.snapshot = await backend.saveNotifications({ enabled: !current.notifications.enabled }, current.snapshot_revision);
    });
  };
  const keepInTray = $derived(!!snapshot?.ui.close_to_tray && !!snapshot?.ui.tray_available);
  const toggleKeep = () =>
    void app.run('close-to-tray', async () => (app.snapshot = await backend.setCloseToTray(!keepInTray)));
  const canRefresh = $derived(!!snapshot && (collectableIds().length > 0 || hubConfigured(snapshot)));
  const refreshBusy = $derived(!!app.busy[refreshing.all]);
  // Une erreur d’action n’a pas de toast ici : elle s’affiche sous les réglages.
  const lastError = $derived([...app.toasts].reverse().find((t) => t.kind === 'bad')?.text ?? null);

  const styles = $derived<{ id: GaugeStyle; label: string }[]>([
    { id: 'bars', label: tr('Barres', 'Bars') },
    { id: 'rings', label: tr('Anneaux', 'Rings') },
  ]);

  // Minuteries seulement pendant que la fenêtre est affichée : masquée, elle ne consomme rien.
  $effect(() => {
    if (!visible) return;
    tab = 'quotas';
    void app.reload();
    const clock = setInterval(() => (app.now = Date.now()), 10_000);
    const reload = setInterval(() => void app.reload(), 30_000);
    queueMicrotask(() => open?.focus());
    return () => {
      clearInterval(clock);
      clearInterval(reload);
    };
  });

  // Rust garde la fenêtre ancrée à l’icône : il lui suffit de connaître la hauteur du contenu.
  $effect(() => {
    if (!root) return;
    let frame = 0;
    let last = 0;
    const report = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        const height = Math.ceil(root!.getBoundingClientRect().height);
        if (height !== last) {
          last = height;
          void backend.trayResize(height).catch(() => {});
        }
      });
    };
    const observer = new ResizeObserver(report);
    observer.observe(root);
    report();
    return () => {
      observer.disconnect();
      cancelAnimationFrame(frame);
    };
  });

  onMount(() => {
    const stop = app.start({ poll: false });
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void (async () => {
      // Sans écouteur, la fenêtre reste utilisable : elle relit ses données à chaque affichage demandé par Rust.
      try {
        const off = await backend.onTrayVisible((now) => (visible = now));
        if (disposed) return off();
        unlisten = off;
      } catch {
        visible = true;
      }
      await app.reload();
      // La fenêtre n’est montrée qu’une fois ses données lues et son écouteur en place.
      await backend.trayReady().catch(() => {});
    })();
    return () => {
      disposed = true;
      unlisten?.();
      stop();
    };
  });

  function key(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      event.preventDefault();
      void backend.hideTray();
    }
  }

  // Flèches gauche/droite entre les deux onglets, comme une barre d’onglets native.
  function tabKey(event: KeyboardEvent) {
    if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return;
    event.preventDefault();
    tab = tab === 'quotas' ? 'settings' : 'quotas';
    queueMicrotask(() => document.getElementById(`tab-${tab}`)?.focus());
  }
</script>

<svelte:window onkeydown={key} oncontextmenu={(e) => e.preventDefault()} />

{#snippet meter(l: Line, size: number, stroke: number)}
  {@const r = (size - stroke) / 2}
  <svg class="ring" width={size} height={size} viewBox="0 0 {size} {size}" aria-hidden="true">
    <circle cx={size / 2} cy={size / 2} {r} fill="none" stroke="var(--track)" stroke-width={stroke} />
    {#if l.left !== null}
      <circle
        cx={size / 2}
        cy={size / 2}
        {r}
        fill="none"
        stroke={l.fill}
        stroke-width={stroke}
        stroke-linecap="round"
        stroke-dasharray={ring(r, Math.max(l.left, 1))}
        opacity={l.alpha}
      />
    {/if}
  </svg>
{/snippet}

{#snippet glyph(provider: string, size: number)}
  {@const p = providerOf(provider)}
  {#if p.glyph}
    <svg width={size} height={size} viewBox="0 0 24 24" aria-hidden="true"><path d={p.glyph} fill={p.ink} fill-rule={p.rule} /></svg>
  {:else}
    <span class="initial" style:color={p.ink}>{p.name.charAt(0)}</span>
  {/if}
{/snippet}

{#snippet badge(provider: string, size: number)}
  {@const p = providerOf(provider)}
  <span class="badge" style:width="{size}px" style:height="{size}px" style:background={p.badge} style:box-shadow="inset 0 0 0 1px {p.edge}">
    {@render glyph(provider, Math.round(size * 0.56))}
  </span>
{/snippet}

<main class="pop" bind:this={root} aria-label="Zanryo">
  <header>
    <Logo size={24} />
    <span class="grow"></span>
    <div class="tabs" role="tablist" aria-label={tr('Vue', 'View')}>
      <button
        id="tab-quotas"
        type="button"
        role="tab"
        aria-selected={tab === 'quotas'}
        aria-controls="panel-quotas"
        tabindex={tab === 'quotas' ? 0 : -1}
        onclick={() => (tab = 'quotas')}
        onkeydown={tabKey}
      >
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M12 14l4-4" /><path d="M3.34 19a10 10 0 1 1 17.32 0" /></svg>
        {tr('Quotas', 'Quotas')}
        {#if attention}<i class="alert-dot" aria-hidden="true"></i><span class="sr-only">{tr(', sources à vérifier', ', sources to check')}</span>{/if}
      </button>
      <button
        id="tab-settings"
        type="button"
        role="tab"
        aria-selected={tab === 'settings'}
        aria-controls="panel-settings"
        tabindex={tab === 'settings' ? 0 : -1}
        onclick={() => (tab = 'settings')}
        onkeydown={tabKey}
      >
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M4 7h10M18 7h2M4 17h4M12 17h8" /><circle cx="16" cy="7" r="2" /><circle cx="10" cy="17" r="2" /></svg>
        {tr('Réglages', 'Settings')}
      </button>
    </div>
  </header>

  {#if tab === 'quotas'}
    <div id="panel-quotas" class="tabpanel" role="tabpanel" aria-labelledby="tab-quotas">
      {#if view}
        <p class="headline" aria-live="polite"><GlobalStatus line={view.summary} /></p>
        {#if view.notice}
          <p class="notice {view.notice.kind}" role="status"><Icon name="warn" size={14} /><span>{view.notice.text}</span></p>
        {/if}
      {/if}

      {#if !view}
        <p class="empty">
          {#if app.loadError}<Icon name="warn" size={14} />{tr(' Zanryo ne répond pas pour l’instant.', ' Zanryo is not responding for now.')}{:else}<Icon name="refresh" size={14} />{tr(' Lecture…', ' Reading…')}{/if}
        </p>
      {:else if lines.length === 0}
        <p class="empty">{tr('Aucune source suivie. Ouvrez Zanryo pour en ajouter une.', 'No source tracked. Open Zanryo to add one.')}</p>
      {:else}
        {#if hero}
          {@const g = hero.row.gauges[0]}
          <section class="hero" class:low={g?.level === 'low'} class:critical={g?.level === 'critical'} aria-label={tr('Quota le plus serré', 'Tightest quota')} title={hero.title}>
            {#if prefs.gauge === 'rings'}
              <div class="hero-ring">
                {@render meter(hero, 64, 6)}
                <span class="center">{@render badge(hero.row.provider, 24)}</span>
              </div>
            {/if}
            <div class="hero-text">
              <div class="hero-who">
                {#if prefs.gauge === 'bars'}{@render badge(hero.row.provider, 22)}{/if}
                <!-- Le logo dit déjà le fournisseur : seul le nom de la source tient dans la largeur de la mini-fenêtre. -->
                <span class="who">{tr('Le plus bas · ', 'Lowest · ')}<strong>{hero.row.label}</strong></span>
              </div>
              <p class="hero-value">
                <span class="big" style:color={hero.ink}>{percent(hero.left!)} %</span>
                <span class="muted">{tr('restant', 'left')}{g ? tr(` sur ${g.window}`, ` on ${g.window}`) : ''}</span>
              </p>
              <span class="muted small">{hero.tone === 'muted' && g ? g.reset : hero.sub}</span>
            </div>
            {#if prefs.gauge === 'bars'}
              <div class="segments" aria-hidden="true">
                {#each Array.from({ length: 10 }, (_, i) => i) as i (i)}
                  <span style:background={i < Math.round(hero.left! / 10) ? hero.fill : 'var(--track)'} style:opacity={i < Math.round(hero.left! / 10) ? hero.alpha : 1}></span>
                {/each}
              </div>
            {/if}
          </section>
        {/if}

        {#if others.length}
          <!-- Zone défilante : le clavier doit pouvoir l'atteindre pour la parcourir. -->
          <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
          <ul class="list" tabindex="0" aria-label={hero ? tr('Autres sources', 'Other sources') : tr('Sources', 'Sources')}>
            {#each others as l (l.row.key)}
              <li class="row" class:off={l.row.health === 'disabled'} title={l.title}>
                {#if prefs.gauge === 'rings'}
                  <span class="mini">
                    {@render meter(l, 36, 3.5)}
                    <span class="center">{@render glyph(l.row.provider, 13)}</span>
                  </span>
                {:else}
                  {@render badge(l.row.provider, 26)}
                {/if}
                <div class="body">
                  <div class="line">
                    <h2>{l.row.label}</h2>
                    <span class="pct" style:color={l.ink}>{l.left === null ? '—' : `${percent(l.left)} %`}</span>
                  </div>
                  <p class="sub {l.tone}">{l.sub}</p>
                  {#if prefs.gauge === 'bars' && l.left !== null}
                    <span
                      class="track"
                      role="img"
                      aria-label={l.left === null ? tr('Sans mesure', 'No reading') : tr(`${percent(l.left)} % restant`, `${percent(l.left)} % left`)}
                    >
                      {#if l.left !== null}<span class="fill" style:width="{l.left}%" style:background={l.fill} style:opacity={l.alpha}></span>{/if}
                    </span>
                  {/if}
                </div>
              </li>
            {/each}
          </ul>
        {/if}
      {/if}
    </div>
  {:else}
    <div id="panel-settings" class="tabpanel settings" role="tabpanel" aria-labelledby="tab-settings">
      <div class="group">
        <div class="setting">
          <Icon name="bell" size={17} />
          <div class="label">
            <span>{tr('Alertes', 'Alerts')}</span>
            <small>{alerts ? tr(`Dès ${percent(alerts.threshold)} % utilisés`, `From ${percent(alerts.threshold)} % used`) : tr('Indisponibles', 'Unavailable')}</small>
          </div>
          <button
            type="button"
            class="switch"
            role="switch"
            aria-checked={!!alerts?.enabled}
            aria-label={tr('Alertes', 'Alerts')}
            disabled={!alerts || alertsBusy}
            onclick={toggleAlerts}
          ><span></span></button>
        </div>
        <div class="setting">
          <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M12 14l4-4" /><path d="M3.34 19a10 10 0 1 1 17.32 0" /></svg>
          <div class="label"><span id="gauge-label">{tr('Jauges', 'Gauges')}</span></div>
          <div class="segmented" role="radiogroup" aria-labelledby="gauge-label">
            {#each styles as s (s.id)}
              <button type="button" role="radio" aria-checked={prefs.gauge === s.id} onclick={() => prefs.setGauge(s.id)}>{s.label}</button>
            {/each}
          </div>
        </div>
        {#if snapshot?.ui.tray_available}
          <div class="setting">
            <Icon name="desktop" size={17} />
            <div class="label">
              <span>{tr('Garder en arrière-plan', 'Keep in background')}</span>
              <small>{keepInTray ? tr('Fermer la fenêtre ne quitte pas Zanryo', 'Closing the window does not quit Zanryo') : tr('Fermer la fenêtre quitte Zanryo', 'Closing the window quits Zanryo')}</small>
            </div>
            <button
              type="button"
              class="switch"
              role="switch"
              aria-checked={keepInTray}
              aria-label={tr('Garder en arrière-plan', 'Keep in background')}
              disabled={!!app.busy['close-to-tray']}
              onclick={toggleKeep}
            ><span></span></button>
          </div>
        {/if}
      </div>
      <div class="pair">
        <button type="button" class="btn" disabled={!canRefresh || isRefreshing()} onclick={refreshAll}>
          <span class:spin={refreshBusy}><Icon name="refresh" size={15} /></span>{refreshBusy ? tr('Actualisation…', 'Refreshing…') : tr('Tout actualiser', 'Refresh all')}
        </button>
        <button type="button" class="btn" onclick={() => backend.showMain('settings')}>
          {tr('Tous les réglages', 'All settings')}<Icon name="chevron" size={14} />
        </button>
      </div>
      {#if lastError}<p class="err" role="alert">{lastError}</p>{/if}
    </div>
  {/if}

  <footer>
    <button class="open" type="button" bind:this={open} onclick={() => backend.showMain()}>
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="4" width="18" height="16" rx="3" /><path d="M3 9h18" /></svg>
      {tr('Ouvrir Zanryo', 'Open Zanryo')}
    </button>
    <button class="quit" type="button" aria-label={tr('Quitter Zanryo', 'Quit Zanryo')} title={tr('Quitter Zanryo : arrête les collectes', 'Quit Zanryo: stops data collection')} onclick={() => backend.quitApp()}>
      <svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3v9" /><path d="M18.36 6.64a9 9 0 1 1-12.73 0" /></svg>
    </button>
  </footer>
</main>

<style>
  /* Windows arrondit la fenêtre et retire son cadre : la page n’a ni bordure ni coin à dessiner. */
  :global(html),
  :global(body) {
    background: var(--rail);
  }
  .pop {
    --track: #26272f;
    --card: #17181e;
    display: flex;
    flex-direction: column;
    width: 100%;
    background: var(--rail);
    animation: in 0.14s ease-out backwards;
  }
  @keyframes in {
    from {
      opacity: 0;
    }
  }
  header {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 12px 12px 10px 14px;
  }
  .grow {
    flex: 1;
  }
  .tabs {
    display: flex;
    padding: 3px;
    border-radius: 10px;
    background: var(--bg);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .tabs button {
    appearance: none;
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 11px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--text-3);
    font: 600 12px/1 var(--font-ui);
    cursor: pointer;
    transition:
      background 0.14s,
      color 0.14s;
  }
  .tabs button:hover {
    color: var(--text);
  }
  .tabs button[aria-selected='true'] {
    background: #2a2b34;
    color: var(--text);
  }
  .tabs button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
  .alert-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--bad);
  }
  .tabpanel {
    display: flex;
    flex-direction: column;
    padding: 0 10px 10px;
    animation: in 0.14s ease-out backwards;
  }
  .headline {
    margin: 0 4px 10px;
    font-size: 12.5px;
  }
  .notice {
    display: flex;
    gap: 8px;
    align-items: center;
    margin: 0 0 10px;
    padding: 8px 10px;
    border-radius: 9px;
    font-size: 12px;
  }
  .notice.warn {
    color: var(--warn);
    background: color-mix(in srgb, var(--warn) 9%, transparent);
  }
  .notice.bad {
    color: var(--bad);
    background: color-mix(in srgb, var(--bad) 10%, transparent);
  }
  .empty {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 18px 6px;
    font-size: 13px;
    color: var(--text-2);
  }

  .badge {
    flex: none;
    display: grid;
    place-items: center;
    border-radius: 7px;
  }
  .initial {
    font: 700 12px/1 var(--font-display);
  }
  .ring {
    display: block;
    transform: rotate(-90deg);
  }
  .center {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
  }

  .hero {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px 14px;
    padding: 13px 14px;
    margin-bottom: 6px;
    border-radius: 11px;
    background: var(--card);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .hero.low {
    background: color-mix(in srgb, var(--warn) 7%, var(--rail));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--warn) 24%, transparent);
  }
  .hero.critical {
    background: color-mix(in srgb, var(--bad) 8%, var(--rail));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--bad) 28%, transparent);
  }
  .hero-ring {
    position: relative;
    flex: none;
    width: 64px;
    height: 64px;
  }
  .hero-text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .hero-who {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .who {
    font-size: 11.5px;
    color: var(--text-3);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .who strong {
    color: var(--text);
    font-weight: 600;
  }
  .hero-value {
    display: flex;
    align-items: baseline;
    gap: 7px;
  }
  .big {
    font: 600 30px/1 var(--font-display);
    letter-spacing: -0.02em;
    font-variant-numeric: tabular-nums;
  }
  .muted {
    color: var(--text-2);
    font-size: 12px;
  }
  .small {
    font-size: 11.5px;
  }
  .segments {
    flex-basis: 100%;
    display: grid;
    grid-template-columns: repeat(10, minmax(0, 1fr));
    gap: 3px;
  }
  .segments span {
    height: 6px;
    border-radius: 2px;
  }

  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 300px;
    overflow-y: auto;
  }
  .list:focus-visible {
    outline-offset: -2px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 11px;
    padding: 9px 4px;
  }
  .row + .row {
    border-top: 1px solid rgba(255, 255, 255, 0.05);
  }
  .row.off {
    opacity: 0.7;
  }
  .mini {
    position: relative;
    flex: none;
    width: 36px;
    height: 36px;
  }
  .body {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .line {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
  }
  h2 {
    font: 600 13px/1.25 var(--font-display);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }
  .pct {
    flex: none;
    font: 600 14px/1 var(--font-display);
    font-variant-numeric: tabular-nums;
  }
  .sub {
    font-size: 11px;
    color: var(--text-3);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sub.warn {
    color: var(--warn);
  }
  .sub.bad {
    color: var(--bad);
  }
  .sub.info {
    color: var(--info);
  }
  .track {
    position: relative;
    height: 4px;
    margin-top: 3px;
    border-radius: 999px;
    background: var(--track);
    overflow: hidden;
  }
  .fill {
    position: absolute;
    inset: 0 auto 0 0;
    border-radius: 999px;
  }

  .settings {
    gap: 8px;
  }
  .group {
    display: flex;
    flex-direction: column;
    padding: 2px 12px;
    border-radius: 11px;
    background: var(--card);
  }
  .setting {
    display: flex;
    align-items: center;
    gap: 11px;
    padding: 11px 0;
    color: var(--text-2);
  }
  .setting + .setting {
    border-top: 1px solid var(--line);
  }
  .setting :global(svg) {
    flex: none;
  }
  .label {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .label span {
    font-size: 13px;
    font-weight: 600;
    color: var(--text);
  }
  .label small {
    font-size: 11px;
    color: var(--text-3);
  }
  .switch {
    appearance: none;
    position: relative;
    flex: none;
    width: 38px;
    height: 22px;
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: var(--line-2);
    cursor: pointer;
    transition: background 0.18s;
  }
  .switch span {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--text);
    transition:
      transform 0.18s var(--ease),
      background 0.18s;
  }
  .switch[aria-checked='true'] {
    background: var(--accent);
  }
  .switch[aria-checked='true'] span {
    transform: translateX(16px);
    background: var(--accent-ink);
  }
  .switch:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .switch:focus-visible,
  .segmented button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .segmented {
    display: flex;
    padding: 3px;
    border-radius: 9px;
    background: var(--bg);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .segmented button {
    appearance: none;
    height: 26px;
    padding: 0 11px;
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--text-3);
    font: 600 12px/1 var(--font-ui);
    cursor: pointer;
  }
  .segmented button[aria-checked='true'] {
    background: #2a2b34;
    color: var(--text);
  }
  .pair {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }
  .pair .btn {
    justify-content: center;
    height: 40px;
    padding: 0 10px;
    font-size: 12.5px;
  }
  .spin :global(svg) {
    animation: spin 0.9s linear infinite;
  }
  .spin {
    display: inline-flex;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .err {
    margin: 0 4px;
    font-size: 11.5px;
    color: var(--bad);
  }

  footer {
    display: flex;
    gap: 8px;
    padding: 10px 12px 12px;
    border-top: 1px solid rgba(255, 255, 255, 0.06);
  }
  footer button {
    appearance: none;
    height: 40px;
    border: 0;
    border-radius: 10px;
    cursor: pointer;
    font: 600 13px/1 var(--font-ui);
    transition:
      background 0.14s,
      color 0.14s;
  }
  .open {
    flex: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    background: var(--accent);
    color: var(--accent-ink);
  }
  .open:hover {
    background: var(--accent-hi);
  }
  .quit {
    flex: none;
    width: 40px;
    display: grid;
    place-items: center;
    background: #1d1e25;
    box-shadow: inset 0 0 0 1px var(--line);
    color: var(--text-2);
  }
  .quit:hover {
    color: var(--bad);
    background: color-mix(in srgb, var(--bad) 10%, #1d1e25);
  }
  footer button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
</style>
