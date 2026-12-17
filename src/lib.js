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
    default: return 'Une erreur est survenue';
  }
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
 * Enchaîne ssh_connect avec les dialogues nécessaires :
 * mot de passe manquant, clé d'hôte inconnue.
 * Retourne `true` si la connexion est établie, `false` si l'utilisateur annule.
 * (Ne jamais renvoyer le résultat brut d'invoke : une commande Tauri `()` résout `null`.)
 */
export async function connectFlow({ session, invoke, askPassword, confirmHostKey, cols, rows }) {
  let password = null;
  let remember = true;
  let acceptHostKey = false;
  let passwordAsked = false;
  let hostKeyConfirmed = false;
  for (let step = 0; step < 6; step++) {
    try {
      await invoke('ssh_connect', {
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
