import { backend } from './backend';
import { app } from './store.svelte';
import { tr } from './i18n.svelte';

/**
 * Portée des actualisations, par construction :
 * - sources locales : une vraie collecte (lecture de la session Codex déjà ouverte) ;
 * - Hub : relecture HTTP des données que le Hub a déjà collectées. Aucune route ne permet de
 *   forcer Claude ou Codex à interroger le fournisseur côté serveur.
 */

/** Une collecte déjà lancée par le planificateur satisfait la demande : ce n’est pas un échec. */
const alreadyRunning = (e: unknown) => typeof e === 'string' && e.includes('déjà en cours');

/**
 * Collecte les sources demandées en parallèle (verrou par source côté Rust), relit ensuite le snapshot
 * et signale chaque source dont la lecture a échoué. Retourne `true` si tout a réussi.
 */
export async function collectLocal(ids: string[]): Promise<boolean> {
  if (ids.length === 0) return true;
  const settled = await Promise.allSettled(ids.map((id) => backend.refresh(id)));
  await app.reload();
  const views = app.snapshot?.sources ?? [];
  let ok = true;
  settled.forEach((result, index) => {
    const label = views.find((v) => v.source.id === ids[index])?.source.label ?? tr('Source locale', 'Local source');
    if (result.status === 'rejected') {
      if (alreadyRunning(result.reason)) return;
      ok = false;
      const reason = typeof result.reason === 'string' ? result.reason : tr('collecte impossible.', 'collection failed.');
      app.fail(tr(`${label} : ${reason}`, `${label}: ${reason}`));
      return;
    }
    // `refresh` aboutit même quand la lecture échoue : l’échec est porté par la source.
    const error = result.value.sources.find((v) => v.source.id === ids[index])?.error;
    if (error) {
      ok = false;
      app.fail(tr(`${label} : ${error}`, `${label}: ${error}`));
    }
  });
  return ok;
}

/** Sources locales collectables maintenant : actives, pas déjà en cours, stockage inscriptible. */
export function collectableIds(): string[] {
  const snapshot = app.snapshot;
  if (!snapshot || snapshot.read_only) return [];
  return snapshot.sources.filter((v) => v.source.enabled && !v.collecting).map((v) => v.source.id);
}

export const refreshing = {
  local: 'refresh-local',
  hub: 'hub-test',
  all: 'refresh-all',
} as const;

export const isRefreshing = () => Object.values(refreshing).some((key) => app.busy[key]) || !!app.snapshot?.hub_busy;

/** Lance une action d’actualisation exclusive : jamais deux relances concurrentes. */
async function exclusive(key: string, work: () => Promise<boolean>): Promise<void> {
  if (isRefreshing()) return;
  const outcome = await app.run(key, work);
  app.flashResult(key, outcome?.value === true ? 'ok' : 'bad');
}

export const refreshLocal = () => exclusive(refreshing.local, () => collectLocal(collectableIds()));

export const rereadHub = () =>
  exclusive(refreshing.hub, async () => {
    app.snapshot = await backend.testHub();
    return true;
  });

/** Local + Hub : la collecte locale d’abord (elle alimente la file de synchronisation), puis la relecture. */
export const refreshAll = () =>
  exclusive(refreshing.all, async () => {
    const localOk = await collectLocal(collectableIds());
    let hubOk = true;
    if (app.snapshot?.config.hub.enabled && app.snapshot.has_hub_key) {
      try {
        app.snapshot = await backend.testHub();
      } catch (e) {
        hubOk = false;
        app.fail(typeof e === 'string' ? e : tr('Lecture du Hub impossible.', 'Could not read the Hub.'));
        void app.reload();
      }
    }
    return localOk && hubOk;
  });
