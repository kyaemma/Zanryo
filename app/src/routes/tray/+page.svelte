<script lang="ts">
  import { onMount } from 'svelte';
  import { backend } from '$lib/backend';
  import { app } from '$lib/store.svelte';
  import { percent } from '$lib/format';
  import { providerOf } from '$lib/providers';
  import { trayView } from '$lib/trayModel';
  import Icon from '$lib/ui/Icon.svelte';
  import ProviderMark from '$lib/ui/ProviderMark.svelte';
  import StatusChip from '$lib/ui/StatusChip.svelte';

  /**
   * Mini-fenêtre de la zone de notification. Elle ne collecte rien : elle relit le snapshot du
   * backend natif quand elle devient visible, puis à chaque changement signalé par Rust.
   */
  const view = $derived(app.snapshot ? trayView(app.snapshot, app.now) : null);
  const originNote = { local: 'Cet ordinateur', hub: 'Hub', client: 'Via un Desktop' } as const;

  let root = $state<HTMLElement>();
  let open = $state<HTMLButtonElement>();
  let visible = $state(false);

  // Minuteries seulement pendant que la fenêtre est affichée : masquée, elle ne consomme rien.
  $effect(() => {
    if (!visible) return;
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
</script>

<svelte:window onkeydown={key} oncontextmenu={(e) => e.preventDefault()} />

<main class="pop" bind:this={root} aria-label="Zanryo : sources suivies">
  <header>
    <div class="brand" aria-hidden="true"><span class="sign">残量</span><span class="name">Zanryo</span></div>
    {#if view}
      <p class="headline" aria-live="polite">
        <strong>{view.headline}</strong>
        {#if view.attention.length}<span class="attn">{view.attention.join(' · ')}</span>{:else if view.rows.length}<span class="calm">tout est à jour</span>{/if}
      </p>
    {/if}
  </header>

  {#if view?.notice}
    <p class="notice {view.notice.kind}" role="status"><Icon name="warn" size={14} /><span>{view.notice.text}</span></p>
  {/if}

  {#if !view}
    <p class="empty muted">
      {#if app.loadError}<Icon name="warn" size={14} /> Zanryo ne répond pas pour l’instant.{:else}<Icon name="refresh" size={14} /> Lecture…{/if}
    </p>
  {:else if view.rows.length === 0}
    <p class="empty muted">Aucune source suivie. Ouvrez Zanryo pour en ajouter une.</p>
  {:else}
    <!-- Zone défilante : le clavier doit pouvoir l'atteindre pour la parcourir. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <ul class="list" tabindex="0" aria-label="Sources">
      {#each view.rows as row (row.key)}
        {@const tone = providerOf(row.provider).tone}
        <li class="row" class:off={row.health === 'disabled'}>
          <ProviderMark provider={row.provider} size={28} />
          <div class="body">
            <div class="line">
              <h2 title={row.label}>{row.label}</h2>
              <StatusChip health={row.health} />
            </div>
            <p class="meta">
              <span class="orig"><Icon name={row.origin === 'local' ? 'sources' : 'hub'} size={11} />{originNote[row.origin]}</span>
              {#if row.measured}<span aria-hidden="true">·</span><span>{row.measured}</span>{/if}
            </p>
            {#each row.gauges as g (g.key)}
              <div class="gauge {g.level}" class:stale={g.stale} style:--tone={tone} title={g.title}>
                <span class="win">{g.window}</span>
                <span
                  class="track"
                  role="img"
                  aria-label={g.left === null ? `Fenêtre de ${g.window} : sans mesure` : `Fenêtre de ${g.window} : ${percent(g.left)} % restant${g.stale ? ', données anciennes' : ''}`}
                >
                  {#if g.left !== null}<span class="fill" style:width="{g.left}%"></span>{/if}
                </span>
                <span class="pct" aria-hidden="true">{g.left === null ? '—' : `${percent(g.left)} %`}</span>
              </div>
            {/each}
            {#if row.more > 0}<p class="more">+ {row.more} autre{row.more > 1 ? 's' : ''} fenêtre{row.more > 1 ? 's' : ''} dans l’application</p>{/if}
            {#if row.error && row.health === 'error'}<p class="err">{row.error}</p>{/if}
          </div>
        </li>
      {/each}
    </ul>
  {/if}

  <footer>
    <button class="btn primary grow" type="button" bind:this={open} onclick={() => backend.showMain()}>Ouvrir Zanryo</button>
    <button class="btn quiet" type="button" onclick={() => backend.quitApp()} title="Arrête Zanryo et ses collectes">Quitter Zanryo</button>
  </footer>
</main>

<style>
  .pop {
    display: flex;
    flex-direction: column;
    width: 100%;
    background: var(--bg);
    border: 1px solid var(--line-2);
    animation: in 0.14s ease-out backwards;
  }
  @keyframes in {
    from {
      opacity: 0;
    }
  }
  header {
    padding: 14px 16px 10px;
    display: flex;
    flex-direction: column;
    gap: 5px;
    border-bottom: 1px solid var(--line);
  }
  .brand {
    display: flex;
    align-items: baseline;
    gap: 9px;
  }
  .name {
    font: 600 11px/1 var(--font-display);
    letter-spacing: 0.2em;
    text-transform: uppercase;
  }
  .sign {
    font: 400 10.5px/1 var(--font-kanji);
    letter-spacing: 0.2em;
    color: color-mix(in srgb, var(--accent) 16%, var(--text-3));
  }
  .headline {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 10px;
    font-size: 13px;
  }
  .headline strong {
    font-weight: 600;
  }
  .attn {
    color: var(--warn);
  }
  .calm {
    color: var(--text-3);
  }
  .notice {
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 8px 16px;
    font-size: 12px;
    border-bottom: 1px solid var(--line);
  }
  .notice.warn {
    color: var(--warn);
    background: color-mix(in srgb, var(--warn) 7%, var(--bg));
  }
  .notice.bad {
    color: var(--bad);
    background: color-mix(in srgb, var(--bad) 8%, var(--bg));
  }
  .empty {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 22px 16px;
    font-size: 13px;
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 4px 0;
    max-height: 340px;
    overflow-y: auto;
  }
  .list:focus-visible {
    outline-offset: -2px;
  }
  .row {
    display: flex;
    gap: 12px;
    padding: 11px 16px 12px;
  }
  .row + .row {
    border-top: 1px solid var(--line);
  }
  .row.off {
    opacity: 0.75;
  }
  .row :global(.mark) {
    flex: none;
    margin-top: 1px;
  }
  .body {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  h2 {
    font: 600 13.5px/1.3 var(--font-display);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .line :global(.chip) {
    flex: none;
    font-size: 11px;
    padding: 2px 8px 2px 7px;
  }
  .meta {
    display: flex;
    gap: 6px;
    margin-bottom: 3px;
    font-size: 11.5px;
    color: var(--text-3);
  }
  .orig {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .gauge {
    --fill: var(--tone, var(--text-2));
    display: grid;
    grid-template-columns: 46px 1fr 46px;
    align-items: center;
    gap: 8px;
    font-size: 12px;
  }
  .gauge.low {
    --fill: var(--warn);
  }
  .gauge.critical {
    --fill: var(--bad);
  }
  .gauge.stale {
    --fill: var(--idle);
  }
  .win {
    color: var(--text-2);
  }
  .track {
    position: relative;
    height: 6px;
    border-radius: 2px;
    background: var(--field);
    box-shadow: inset 0 0 0 1px var(--line);
    overflow: hidden;
  }
  .fill {
    position: absolute;
    inset: 1px auto 1px 1px;
    border-radius: 1px;
    background: var(--fill);
    max-width: calc(100% - 2px);
  }
  .stale .fill {
    opacity: 0.55;
  }
  .pct {
    text-align: right;
    font-variant-numeric: tabular-nums;
    font-weight: 600;
    color: var(--text);
  }
  .low .pct {
    color: var(--warn);
  }
  .critical .pct {
    color: var(--bad);
  }
  .stale .pct {
    color: var(--text-2);
  }
  .more,
  .err {
    font-size: 11.5px;
    color: var(--text-3);
  }
  .err {
    color: var(--bad);
  }
  footer {
    display: flex;
    gap: 8px;
    padding: 12px 16px 14px;
    border-top: 1px solid var(--line);
    background: var(--rail);
  }
  footer .btn {
    padding: 9px 14px;
  }
</style>
