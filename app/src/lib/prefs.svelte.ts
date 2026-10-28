/**
 * Préférences purement visuelles, gardées dans le stockage local de la WebView.
 * Jamais de secret ici, et le backend n’en sait rien : si le stockage est indisponible, les valeurs
 * par défaut s’appliquent simplement.
 */
export type GaugeStyle = 'bars' | 'rings';

const GAUGE_KEY = 'zanryo.ui.gauge-style';

function readGauge(): GaugeStyle {
  try {
    return localStorage.getItem(GAUGE_KEY) === 'rings' ? 'rings' : 'bars';
  } catch {
    return 'bars';
  }
}

class Prefs {
  gauge = $state<GaugeStyle>(readGauge());

  setGauge(style: GaugeStyle): void {
    this.gauge = style;
    try {
      localStorage.setItem(GAUGE_KEY, style);
    } catch {
      /* préférence non conservée, sans conséquence */
    }
  }
}

export const prefs = new Prefs();
