import { backend } from './backend';
import type { RenameTarget } from './labels';
import { app } from './store.svelte';
import { tr } from './i18n.svelte';

class Renamer {
  target = $state<RenameTarget | null>(null);
  open = $state(false);

  start(source: RenameTarget): void {
    this.target = { key: source.key, id: source.id, label: source.label, hubLabel: source.hubLabel, origin: source.origin, provider: source.provider };
    this.open = true;
  }

  /** `null` rétablit le libellé du Hub (sources du Hub uniquement). */
  async save(label: string | null): Promise<boolean> {
    const target = this.target;
    if (!target) return false;
    const isLocal = target.origin === 'local';
    const result = await app.run(`rename:${target.key}`, async () => {
      if (isLocal) {
        if (label === null) throw tr('Une source locale garde toujours un nom.', 'A local source always keeps a name.');
        app.snapshot = await backend.renameSource(target.id, label.trim());
      } else {
        app.snapshot = await backend.setHubAlias(target.id, label === null ? null : label.trim());
      }
    });
    if (result) {
      app.notify(
        isLocal
          ? tr('Source renommée.', 'Source renamed.')
          : label === null
            ? tr('Nom d’origine du Hub rétabli.', 'Hub’s original name restored.')
            : tr('Nom d’affichage enregistré sur cet ordinateur.', 'Display name saved on this computer.'),
      );
    }
    return result !== null;
  }
}

export const renamer = new Renamer();
