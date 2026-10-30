import type { HubCodexSourceDetail } from './backend';

/** Seule une réponse valide de la route de détail confirme la capacité d'autorisation. */
export async function supportedCodexSources(
  sources: ReadonlyArray<{ id: string; provider: string; origin: string }>,
  lookup: (id: string) => Promise<HubCodexSourceDetail>,
): Promise<string[]> {
  const results = await Promise.all(sources.map(async (source) => {
    if (source.origin !== 'hub' || source.provider !== 'codex') return null;
    try {
      const detail = await lookup(source.id);
      return detail.id === source.id && detail.provider === 'codex' && detail.origin === 'hub' ? source.id : null;
    } catch {
      return null;
    }
  }));
  return results.filter((id): id is string => id !== null);
}
