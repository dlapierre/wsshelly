// Fonctions pures du frontend, testées sous Node (tests/frontend/lib.test.mjs).

export function escapeHtml(value) {
  return String(value).replace(/[&<>"']/g, (ch) => (
    { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[ch]
  ));
}

export function errorMessage(err) {
  const code = err?.code;
  const detail = err?.detail;
  switch (code) {
    case 'validation': return detail;
    case 'folder_name_conflict': return `Un dossier « ${detail} » existe déjà à cet emplacement`;
    case 'session_not_found': return 'Session introuvable';
    case 'command_not_found': return 'Commande introuvable';
    case 'folder_not_found': return 'Dossier introuvable';
    case 'password_required': return 'Mot de passe requis';
    case 'host_key_unknown': return `Clé d'hôte inconnue (${detail.keyType}) — empreinte ${detail.fingerprint}`;
    case 'host_key_mismatch': return `Clé d'hôte modifiée : attendue ${detail.expected}, reçue ${detail.got}`;
    case 'auth_failed': return 'Authentification refusée par le serveur';
    case 'not_connected': return 'Session non connectée';
    case 'ssh': return `Connexion SSH impossible : ${detail}`;
    case 'store':
    case 'crypto': return `Erreur interne : ${detail}`;
    case 'capture': return `Enregistrement de la capture impossible : ${detail}`;
    default: return 'Une erreur est survenue';
  }
}

/**
 * Convertit une couleur de cellule xterm.js (défaut, palette 16/256 couleurs, RGB)
 * en couleur CSS. `theme` suit les clés du thème xterm (red, brightGreen, …).
 */
export function colorToCss({ isDefault = false, isRgb = false, value = 0 }, theme, fallback) {
  if (isDefault) return fallback;
  if (isRgb) return `#${(value & 0xffffff).toString(16).padStart(6, '0')}`;
  if (value < 16) {
    const names = [
      'black', 'red', 'green', 'yellow', 'blue', 'magenta', 'cyan', 'white',
      'brightBlack', 'brightRed', 'brightGreen', 'brightYellow',
      'brightBlue', 'brightMagenta', 'brightCyan', 'brightWhite',
    ];
    return theme[names[value]] ?? fallback;
  }
  if (value < 232) {
    const index = value - 16;
    const levels = [0, 95, 135, 175, 215, 255];
    const r = levels[Math.floor(index / 36)];
    const g = levels[Math.floor((index % 36) / 6)];
    const b = levels[index % 6];
    return `#${[r, g, b].map((n) => n.toString(16).padStart(2, '0')).join('')}`;
  }
  if (value < 256) {
    const grey = 8 + (value - 232) * 10;
    const hex = grey.toString(16).padStart(2, '0');
    return `#${hex}${hex}${hex}`;
  }
  return fallback;
}

const collator = new Intl.Collator('fr', { sensitivity: 'base' });

function byName(a, b) {
  return collator.compare(a.name, b.name) || a.id - b.id;
}

export function buildFolderTree(folders) {
  const nodes = new Map(folders.map((f) => [f.id, { ...f, children: [] }]));
  const roots = [];
  for (const node of nodes.values()) {
    const parent = node.parentId != null ? nodes.get(node.parentId) : undefined;
    if (parent && parent !== node) parent.children.push(node);
    else roots.push(node);
  }
  const sortRec = (list) => {
    list.sort(byName);
    for (const node of list) sortRec(node.children);
  };
  sortRec(roots);
  return roots;
}

export function folderOptions(folders, excludeId = null) {
  const tree = buildFolderTree(folders);
  const out = [];
  const walk = (nodes, depth) => {
    for (const node of nodes) {
      if (node.id === excludeId) continue;
      out.push({ id: node.id, label: node.name, depth });
      walk(node.children, depth + 1);
    }
  };
  walk(tree, 0);
  return out;
}

export function parseTags(text) {
  const seen = new Set();
  const out = [];
  for (const raw of String(text ?? '').split(/[\s,]+/)) {
    const tag = raw.trim().replace(/^#+/, '').trim().toLowerCase();
    if (tag && !seen.has(tag)) {
      seen.add(tag);
      out.push(tag);
    }
  }
  return out;
}

export function decodeBase64ToBytes(b64) {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

export function encodeBase64(text) {
  const bytes = new TextEncoder().encode(String(text ?? ''));
  let bin = '';
  for (let i = 0; i < bytes.length; i += 0x8000) {
    bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  }
  return btoa(bin);
}

/**
 * Dossiers (et ancêtres) contenant au moins une des `commands` fournies.
 * Utilisé quand un filtre est actif pour ne montrer que les dossiers utiles.
 */
export function visibleFolderIds(folders, commands) {
  const byId = new Map(folders.map((f) => [f.id, f]));
  const visible = new Set();
  for (const cmd of commands) {
    let current = cmd.folderId != null ? byId.get(cmd.folderId) : null;
    while (current && !visible.has(current.id)) {
      visible.add(current.id);
      current = current.parentId != null ? byId.get(current.parentId) : null;
    }
  }
  return visible;
}

/**
 * Vue plate de la bibliothèque : racine « Tous les dossiers », dossiers dépliables
 * et commandes regroupées sous leur dossier. Un dossier replié masque ses commandes
 * et ses sous-dossiers. Quand un filtre est actif, les dossiers sans commande
 * correspondante sont masqués.
 */
export function buildLibraryView({
  folders,
  commands,
  filterActive = false,
  expandedFolders = new Set(),
  rootExpanded = true,
}) {
  const tree = buildFolderTree(folders);
  const byFolder = new Map();
  for (const command of commands) {
    const key = command.folderId ?? null;
    if (!byFolder.has(key)) byFolder.set(key, []);
    byFolder.get(key).push(command);
  }
  const visible = filterActive ? visibleFolderIds(folders, commands) : null;

  const items = [{ type: 'root', expanded: Boolean(rootExpanded) }];
  if (!rootExpanded) return items;

  for (const command of byFolder.get(null) ?? []) {
    items.push({ type: 'command', command, depth: 0 });
  }

  const visit = (nodes, depth) => {
    for (const node of nodes) {
      if (visible && !visible.has(node.id)) continue;
      const childFolders = node.children.filter((child) => !visible || visible.has(child.id));
      const expanded = expandedFolders.has(node.id);
      items.push({
        type: 'folder',
        folder: node,
        depth,
        expanded,
        hasChildren: childFolders.length > 0,
      });
      if (!expanded) continue;
      for (const command of byFolder.get(node.id) ?? []) {
        items.push({ type: 'command', command, depth: depth + 1 });
      }
      visit(node.children, depth + 1);
    }
  };
  visit(tree, 0);
  return items;
}

/**
 * Enchaîne ssh_connect avec les dialogues nécessaires :
 * mot de passe manquant, clé d'hôte inconnue.
 * Retourne `true` si la connexion est établie, `false` si l'utilisateur annule.
 * (Ne jamais renvoyer le résultat brut d'invoke : une commande Tauri `()` résout `null`.)
 */
export async function connectFlow({ session, invoke, askPassword, confirmHostKey, connectionId, cols, rows }) {
  let password = null;
  let remember = true;
  let acceptHostKey = false;
  let passwordAsked = false;
  let hostKeyConfirmed = false;
  for (let step = 0; step < 6; step++) {
    try {
      await invoke('ssh_connect', {
        connectionId,
        sessionId: session.id,
        acceptHostKey,
        password,
        rememberPassword: remember,
        cols,
        rows,
      });
      return true;
    } catch (err) {
      if (err?.code === 'password_required' && !passwordAsked) {
        passwordAsked = true;
        const answer = await askPassword(session);
        if (!answer) return false;
        password = answer.password;
        remember = answer.remember;
        continue;
      }
      if (err?.code === 'host_key_unknown' && !hostKeyConfirmed) {
        const ok = await confirmHostKey(err.detail);
        if (!ok) return false;
        hostKeyConfirmed = true;
        acceptHostKey = true;
        continue;
      }
      throw err;
    }
  }
  throw new Error('Trop de tentatives de connexion');
}
