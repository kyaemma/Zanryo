// Reproducible static assets. No renderer, Node or real quota is shipped with Desktop.
import { writeFile } from 'node:fs/promises';
import { createRenderer } from './engine.js';
const render = await createRenderer({ strictGlyphs: true });
for (const [id, used] of [['threshold', 85], ['exhausted', 100]] as const) {
  const { png } = await render('accord', { id: `desktop-${id}`, provider: 'Codex', source: 'Compte démo', window: '5 h', used, threshold: 80, reset: null });
  await writeFile(new URL(`../../app/src/lib/assets/accord-${id}.png`, import.meta.url), png);
}
