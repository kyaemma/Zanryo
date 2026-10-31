<script lang="ts">
  import { app } from '$lib/store.svelte';
  import Icon from '$lib/ui/Icon.svelte';
  import SourceRow from './SourceRow.svelte';

  const snapshot = $derived(app.snapshot!);
  const full = $derived(snapshot.sources.length >= 32);

  let label = $state('Codex');
  let binary = $state('');
  let home = $state('');
  let advanced = $state(false);

  async function add(event: SubmitEvent) {
    event.preventDefault();
    const name = label.trim();
    const ok = await app.saveConfig(
      'add-source',
      (config) =>
        config.sources.push({
          id: crypto.randomUUID(),
          label: name,
          enabled: true,
          binary: binary.trim(),
          codex_home: home.trim() || null,
        }),
      'Source ajoutée. Le planificateur lance la première collecte.',
    );
    if (ok) {
      label = 'Codex';
      binary = '';
      home = '';
      advanced = false;
    }
  }
</script>

<div class="stack page">
  <header class="stack" style="gap: 4px">
    <span class="eyebrow">Sources locales</span>
    <h1>Sur cet ordinateur</h1>
    <p class="muted lede">
      Zanryo lit la session Codex déjà connectée sur cette machine, en lecture seule. La collecte continue quand la fenêtre est
      réduite, et aussi fenêtre masquée dans la zone de notification ; quitter Zanryo l’arrête.
    </p>
  </header>

  {#if snapshot.sources.length === 0}
    <div class="panel flat empty">
      <h3>Aucune source pour l’instant</h3>
      <p class="muted small">Ajoutez votre session Codex ci-dessous : les quotas apparaîtront dans l’aperçu après la première collecte.</p>
    </div>
  {/if}

  {#each snapshot.sources as view (view.source.id)}
    <SourceRow {view} />
  {/each}

  <form class="panel add stack" onsubmit={add}>
    <div class="stack" style="gap: 4px">
      <h2>Ajouter une source Codex</h2>
      <p class="faint small">
        Deux profils du même compte et workspace comptent pour un seul abonnement : le doublon est refusé. Un changement de compte
        demande une nouvelle source.
      </p>
    </div>
    <label class="field">
      <span class="label">Libellé</span>
      <input class="input" bind:value={label} required maxlength="120" placeholder="Codex perso" disabled={snapshot.read_only || full} />
    </label>

    <div>
      <button class="btn quiet small" type="button" aria-expanded={advanced} onclick={() => (advanced = !advanced)}>
        <span class="chev" class:open={advanced}><Icon name="chevron" size={14} /></span>Options avancées
      </button>
    </div>
    {#if advanced}
      <div class="stack adv">
        <label class="field">
          <span class="label">Binaire Codex (facultatif)</span>
          <input class="input mono" bind:value={binary} placeholder="Découverte automatique" spellcheck="false" />
          <span class="hint">Seulement si Zanryo ne trouve pas codex.exe tout seul.</span>
        </label>
        <label class="field">
          <span class="label">CODEX_HOME (facultatif)</span>
          <input class="input mono" bind:value={home} placeholder="Profil de cette machine" spellcheck="false" />
          <span class="hint">Chemin absolu d’un profil déjà authentifié. Zanryo ne peut pas y connecter un compte.</span>
        </label>
      </div>
    {/if}

    <div class="row">
      <button class="btn primary" disabled={snapshot.read_only || full || app.busy['add-source'] || label.trim() === ''}>
        <Icon name="plus" size={15} />Ajouter la source
      </button>
      {#if full}<span class="faint small">32 sources au maximum.</span>{/if}
    </div>
  </form>
</div>

<style>
  .page {
    gap: 22px;
  }
  .lede {
    max-width: 62ch;
  }
  .empty {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .add {
    gap: 18px;
  }
  .adv {
    gap: 14px;
  }
  .chev {
    display: inline-flex;
    transition: transform 0.22s var(--ease);
  }
  .chev.open {
    transform: rotate(90deg);
  }
</style>
