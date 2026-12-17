import test from 'node:test';
import assert from 'node:assert/strict';
import { escapeHtml, errorMessage, buildFolderTree, folderOptions, parseTags, decodeBase64ToBytes, encodeBase64, connectFlow, visibleFolderIds, buildLibraryView, colorToCss } from '../../src/lib.js';

test('escapeHtml neutralizes markup', () => {
  assert.equal(escapeHtml(`<img src=x onerror="alert('x')"> & 'q'`), '&lt;img src=x onerror=&quot;alert(&#39;x&#39;)&quot;&gt; &amp; &#39;q&#39;');
});

test('errorMessage maps codes to french messages', () => {
  assert.equal(errorMessage({ code: 'folder_name_conflict', detail: 'Réseau' }), 'Un dossier « Réseau » existe déjà à cet emplacement');
  assert.equal(errorMessage({ code: 'host_key_mismatch', detail: { expected: 'SHA256:a', got: 'SHA256:b' } }), 'Clé d\'hôte modifiée : attendue SHA256:a, reçue SHA256:b');
  assert.equal(errorMessage({ code: 'validation', detail: 'Le titre est requis' }), 'Le titre est requis');
  assert.equal(errorMessage({ code: 'not_connected' }), 'Session non connectée');
  assert.equal(errorMessage({ code: 'capture', detail: 'disque plein' }), 'Enregistrement de la capture impossible : disque plein');
  assert.equal(errorMessage({ code: 'inconnu' }), 'Une erreur est survenue');
});

test('colorToCss maps xterm default, palette 16/256 and RGB colors', () => {
  const theme = { foreground: '#E8EAED', background: '#0E1013', red: '#F87171', brightGreen: '#86EFC4' };
  assert.equal(colorToCss({ isDefault: true, isRgb: false, value: 0 }, theme, '#fallback'), '#fallback');
  assert.equal(colorToCss({ isDefault: false, isRgb: false, value: 1 }, theme, '#fallback'), '#F87171');
  assert.equal(colorToCss({ isDefault: false, isRgb: false, value: 10 }, theme, '#fallback'), '#86EFC4');
  assert.equal(colorToCss({ isDefault: false, isRgb: false, value: 196 }, theme, '#fallback'), '#ff0000');
  assert.equal(colorToCss({ isDefault: false, isRgb: false, value: 232 }, theme, '#fallback'), '#080808');
  assert.equal(colorToCss({ isDefault: false, isRgb: false, value: 15 }, theme, '#fallback'), '#fallback');
  assert.equal(colorToCss({ isDefault: false, isRgb: true, value: 0x1a2b3c }, theme, '#fallback'), '#1a2b3c');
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
    connectionId: 'c1',
    cols: 100,
    rows: 30,
    askPassword: async (s) => { asked.push(s.id); return { password: 'pw', remember: true }; },
    confirmHostKey: async (detail) => detail.fingerprint === 'SHA256:x',
  });
  assert.equal(result, true);
  assert.deepEqual(asked, [7]);
  assert.deepEqual(calls.map(c => c.args), [
    { connectionId: 'c1', sessionId: 7, acceptHostKey: false, password: null, rememberPassword: true, cols: 100, rows: 30 },
    { connectionId: 'c1', sessionId: 7, acceptHostKey: false, password: 'pw', rememberPassword: true, cols: 100, rows: 30 },
    { connectionId: 'c1', sessionId: 7, acceptHostKey: true, password: 'pw', rememberPassword: true, cols: 100, rows: 30 },
  ]);
});

test('connectFlow with stored password never asks for one', async () => {
  const calls = [];
  const invoke = async (cmd, args) => {
    calls.push(args);
    if (calls.length === 1) throw { code: 'host_key_unknown', detail: { fingerprint: 'SHA256:x', keyType: 'ssh-ed25519' } };
    return 'ok';
  };
  const result = await connectFlow({ session: { id: 1 }, invoke, connectionId: 'c1', cols: 80, rows: 24, askPassword: async () => { throw new Error('ne doit pas être appelé'); }, confirmHostKey: async () => true });
  assert.equal(result, true);
  assert.deepEqual(calls, [
    { connectionId: 'c1', sessionId: 1, acceptHostKey: false, password: null, rememberPassword: true, cols: 80, rows: 24 },
    { connectionId: 'c1', sessionId: 1, acceptHostKey: true, password: null, rememberPassword: true, cols: 80, rows: 24 },
  ]);
});

test('connectFlow returns false on cancel and throws on mismatch', async () => {
  let confirmCalled = false;
  const cancelled = await connectFlow({
    session: { id: 1 },
    connectionId: 'c1',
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
      connectionId: 'c1',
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
    connectionId: 'c1',
    cols: 80,
    rows: 24,
    invoke: async () => null,
    askPassword: async () => { throw new Error('ne doit pas être appelé'); },
    confirmHostKey: async () => true,
  });
  assert.equal(result, true);
});

const LIB_FOLDERS = [
  { id: 1, name: 'Réseau', parentId: null },
  { id: 2, name: 'DNS', parentId: 1 },
  { id: 3, name: 'Docker', parentId: null },
];
const LIB_COMMANDS = [
  { id: 10, title: 'Racine', folderId: null },
  { id: 11, title: 'ip a', folderId: 1 },
  { id: 12, title: 'dig', folderId: 2 },
  { id: 13, title: 'docker ps', folderId: 3 },
];
const summarize = (items) => items.map((i) => (
  i.type === 'command' ? `cmd:${i.command.title}@${i.depth}`
    : i.type === 'folder' ? `folder:${i.folder.name}@${i.depth}${i.expanded ? '+' : '-'}${i.hasChildren ? '*' : ''}`
      : `root${i.expanded ? '+' : '-'}`
));

test('visibleFolderIds returns folders and ancestors holding matching commands', () => {
  assert.deepEqual([...visibleFolderIds(LIB_FOLDERS, [LIB_COMMANDS[2]])].sort(), [1, 2]);
  assert.deepEqual([...visibleFolderIds(LIB_FOLDERS, [LIB_COMMANDS[0]])], []);
});

test('buildLibraryView: dossiers repliés par défaut, commandes sans dossier à la racine', () => {
  const items = buildLibraryView({ folders: LIB_FOLDERS, commands: LIB_COMMANDS, expandedFolders: new Set(), rootExpanded: true });
  assert.deepEqual(summarize(items), [
    'root+', 'cmd:Racine@0', 'folder:Docker@0-', 'folder:Réseau@0-*',
  ]);
});

test('buildLibraryView: déplier un dossier montre ses commandes puis ses sous-dossiers', () => {
  const items = buildLibraryView({ folders: LIB_FOLDERS, commands: LIB_COMMANDS, expandedFolders: new Set([1]), rootExpanded: true });
  assert.deepEqual(summarize(items), [
    'root+', 'cmd:Racine@0', 'folder:Docker@0-', 'folder:Réseau@0+*', 'cmd:ip a@1', 'folder:DNS@1-',
  ]);
  const deeper = buildLibraryView({ folders: LIB_FOLDERS, commands: LIB_COMMANDS, expandedFolders: new Set([1, 2]), rootExpanded: true });
  assert.deepEqual(summarize(deeper), [
    'root+', 'cmd:Racine@0', 'folder:Docker@0-', 'folder:Réseau@0+*', 'cmd:ip a@1', 'folder:DNS@1+', 'cmd:dig@2',
  ]);
});

test('buildLibraryView: replier un dossier ou la racine masque ses commandes', () => {
  const reopened = buildLibraryView({ folders: LIB_FOLDERS, commands: LIB_COMMANDS, expandedFolders: new Set(), rootExpanded: true });
  assert.ok(!summarize(reopened).some((s) => s.startsWith('cmd:ip a')));
  const closedRoot = buildLibraryView({ folders: LIB_FOLDERS, commands: LIB_COMMANDS, expandedFolders: new Set([1, 2]), rootExpanded: false });
  assert.deepEqual(summarize(closedRoot), ['root-']);
});

test('buildLibraryView: un filtre masque les dossiers sans commande correspondante', () => {
  const matching = [LIB_COMMANDS[2]]; // dig dans Réseau/DNS
  const items = buildLibraryView({ folders: LIB_FOLDERS, commands: matching, filterActive: true, expandedFolders: new Set([1, 2]), rootExpanded: true });
  assert.deepEqual(summarize(items), [
    'root+', 'folder:Réseau@0+*', 'folder:DNS@1+', 'cmd:dig@2',
  ]);
  const collapsed = buildLibraryView({ folders: LIB_FOLDERS, commands: matching, filterActive: true, expandedFolders: new Set(), rootExpanded: true });
  assert.deepEqual(summarize(collapsed), ['root+', 'folder:Réseau@0-*']);
});
