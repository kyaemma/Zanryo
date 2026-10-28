import type { Snapshot } from './backend';

/**
 * Première configuration. L’état est décidé une seule fois, à la première lecture du snapshot :
 * sans source locale ni adresse de Hub, et si le parcours n’a jamais été terminé, il remplace toute
 * l’interface. Ensuite il ne se rouvre plus tout seul : ajouter une source pendant le parcours ne le
 * ferme pas, et un Hub injoignable ou une configuration vidée plus tard ne le relancent pas.
 *
 * Seul « parcours terminé » est mémorisé, dans le stockage local de la WebView : rien de secret,
 * et le backend n’en sait rien. Si le stockage est indisponible, la configuration elle-même suffit :
 * dès qu’elle n’est plus vide, le parcours n’est plus proposé.
 */
const KEY = 'zanryo.ui.onboarded';

function seen(): boolean {
  try {
    return localStorage.getItem(KEY) === '1';
  } catch {
    return false;
  }
}

function remember(): void {
  try {
    localStorage.setItem(KEY, '1');
  } catch {
    /* sans conséquence : la configuration non vide évite déjà de le rejouer */
  }
}

class Onboarding {
  active = $state(false);
  #decided = false;

  decide(snapshot: Snapshot): void {
    if (this.#decided) return;
    this.#decided = true;
    const empty = snapshot.config.sources.length === 0 && snapshot.config.hub.url === '';
    // Stockage en lecture seule : rien ne pourrait être enregistré, on laisse l’interface expliquer.
    if (empty && !seen() && !snapshot.read_only) this.active = true;
    else remember();
  }

  finish(): void {
    this.active = false;
    remember();
  }
}

export const onboarding = new Onboarding();
