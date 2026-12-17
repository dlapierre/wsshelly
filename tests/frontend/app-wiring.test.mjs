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
  const itemStart = appJs.indexOf('function commandItem');
  const idx = appJs.indexOf("li.addEventListener('keydown'", itemStart);
  assert.ok(itemStart > 0 && idx > itemStart, 'gestionnaire keydown de commande introuvable');
  const block = appJs.slice(idx, idx + 700);
  assert.match(block, /event\.key === ' '/);
});

test('plusieurs consoles : onglets indexés par identifiant de connexion et bouton « Nouvelle console »', () => {
  assert.match(appJs, /function nextConnectionId\(\)/);
  assert.match(appJs, /async function connectSession\(session, \{ newConsole = false \} = \{\}\)/);
  assert.match(appJs, /ICONS\.terminal, 'Nouvelle console sur cet hôte', \(event\) => \{ event\.stopPropagation\(\); connectSession\(session, \{ newConsole: true \}\); \}\)/);
  assert.match(appJs, /invoke\('ssh_disconnect', \{ connectionId: id \}\)/);
  assert.match(appJs, /invoke\('ssh_run', \{ connectionId: tab\.id, commandId, execute \}\)/);
  assert.match(appJs, /state\.tabs\.get\(payload\.connectionId\)/);
  assert.doesNotMatch(appJs, /sessionId: id/);
});

test('dossiers dépliables : clic sur un dossier = bascule déplier/replier, plus de filtre dossier', () => {
  assert.match(appJs, /function toggleFolder\(folderId\)/);
  assert.match(appJs, /state\.expandedFolders\.has\(folderId\)/);
  assert.match(appJs, /nameBtn\.addEventListener\('click', \(\) => toggleFolder\(folder\.id\)\)/);
  assert.match(appJs, /state\.rootExpanded = !state\.rootExpanded/);
  assert.match(appJs, /buildLibraryView\(\{/);
  assert.doesNotMatch(appJs, /state\.filter\.folderId/);
});

test("exécution directe désactivée par défaut, menu d'options et glisser-déposer", () => {
  assert.match(appJs, /settings: \{ directExecute: false \}/);
  assert.match(appJs, /state\.settings\.directExecute \? !ctrl : ctrl/);
  assert.match(appJs, /el\('btn-library-menu'\)\.addEventListener/);
  assert.match(appJs, /toggleDirectExecute/);
  assert.match(appJs, /const DRAG_MIME = 'application\/x-wsshelly-command'/);
  assert.match(appJs, /li\.draggable = true/);
  assert.match(appJs, /area\.addEventListener\('drop'/);
  assert.match(appJs, /runCommandById\(commandId, event\.ctrlKey \|\| event\.metaKey\)/);
});

test('capture de la console : bouton câblé et enregistrement via commande Tauri', () => {
  assert.match(appJs, /el\('btn-capture-console'\)\.addEventListener\('click', \(\) => captureActiveConsole\(\)\)/);
  assert.match(appJs, /function renderTerminalCapture\(/);
  assert.match(appJs, /invoke\('save_console_capture', \{ data:/);
  const html = readFileSync(path.join(root, 'src/index.html'), 'utf8');
  assert.match(html, /id="btn-capture-console"/);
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

test("l'annulation de connexion est distinguée du succès Tauri (null)", () => {
  const start = appJs.indexOf('async function connectSession');
  const end = appJs.indexOf('function renderTabs', start);
  assert.ok(start > 0 && end > start);
  const body = appJs.slice(start, end);
  assert.match(body, /if \(result === false\)/);
  assert.doesNotMatch(body, /if \(result === null\)/);
});

test("l'écran d'accueil est au-dessus de la zone des terminaux (les clics atteignent le bouton)", () => {
  const css = readFileSync(path.join(root, 'src/styles.css'), 'utf8');
  const zIndexOf = (selector) => {
    const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    const m = new RegExp(`${escaped}\\s*\\{([^}]*)\\}`).exec(css);
    if (!m) return null;
    const z = /z-index:\s*(-?\d+)/.exec(m[1]);
    return z ? Number(z[1]) : 0;
  };
  const welcome = zIndexOf('.welcome');
  const terminals = zIndexOf('.terminals');
  assert.ok(welcome !== null && terminals !== null, 'règles .welcome et .terminals introuvables');
  assert.ok(welcome > terminals, `z-index .welcome (${welcome}) doit être supérieur à .terminals (${terminals})`);
});
