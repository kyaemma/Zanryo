/**
 * Préférences purement visuelles, gardées dans le stockage local de la WebView.
 * Jamais de secret ici, et le backend n’en sait rien : si le stockage est indisponible, les valeurs
 * par défaut s’appliquent simplement.
 */
export type GaugeStyle = 'bars' | 'rings';

const GAUGE_KEY = 'zanryo.ui.gauge-style';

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

  setGauge(style: GaugeStyle): void {
    this.gauge = style;
    write(GAUGE_KEY, style);
  }
}

export const prefs = new Prefs();
