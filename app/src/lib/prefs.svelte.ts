/**
 * Préférences purement visuelles, gardées dans le stockage local de la WebView.
 * Jamais de secret ici, et le backend n’en sait rien : si le stockage est indisponible, les valeurs
 * par défaut s’appliquent simplement.
 */
export type GaugeStyle = 'bars' | 'rings';
/** Essai visuel : l’identité d’un fournisseur passe par sa barre (`bar`) ou par sa surface (`surface`). */
export type ProviderLook = 'bar' | 'surface';

const GAUGE_KEY = 'zanryo.ui.gauge-style';
const LOOK_KEY = 'zanryo.ui.provider-look';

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
  look = $state<ProviderLook>(read(LOOK_KEY) === 'bar' ? 'bar' : 'surface');

  setGauge(style: GaugeStyle): void {
    this.gauge = style;
    write(GAUGE_KEY, style);
  }

  setLook(look: ProviderLook): void {
    this.look = look;
    write(LOOK_KEY, look);
  }
}

export const prefs = new Prefs();
