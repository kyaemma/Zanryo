/**
 * Préférences purement visuelles, gardées dans le stockage local de la WebView.
 * Jamais de secret ici, et le backend n’en sait rien : si le stockage est indisponible, les valeurs
 * par défaut s’appliquent simplement.
 */
export type GaugeStyle = 'bars' | 'rings';

const GAUGE_KEY = 'zanryo.ui.gauge-style';
const HIDDEN_KEY = 'zanryo.ui.hidden-windows';
const OTHERS_KEY = 'zanryo.ui.other-desktops';

function readHidden(raw: string | null): string[] {
  try {
    const list: unknown = JSON.parse(raw ?? '[]');
    return Array.isArray(list) ? list.filter((v): v is string => typeof v === 'string') : [];
  } catch {
    return [];
  }
}

function read(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function write(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    /* préférence non conservée, sans conséquence */
  }
}

class Prefs {
  gauge = $state<GaugeStyle>(read(GAUGE_KEY) === 'rings' ? 'rings' : 'bars');

  /** Fenêtres masquées à l’affichage (voir `visibility.ts`). */
  hidden = $state<string[]>(readHidden(read(HIDDEN_KEY)));
  hiddenSet = $derived(new Set(this.hidden));

  /** Relevés envoyés au Hub par d’autres ordinateurs : masqués tant qu’on ne les demande pas. */
  otherDesktops = $state(read(OTHERS_KEY) === '1');

  setOtherDesktops(shown: boolean): void {
    this.otherDesktops = shown;
    write(OTHERS_KEY, shown ? '1' : '0');
  }

  setGauge(style: GaugeStyle): void {
    this.gauge = style;
    write(GAUGE_KEY, style);
  }

  setWindowShown(id: string, shown: boolean): void {
    const rest = this.hidden.filter((h) => h !== id);
    this.hidden = shown ? rest : [...rest, id];
    write(HIDDEN_KEY, JSON.stringify(this.hidden));
  }

  /** Réaffiche toutes les fenêtres d’une source. */
  showAllWindows(sourceKey: string): void {
    this.hidden = this.hidden.filter((h) => !h.startsWith(`${sourceKey}|`));
    write(HIDDEN_KEY, JSON.stringify(this.hidden));
  }

  constructor() {
    // La fenêtre principale et la zone de notification partagent ce stockage : un choix fait
    // dans l’une s’applique tout de suite dans l’autre.
    try {
      addEventListener('storage', (event) => {
        if (event.key === GAUGE_KEY) this.gauge = event.newValue === 'rings' ? 'rings' : 'bars';
        if (event.key === HIDDEN_KEY) this.hidden = readHidden(event.newValue);
        if (event.key === OTHERS_KEY) this.otherDesktops = event.newValue === '1';
      });
    } catch {
      /* hors navigateur : pas de synchronisation, sans conséquence */
    }
  }
}

export const prefs = new Prefs();
