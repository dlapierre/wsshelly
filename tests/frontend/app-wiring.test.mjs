// Tests de câblage statique de src/app.js : la logique DOM n'a pas de harnais
// ici, ces assertions servent de garde-fous sur les points corrigés en revue.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const appJs = readFileSync(path.join(root, 'src/app.js'), 'utf8');

test('les gestionnaires keydown des lignes ignorent les événements des boutons enfants', () => {
  const guards = appJs.match(/if \(event\.target !== event\.currentTarget\) return;/g) ?? [];
  assert.ok(guards.length >= 2, `garde event.target !== event.currentTarget attendue dans les deux gestionnaires keydown (trouvée ${guards.length} fois)`);
});

test("la touche Espace déclenche aussi l'action d'une commande ciblée au clavier", () => {
  const listStart = appJs.indexOf('function renderCommandList');
  const idx = appJs.indexOf("li.addEventListener('keydown'", listStart);
  assert.ok(listStart > 0 && idx > listStart, 'gestionnaire keydown de commande introuvable');
  const block = appJs.slice(idx, idx + 700);
  assert.match(block, /event\.key === ' '/);
});

test('connectSession transmet la taille réelle du terminal et resynchronise après connexion', () => {
  const start = appJs.indexOf('async function connectSession');
  const end = appJs.indexOf('function renderTabs', start);
  assert.ok(start > 0 && end > start);
  const body = appJs.slice(start, end);
  assert.match(body, /await new Promise\(\(resolve\) => requestAnimationFrame/);
  assert.match(body, /cols:\s*term\.cols,\s*\n?\s*rows:\s*term\.rows/);
  assert.match(body, /tab\.status = 'connected';[\s\S]{0,300}fit\.fit\(\)[\s\S]{0,300}ssh_resize/);
});

test("la duplication de session est câblée dans l'interface", () => {
  assert.match(appJs, /invoke\('duplicate_session'/);
});
