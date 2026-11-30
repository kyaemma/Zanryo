/**
 * Langue de l’interface. Chaque texte visible s’écrit `tr('français', 'English')` à l’endroit où il
 * s’affiche : pas de clés à tenir à jour ailleurs, et le français reste lisible dans le code.
 *
 * `tr` lit `i18n.locale`, un état réactif : appelé dans un gabarit ou un `$derived`, le texte change
 * dès que la langue change. Une constante calculée une seule fois au chargement d’un module ne
 * suivrait pas : écrire une fonction (`label()`) plutôt qu’une valeur.
 */
export type Locale = 'fr' | 'en';
export type LocaleChoice = 'auto' | Locale;

const KEY = 'zanryo.ui.locale';

function readChoice(): LocaleChoice {
  try {
    const v = localStorage.getItem(KEY);
    return v === 'fr' || v === 'en' ? v : 'auto';
  } catch {
    return 'auto';
  }
}

/** Langue du système : français si elle commence par « fr », anglais sinon. */
function systemLocale(): Locale {
  try {
    return (navigator.language || 'fr').toLowerCase().startsWith('fr') ? 'fr' : 'en';
  } catch {
    return 'fr';
  }
}

class I18n {
  choice = $state<LocaleChoice>(readChoice());
  locale = $derived<Locale>(this.choice === 'auto' ? systemLocale() : this.choice);
  /** Étiquette BCP 47 pour `Intl` et `toLocaleString`. */
  intl = $derived(this.locale === 'fr' ? 'fr-FR' : 'en-US');

  set(choice: LocaleChoice): void {
    this.choice = choice;
    try {
      if (choice === 'auto') localStorage.removeItem(KEY);
      else localStorage.setItem(KEY, choice);
    } catch {
      /* choix non conservé, sans conséquence */
    }
  }

  constructor() {
    // La fenêtre principale et la mini-fenêtre partagent ce choix.
    try {
      addEventListener('storage', (event) => {
        if (event.key === KEY) this.choice = readChoice();
      });
    } catch {
      /* hors navigateur */
    }
  }
}

export const i18n = new I18n();

/** Texte dans la langue courante. */
export function tr(fr: string, en: string): string {
  return i18n.locale === 'en' ? en : fr;
}
