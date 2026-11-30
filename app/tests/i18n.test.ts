// @ts-ignore Node test types are intentionally outside the frontend build.
import { test } from 'node:test';
// @ts-ignore
import assert from 'node:assert/strict';
// @ts-ignore Bun build types are intentionally outside the frontend build.
import { build, Transpiler } from 'bun';
// @ts-ignore
import { mkdtemp, readFile, writeFile, unlink, rmdir } from 'node:fs/promises';
// @ts-ignore
import { fileURLToPath, pathToFileURL } from 'node:url';
// @ts-ignore
import { tmpdir } from 'node:os';
// @ts-ignore
import { join } from 'node:path';
import { compileModule } from 'svelte/compiler';

test('compiled Svelte runes update language and retain Complete cards across local edits', async () => {
  const result = await build({
    entrypoints: [fileURLToPath(new URL('./fixtures/i18n.svelte.ts', import.meta.url))],
    target: 'bun',
    format: 'esm',
    conditions: ['browser'],
    plugins: [{
      name: 'compile-test-runes',
      setup(builder: any) {
        builder.onLoad({ filter: /\.svelte\.ts$/ }, async ({ path }: { path: string }) => {
          const source = new Transpiler({ loader: 'ts' }).transformSync(await readFile(path, 'utf8'));
          return { contents: compileModule(source, { filename: path, generate: 'client' }).js.code, loader: 'js' };
        });
      },
    }],
  });
  assert.equal(result.success, true, String(result.logs));
  const keys = ['localStorage', 'navigator', 'addEventListener'] as const;
  const saved = keys.map((key) => Object.getOwnPropertyDescriptor(globalThis, key));
  const stored = new Map([['zanryo.ui.locale', 'invalid']]);
  const listeners: ((event: { key: string | null }) => void)[] = [];
  const directory = await mkdtemp(join(tmpdir(), 'zanryo-i18n-'));
  const bundle = join(directory, 'fixture.mjs');
  try {
    Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: {
      getItem: (key: string) => stored.get(key) ?? null,
      setItem: (key: string, value: string) => stored.set(key, value),
      removeItem: (key: string) => stored.delete(key),
    } });
    Object.defineProperty(globalThis, 'navigator', { configurable: true, value: { language: 'fr-CA' } });
    Object.defineProperty(globalThis, 'addEventListener', { configurable: true, value: (kind: string, listener: (event: { key: string | null }) => void) => {
      if (kind === 'storage') listeners.push(listener);
    } });
    await writeFile(bundle, await result.outputs[0].text());
    const fixture = await import(pathToFileURL(bundle).href);
    fixture.verify();
    assert.equal(stored.has('zanryo.ui.locale'), false);
    Object.defineProperty(globalThis, 'navigator', { configurable: true, value: { language: 'en-GB' } });
    fixture.verifySystemEnglish();
    stored.set('zanryo.ui.locale', 'fr');
    assert.equal(listeners.length, 1);
    listeners[0]({ key: 'zanryo.ui.locale' });
    fixture.verifyStorageEvent();
    await fixture.verifyFlowErrors();
    await fixture.verifyFlowContext();
    for (const choice of ['en', 'fr']) {
      stored.set('zanryo.ui.locale', choice);
      const persistedBundle = join(directory, `persisted-${choice}.mjs`);
      await writeFile(persistedBundle, await result.outputs[0].text());
      try {
        const persisted = await import(pathToFileURL(persistedBundle).href);
        persisted.verifyStored(choice);
      } finally {
        await unlink(persistedBundle);
      }
    }
    Object.defineProperty(globalThis, 'localStorage', { configurable: true, get() { throw new Error('storage unavailable'); } });
    fixture.verifySystemEnglish();
  } finally {
    keys.forEach((key, i) => {
      if (saved[i]) Object.defineProperty(globalThis, key, saved[i]!);
      else Reflect.deleteProperty(globalThis, key);
    });
    await unlink(bundle);
    await rmdir(directory);
  }
});
