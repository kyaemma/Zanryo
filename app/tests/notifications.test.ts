// @ts-ignore Node's test runner types are not part of the frontend build.
import { test } from 'node:test';
// @ts-ignore Node's test runner types are not part of the frontend build.
import assert from 'node:assert/strict';
import { validDiscord, validTelegram, waitSeconds, resultLabel } from '../src/lib/notifications';

test('destination validation rejects URL tricks, control characters and zero chat IDs', () => {
  const webhook = 'https://discord.com/api/webhooks/123/FAKE_TOKEN';
  assert.equal(validDiscord(webhook), true);
  for (const bad of [webhook + '\n', webhook + '?wait=true', webhook + '#x', webhook.replace('/123/', '/%31/'), webhook.replace('discord.com', 'discord.com:443'), webhook.replace('discord.com', 'evil.test')]) assert.equal(validDiscord(bad), false);
  assert.equal(validTelegram('123:FAKE_TOKEN', '-100123'), true);
  assert.equal(validTelegram('123:FAKE_TOKEN', '@canal_1'), true);
  for (const chat of ['0', '-000', '+12', '@', '1\n', '１２', 'x/y', '9'.repeat(21)]) assert.equal(validTelegram('123:FAKE_TOKEN', chat), false);
  assert.equal(validTelegram('123:FAKE_TOKEN\n', '1'), false);
});
test('the longest server or persistent cooldown wins, rounded upward', () => {
  const now = Date.parse('2026-10-31T12:00:00Z');
  assert.equal(waitSeconds(null, 0, now), 0);
  assert.equal(waitSeconds({ next_test_at: 'invalid', cooldown_until: null }, now + 1, now), 1);
  assert.equal(waitSeconds({ next_test_at: new Date(now + 60_000).toISOString(), cooldown_until: new Date(now + 125_200).toISOString() }, now + 10_000, now), 126);
  assert.equal(waitSeconds({ next_test_at: new Date(now - 1).toISOString(), cooldown_until: null }, 0, now), 0);
});
test('acceptance and delivery uncertainty remain visibly distinct', () => {
  assert.equal(resultLabel({ status: 'sent', message: '', retry_after: null }), 'Envoi accepté');
  assert.equal(resultLabel({ status: 'failed', message: '', retry_after: null }), 'Envoi non confirmé');
  assert.equal(resultLabel({ status: 'unavailable', message: '', retry_after: null }), 'Test indisponible');
});
