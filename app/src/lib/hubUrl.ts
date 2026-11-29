/**
 * Complète l’adresse saisie pour le Hub : sans schéma, `http://` pour localhost ou une IP privée
 * (le risque reste à accepter explicitement), `https://` sinon. Le chemin ou le `/` final sont retirés :
 * seule l’origine du Hub est attendue. Une saisie illisible est rendue telle quelle.
 */
export function normalizeHubUrl(raw: string): string {
  const value = raw.trim();
  if (!value) return '';
  const withScheme = /^[a-z][a-z0-9+.-]*:\/\//i.test(value) ? value : `${isLocalHost(hostOf(value)) ? 'http' : 'https'}://${value}`;
  try {
    const url = new URL(withScheme);
    if (url.protocol !== 'http:' && url.protocol !== 'https:') return value;
    if (url.username || url.password) return value;
    return url.origin;
  } catch {
    return value;
  }
}

function hostOf(value: string): string {
  const rest = value.split(/[/?#]/, 1)[0];
  if (rest.startsWith('[')) return rest.slice(0, rest.indexOf(']') + 1);
  return rest.replace(/:\d+$/, '');
}

/** localhost, boucle locale, IPv4 privée ou locale de lien, IPv6 locale (fc00::/7). */
export function isLocalHost(host: string): boolean {
  const h = host.toLowerCase().replace(/^\[|\]$/g, '');
  if (h === 'localhost' || h.endsWith('.localhost') || h === '::1') return true;
  if (/^f[cd][0-9a-f]{0,2}:/.test(h)) return true;
  const m = h.match(/^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/);
  if (!m) return false;
  const [a, b] = [Number(m[1]), Number(m[2])];
  return a === 10 || a === 127 || (a === 192 && b === 168) || (a === 172 && b >= 16 && b <= 31) || (a === 169 && b === 254);
}
