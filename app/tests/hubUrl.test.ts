// @ts-ignore Node's test runner types are not part of the frontend build.
import { test } from 'node:test';
// @ts-ignore Node's test runner types are not part of the frontend build.
import assert from 'node:assert/strict';
import { isLocalHost, normalizeHubUrl } from '../src/lib/hubUrl';

test('l’adresse du Hub est complétée selon le réseau', () => {
  assert.equal(normalizeHubUrl('192.168.1.104:7007'), 'http://192.168.1.104:7007');
  assert.equal(normalizeHubUrl(' localhost:7007/ '), 'http://localhost:7007');
  assert.equal(normalizeHubUrl('10.0.0.5'), 'http://10.0.0.5');
  assert.equal(normalizeHubUrl('[::1]:7007'), 'http://[::1]:7007');
  assert.equal(normalizeHubUrl('hub.exemple.fr'), 'https://hub.exemple.fr');
  assert.equal(normalizeHubUrl('172.32.0.1'), 'https://172.32.0.1');
  assert.equal(normalizeHubUrl('https://hub.exemple.fr/v1/sources'), 'https://hub.exemple.fr');
  // Le schéma choisi n’est jamais changé, et les identifiants ne sont pas réécrits.
  assert.equal(normalizeHubUrl('http://hub.exemple.fr/'), 'http://hub.exemple.fr');
  assert.equal(normalizeHubUrl('https://moi:secret@hub.exemple.fr'), 'https://moi:secret@hub.exemple.fr');
  assert.equal(normalizeHubUrl(''), '');
});

test('réseau local reconnu', () => {
  for (const host of ['localhost', '127.0.0.1', '192.168.0.1', '172.16.4.2', '169.254.1.1', 'fd12::1', '[::1]']) assert.equal(isLocalHost(host), true, host);
  for (const host of ['hub.exemple.fr', '8.8.8.8', '172.15.0.1', '192.169.0.1']) assert.equal(isLocalHost(host), false, host);
});
