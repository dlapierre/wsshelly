// Contrat statique entre les commandes Tauri (Rust) et les appels invoke (JS).
// Attrape les arguments manquants/renommés sans lancer l'application.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const rust = readFileSync(path.join(root, 'src-tauri/src/lib.rs'), 'utf8');
const appJs = readFileSync(path.join(root, 'src/app.js'), 'utf8');
const libJs = readFileSync(path.join(root, 'src/lib.js'), 'utf8');

const toCamel = (s) => s.replace(/_([a-z])/g, (_, c) => c.toUpperCase());

function parseCommands(source) {
  const commands = new Map();
  const re = /#\[tauri::command\]\s*(?:async\s+)?fn\s+(\w+)\s*\(([\s\S]*?)\)\s*->/g;
  let m;
  while ((m = re.exec(source))) {
    const [, name, rawParams] = m;
    const required = [];
    for (const part of rawParams.split(',')) {
      const pm = /^\s*(\w+)\s*:\s*([\s\S]+?)\s*$/.exec(part);
      if (!pm) continue;
      const [, paramName, type] = pm;
      if (paramName === 'state') continue;
      if (!type.startsWith('Option<')) required.push(toCamel(paramName));
    }
    commands.set(name, required);
  }
  return commands;
}

function parseInvokes(source) {
  const calls = [];
  const re = /invoke\('([a-z_]+)'(?:\s*,\s*\{([^}]*)\})?\)/g;
  let m;
  while ((m = re.exec(source))) {
    const [, name, body] = m;
    const keys = [];
    if (body != null) {
      for (const part of body.split(',')) {
        const trimmed = part.trim();
        if (trimmed) keys.push(trimmed.split(':')[0].trim());
      }
    }
    calls.push({ name, keys });
  }
  return calls;
}

test('chaque invoke fournit les arguments requis par sa commande Tauri', () => {
  const commands = parseCommands(rust);
  assert.ok(commands.size >= 16, `commandes Tauri trouvées : ${commands.size}`);
  const calls = [...parseInvokes(appJs), ...parseInvokes(libJs)];
  assert.ok(calls.length >= 15, `appels invoke trouvés : ${calls.length}`);
  const problems = [];
  for (const call of calls) {
    const required = commands.get(call.name);
    if (!required) {
      problems.push(`commande inconnue : ${call.name}`);
      continue;
    }
    const missing = required.filter((k) => !call.keys.includes(k));
    if (missing.length) problems.push(`${call.name} : manque ${missing.join(', ')}`);
  }
  assert.deepEqual(problems, []);
});

test('toutes les commandes Tauri sont enregistrées dans generate_handler', () => {
  const commands = [...parseCommands(rust).keys()];
  const start = rust.indexOf('generate_handler![');
  const block = rust.slice(start, rust.indexOf('])', start));
  const registered = new Set(block.match(/[a-z_]+/g) ?? []);
  const missing = commands.filter((c) => !registered.has(c));
  assert.deepEqual(missing, []);
});
