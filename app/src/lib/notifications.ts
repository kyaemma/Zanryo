import type { Delivery, NotificationDestination } from './backend';
import { tr } from './i18n.svelte';

/** Mirrors the native validation for immediate feedback. Rust remains authoritative. */
export const validDiscord = (value: string): boolean => !/\s/.test(value) && /^https:\/\/discord\.com\/api\/webhooks\/[0-9]{1,32}\/[A-Za-z0-9_-]{1,256}$/.test(value) && value.length <= 2048;
export const validTelegram = (token: string, chat: string): boolean => {
  if (/\s/.test(token + chat) || token.length > 256 || !/^[0-9]{1,32}:[A-Za-z0-9_-]{1,256}$/.test(token)) return false;
  return /^@[A-Za-z0-9_]{1,64}$/.test(chat) || (/^-?[0-9]{1,20}$/.test(chat) && /[1-9]/.test(chat));
};
export function waitSeconds(destination: Pick<NotificationDestination, 'next_test_at' | 'cooldown_until'> | null, until: number, now: number): number {
  const dates = [destination?.next_test_at, destination?.cooldown_until].map((s) => s ? Date.parse(s) : 0).filter(Number.isFinite);
  return Math.max(0, Math.ceil((Math.max(until, ...dates) - now) / 1000));
}
export function resultLabel(result: Delivery): string {
  return ({
    sent: tr('Envoi accepté', 'Delivery accepted'),
    failed: tr('Envoi non confirmé', 'Delivery not confirmed'),
    rate_limited: tr('En attente', 'Waiting'),
    unavailable: tr('Test indisponible', 'Test unavailable'),
    not_configured: tr('Destination absente', 'No destination'),
  })[result.status];
}
