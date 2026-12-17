import test from 'node:test';
import assert from 'node:assert/strict';
import { escapeHtml, errorMessage, buildFolderTree, folderOptions, parseTags, decodeBase64ToBytes, encodeBase64, connectFlow } from '../../src/lib.js';

test('escapeHtml neutralizes markup', () => {
  assert.equal(escapeHtml(`<img src=x onerror="alert('x')"> & 'q'`), '&lt;img src=x onerror=&quot;alert(&#39;x&#39;)&quot;&gt; &amp; &#39;q&#39;');
});

test('errorMessage maps codes to french messages', () => {
  assert.equal(errorMessage({ code: 'folder_name_conflict', detail: 'Réseau' }), 'Un dossier « Réseau » existe déjà à cet emplacement');
  assert.equal(errorMessage({ code: 'host_key_mismatch', detail: { expected: 'SHA256:a', got: 'SHA256:b' } }), 'Clé d\'hôte modifiée : attendue SHA256:a, reçue SHA256:b');
  assert.equal(errorMessage({ code: 'validation', detail: 'Le titre est requis' }), 'Le titre est requis');
  assert.equal(errorMessage({ code: 'not_connected' }), 'Session non connectée');
  assert.equal(errorMessage({ code: 'inconnu' }), 'Une erreur est survenue');
});

test('buildFolderTree nests and sorts folders, orphans at root', () => {
  const tree = buildFolderTree([
    { id: 3, name: 'Zeta', parentId: 1 },
    { id: 1, name: 'réseau', parentId: null },
    { id: 2, name: 'Docker', parentId: null },
    { id: 4, name: 'Orphelin', parentId: 99 },
    { id: 5, name: 'DNS', parentId: 1 },
  ]);
  assert.deepEqual(tree.map(n => n.name), ['Docker', 'Orphelin', 'réseau']);
  assert.deepEqual(tree[2].children.map(n => n.name), ['DNS', 'Zeta']);
});

test('folderOptions flattens with depth and excludes a subtree', () => {
  const folders = [
    { id: 1, name: 'A', parentId: null },
    { id: 2, name: 'B', parentId: 1 },
    { id: 3, name: 'C', parentId: 2 },
    { id: 4, name: 'D', parentId: null },
  ];
  assert.deepEqual(folderOptions(folders), [
    { id: 1, label: 'A', depth: 0 }, { id: 2, label: 'B', depth: 1 }, { id: 3, label: 'C', depth: 2 }, { id: 4, label: 'D', depth: 0 },
  ]);
  assert.deepEqual(folderOptions(folders, 2).map(o => o.id), [1, 4]);
});

test('parseTags splits, strips #, lowercases and dedupes', () => {
  assert.deepEqual(parseTags(' #Réseau, docker  réseau  URGENT '), ['réseau', 'docker', 'urgent']);
  assert.deepEqual(parseTags(''), []);
});

test('base64 helpers preserve arbitrary bytes', () => {
  const text = 'héllo ✓';
  assert.deepEqual(Array.from(decodeBase64ToBytes(encodeBase64(text))), Array.from(new TextEncoder().encode(text)));
  assert.deepEqual(Array.from(decodeBase64ToBytes('AP+A')), [0, 255, 128]);
});

test('connectFlow resends typed password after unknown host key acceptance', async () => {
  const calls = [];
  const invoke = async (cmd, args) => {
    calls.push({ cmd, args });
    if (calls.length === 1) throw { code: 'password_required' };
    if (calls.length === 2) throw { code: 'host_key_unknown', detail: { fingerprint: 'SHA256:x', keyType: 'ssh-ed25519' } };
    return 'ok';
  };
  const asked = [];
  const result = await connectFlow({
    session: { id: 7 },
    invoke,
    cols: 100,
    rows: 30,
    askPassword: async (s) => { asked.push(s.id); return { password: 'pw', remember: true }; },
    confirmHostKey: async (detail) => detail.fingerprint === 'SHA256:x',
  });
  assert.equal(result, true);
  assert.deepEqual(asked, [7]);
  assert.deepEqual(calls.map(c => c.args), [
    { sessionId: 7, acceptHostKey: false, password: null, rememberPassword: true, cols: 100, rows: 30 },
    { sessionId: 7, acceptHostKey: false, password: 'pw', rememberPassword: true, cols: 100, rows: 30 },
    { sessionId: 7, acceptHostKey: true, password: 'pw', rememberPassword: true, cols: 100, rows: 30 },
  ]);
});

test('connectFlow with stored password never asks for one', async () => {
  const calls = [];
  const invoke = async (cmd, args) => {
    calls.push(args);
    if (calls.length === 1) throw { code: 'host_key_unknown', detail: { fingerprint: 'SHA256:x', keyType: 'ssh-ed25519' } };
    return 'ok';
  };
  const result = await connectFlow({ session: { id: 1 }, invoke, cols: 80, rows: 24, askPassword: async () => { throw new Error('ne doit pas être appelé'); }, confirmHostKey: async () => true });
  assert.equal(result, true);
  assert.deepEqual(calls, [
    { sessionId: 1, acceptHostKey: false, password: null, rememberPassword: true, cols: 80, rows: 24 },
    { sessionId: 1, acceptHostKey: true, password: null, rememberPassword: true, cols: 80, rows: 24 },
  ]);
});

test('connectFlow returns false on cancel and throws on mismatch', async () => {
  let confirmCalled = false;
  const cancelled = await connectFlow({
    session: { id: 1 },
    cols: 80,
    rows: 24,
    invoke: async () => { throw { code: 'password_required' }; },
    askPassword: async () => null,
    confirmHostKey: async () => { confirmCalled = true; return true; },
  });
  assert.equal(cancelled, false);
  assert.equal(confirmCalled, false);
  await assert.rejects(
    connectFlow({
      session: { id: 1 },
      cols: 80,
      rows: 24,
      invoke: async () => { throw { code: 'host_key_mismatch', detail: { expected: 'a', got: 'b' } }; },
      askPassword: async () => null,
      confirmHostKey: async () => { confirmCalled = true; return true; },
    }),
    (e) => e.code === 'host_key_mismatch',
  );
  assert.equal(confirmCalled, false);
});

test('connectFlow treats a null invoke result (Tauri unit success) as success', async () => {
  const result = await connectFlow({
    session: { id: 1 },
    cols: 80,
    rows: 24,
    invoke: async () => null,
    askPassword: async () => { throw new Error('ne doit pas être appelé'); },
    confirmHostKey: async () => true,
  });
  assert.equal(result, true);
});
