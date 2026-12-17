import {
  errorMessage,
  folderOptions,
  parseTags,
  decodeBase64ToBytes,
  encodeBase64,
  connectFlow,
  visibleFolderIds,
  buildLibraryView,
  colorToCss,
} from './lib.js';

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const SVG_ATTRS = 'viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"';
const ICONS = {
  plus: `<svg ${SVG_ATTRS}><path d="M12 5v14M5 12h14"/></svg>`,
  edit: `<svg ${SVG_ATTRS}><path d="M4 20h4l10.5-10.5a2.1 2.1 0 0 0-3-3L5 17v3z"/><path d="M13.5 7.5l3 3"/></svg>`,
  trash: `<svg ${SVG_ATTRS}><path d="M4 7h16M9 7V5h6v2M6 7l1 12h10l1-12"/><path d="M10 11v5M14 11v5"/></svg>`,
  close: `<svg ${SVG_ATTRS} width="12" height="12"><path d="M6 6l12 12M18 6L6 18"/></svg>`,
  star: `<svg ${SVG_ATTRS}><path d="M12 4l2.4 5 5.6.8-4 3.9.9 5.5L12 16.6 7.1 19.2 8 13.7 4 9.8l5.6-.8z"/></svg>`,
  starFilled: `<svg ${SVG_ATTRS} fill="currentColor"><path d="M12 4l2.4 5 5.6.8-4 3.9.9 5.5L12 16.6 7.1 19.2 8 13.7 4 9.8l5.6-.8z"/></svg>`,
  insert: `<svg ${SVG_ATTRS}><path d="M20 5v6a3 3 0 0 1-3 3H5"/><path d="M9 10l-4 4 4 4"/></svg>`,
  more: `<svg ${SVG_ATTRS}><circle cx="5" cy="12" r="1"/><circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/></svg>`,
  folder: `<svg ${SVG_ATTRS} width="13" height="13"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>`,
  chevron: `<svg ${SVG_ATTRS} width="12" height="12"><path d="M6 9l6 6 6-6"/></svg>`,
  layers: `<svg ${SVG_ATTRS} width="13" height="13"><path d="M12 3l9 5-9 5-9-5 9-5z"/><path d="M3 13l9 5 9-5"/></svg>`,
  copy: `<svg ${SVG_ATTRS}><rect x="8" y="8" width="11" height="11" rx="2"/><path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2"/></svg>`,
  terminal: `<svg ${SVG_ATTRS}><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M7 9l3 3-3 3M13 15h4"/></svg>`,
  camera: `<svg ${SVG_ATTRS}><path d="M4 8h3l1.5-2h7L17 8h3a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V9a1 1 0 0 1 1-1z"/><circle cx="12" cy="13.5" r="3.2"/></svg>`,
};

const TERMINAL_THEME = {
  background: '#0E1013',
  foreground: '#E8EAED',
  cursor: '#6EE7B7',
  cursorAccent: '#0E1013',
  selectionBackground: 'rgba(110, 231, 183, 0.25)',
  black: '#0E1013',
  red: '#F87171',
  green: '#6EE7B7',
  yellow: '#FBBF24',
  blue: '#7AA2F7',
  magenta: '#C4A7F7',
  cyan: '#7DD3FC',
  white: '#E8EAED',
  brightBlack: '#5F6672',
  brightRed: '#FCA5A5',
  brightGreen: '#86EFC4',
  brightYellow: '#FDE68A',
  brightBlue: '#93B4F8',
  brightMagenta: '#D8C0FA',
  brightCyan: '#A5E3FD',
  brightWhite: '#FFFFFF',
};

const state = {
  sessions: [],
  library: { folders: [], commands: [], tags: [] },
  filter: { search: '', tag: null, favoritesOnly: false },
  // Chaque onglet est une console indépendante, indexée par identifiant de connexion :
  // plusieurs onglets peuvent pointer sur la même session (même hôte).
  tabs: new Map(), // connectionId -> { id, session, term, fit, el, status, observer }
  activeId: null,
  expandedFolders: new Set(),
  rootExpanded: true,
  settings: { directExecute: false },
};

const SETTINGS_KEY = 'wsshelly.settings';

function loadSettings() {
  try {
    const raw = localStorage.getItem(SETTINGS_KEY);
    const parsed = raw ? JSON.parse(raw) : null;
    if (typeof parsed?.directExecute === 'boolean') state.settings.directExecute = parsed.directExecute;
  } catch {
    // Préférences illisibles : on garde les valeurs par défaut (exécution directe désactivée).
  }
}

function saveSettings() {
  try {
    localStorage.setItem(SETTINGS_KEY, JSON.stringify(state.settings));
  } catch {
    // Stockage local indisponible : la préférence reste valable pour la session.
  }
}

let connectionSeq = 0;
function nextConnectionId() {
  connectionSeq += 1;
  return `c${connectionSeq}-${Date.now().toString(36)}`;
}

const el = (id) => document.getElementById(id);

// ---------- Toasts ----------

function toast(message, kind = 'info', duration = 3500) {
  const node = document.createElement('div');
  node.className = `toast ${kind}`;
  node.textContent = message;
  el('toast-root').appendChild(node);
  setTimeout(() => {
    node.classList.add('leaving');
    setTimeout(() => node.remove(), 180);
  }, duration);
}

// ---------- Modales ----------

const modalStack = [];

function openModal({ title, content = null, actions = [], dismissible = true, wide = false, onClose = null }) {
  const backdrop = document.createElement('div');
  backdrop.className = 'modal-backdrop';
  const modal = document.createElement('div');
  modal.className = `modal${wide ? ' wide' : ''}`;
  modal.setAttribute('role', 'dialog');
  modal.setAttribute('aria-modal', 'true');

  const heading = document.createElement('h3');
  heading.textContent = title;
  modal.appendChild(heading);

  if (typeof content === 'string') {
    const desc = document.createElement('p');
    desc.className = 'modal-desc';
    desc.textContent = content;
    modal.appendChild(desc);
  } else if (content instanceof Node) {
    modal.appendChild(content);
  }

  let closed = false;
  let primaryButton = null;
  if (actions.length) {
    const footer = document.createElement('div');
    footer.className = 'modal-actions';
    for (const action of actions) {
      if (action.spacer) {
        const spacer = document.createElement('span');
        spacer.className = 'spacer';
        footer.appendChild(spacer);
        continue;
      }
      const button = document.createElement('button');
      button.type = 'button';
      const kindClass = action.kind === 'primary' ? 'primary'
        : action.kind === 'danger' ? 'danger'
        : action.kind === 'danger-solid' ? 'danger solid'
        : action.kind === 'ghost' ? 'ghost' : '';
      button.className = `btn ${kindClass}`.trim();
      button.textContent = action.label;
      button.addEventListener('click', () => action.onClick?.({ close }));
      if (action.kind === 'primary') primaryButton = button;
      footer.appendChild(button);
    }
    modal.appendChild(footer);
  }

  backdrop.appendChild(modal);
  const previousFocus = document.activeElement;
  const entry = { close, dismissible };

  function close() {
    if (closed) return;
    closed = true;
    const index = modalStack.indexOf(entry);
    if (index >= 0) modalStack.splice(index, 1);
    backdrop.remove();
    if (previousFocus instanceof HTMLElement && document.contains(previousFocus)) {
      previousFocus.focus();
    }
    onClose?.();
  }

  modalStack.push(entry);
  backdrop.addEventListener('mousedown', (event) => {
    if (event.target === backdrop && dismissible) close();
  });
  el('modal-root').appendChild(backdrop);

  requestAnimationFrame(() => {
    const target = modal.querySelector('input:not([type="checkbox"]):not([disabled]), textarea, select') || primaryButton || modal.querySelector('button');
    if (target instanceof HTMLElement) {
      target.focus();
      if (target instanceof HTMLInputElement && target.type !== 'checkbox') target.select();
    }
  });

  return { close, el: modal };
}

function confirmDialog({ title, message, confirmLabel = 'Confirmer', danger = true }) {
  return new Promise((resolve) => {
    let decided = false;
    const finish = (value) => {
      if (!decided) {
        decided = true;
        resolve(value);
      }
    };
    const modal = openModal({
      title,
      content: message,
      onClose: () => finish(false),
      actions: [
        { label: 'Annuler', kind: 'ghost', onClick: () => { finish(false); modal.close(); } },
        { label: confirmLabel, kind: danger ? 'danger-solid' : 'primary', onClick: () => { finish(true); modal.close(); } },
      ],
    });
  });
}

// ---------- Menu contextuel ----------

function hideContextMenu() {
  el('context-menu').hidden = true;
}

function showContextMenu(x, y, items) {
  const menu = el('context-menu');
  menu.innerHTML = '';
  for (const item of items) {
    if (item.separator) {
      const sep = document.createElement('div');
      sep.className = 'context-sep';
      menu.appendChild(sep);
      continue;
    }
    const button = document.createElement('button');
    button.type = 'button';
    button.className = `context-item${item.danger ? ' danger' : ''}`;
    button.textContent = item.label;
    button.addEventListener('click', () => {
      hideContextMenu();
      item.onClick();
    });
    menu.appendChild(button);
  }
  menu.hidden = false;
  const rect = menu.getBoundingClientRect();
  menu.style.left = `${Math.max(8, Math.min(x, window.innerWidth - rect.width - 8))}px`;
  menu.style.top = `${Math.max(8, Math.min(y, window.innerHeight - rect.height - 8))}px`;
  menu.querySelector('button')?.focus();
}

// ---------- Aides de formulaire ----------

function textInput(type, value = '', placeholder = '') {
  const input = document.createElement('input');
  input.type = type;
  input.value = value;
  input.placeholder = placeholder;
  if (type === 'number') input.inputMode = 'numeric';
  return input;
}

let fieldSeq = 0;
function field(labelText, input, hint = null) {
  const row = document.createElement('div');
  row.className = 'form-row';
  const label = document.createElement('label');
  label.textContent = labelText;
  input.id = `field-${++fieldSeq}`;
  label.htmlFor = input.id;
  row.append(label, input);
  if (hint) {
    const note = document.createElement('span');
    note.className = 'form-hint';
    note.textContent = hint;
    row.appendChild(note);
  }
  return row;
}

function iconButton(svg, label, onClick, { danger = false, extraClass = '' } = {}) {
  const button = document.createElement('button');
  button.type = 'button';
  button.className = `icon-btn sm${danger ? ' danger' : ''}${extraClass ? ` ${extraClass}` : ''}`;
  button.title = label;
  button.setAttribute('aria-label', label);
  button.innerHTML = svg; // constantes SVG statiques uniquement
  button.addEventListener('click', onClick);
  return button;
}

// ---------- Sessions ----------

async function refreshSessions() {
  try {
    state.sessions = await invoke('list_sessions');
  } catch (err) {
    toast(errorMessage(err), 'error');
  }
  renderSessions();
}

function dotClassForStatus(status) {
  if (status === 'connected') return ' connected';
  if (status === 'connecting') return ' connecting';
  if (status === 'closed' || status === 'closing') return ' closed';
  return '';
}

function tabsForSession(sessionId) {
  return [...state.tabs.values()].filter((tab) => tab.session.id === sessionId);
}

function sessionDotStatus(sessionId) {
  const tabs = tabsForSession(sessionId);
  if (tabs.some((tab) => tab.status === 'connected')) return 'connected';
  if (tabs.some((tab) => tab.status === 'connecting')) return 'connecting';
  if (tabs.some((tab) => tab.status === 'closed' || tab.status === 'closing')) return 'closed';
  return null;
}

function renderSessions() {
  const list = el('session-list');
  list.innerHTML = '';
  el('sessions-empty').hidden = state.sessions.length > 0;
  const activeTab = state.activeId !== null ? state.tabs.get(state.activeId) : null;

  for (const session of state.sessions) {
    const li = document.createElement('li');
    li.className = `session-item${activeTab?.session.id === session.id ? ' active' : ''}`;
    li.tabIndex = 0;
    li.setAttribute('role', 'button');
    li.title = `${session.name} — ${session.username}@${session.host}:${session.port}`;

    const dot = document.createElement('span');
    dot.className = `dot${dotClassForStatus(sessionDotStatus(session.id))}`;
    li.appendChild(dot);

    const main = document.createElement('div');
    main.className = 'session-main';
    const name = document.createElement('div');
    name.className = 'session-name';
    name.textContent = session.name;
    const meta = document.createElement('div');
    meta.className = 'session-meta';
    meta.textContent = `${session.username}@${session.host}:${session.port}`;
    main.append(name, meta);
    li.appendChild(main);

    const actions = document.createElement('div');
    actions.className = 'row-actions';
    actions.append(
      iconButton(ICONS.terminal, 'Nouvelle console sur cet hôte', (event) => { event.stopPropagation(); connectSession(session, { newConsole: true }); }),
      iconButton(ICONS.edit, 'Modifier la session', (event) => { event.stopPropagation(); openSessionModal(session); }),
      iconButton(ICONS.copy, 'Dupliquer la session', (event) => { event.stopPropagation(); duplicateSession(session); }),
      iconButton(ICONS.trash, 'Supprimer la session', (event) => { event.stopPropagation(); deleteSession(session); }, { danger: true }),
    );
    li.appendChild(actions);

    li.addEventListener('click', () => connectSession(session));
    li.addEventListener('keydown', (event) => {
      if (event.target !== event.currentTarget) return;
      if (event.key === 'Enter' || event.key === ' ') {
        event.preventDefault();
        connectSession(session);
      }
    });
    list.appendChild(li);
  }
}

function openSessionModal(existing = null) {
  const isEdit = Boolean(existing);
  const form = document.createElement('form');
  form.noValidate = true;

  const nameInput = textInput('text', existing?.name ?? '', 'prod-web-1');
  const hostInput = textInput('text', existing?.host ?? '', '10.0.0.5 ou vm.example.fr');
  const portInput = textInput('number', existing?.port ?? 22, '22');
  portInput.min = '1';
  portInput.max = '65535';
  const userInput = textInput('text', existing?.username ?? '', 'david');
  const pwdInput = textInput('password', '', isEdit ? 'Inchangé (laisser vide)' : 'Optionnel');
  pwdInput.autocomplete = 'new-password';
  const noteInput = document.createElement('textarea');
  noteInput.rows = 2;
  noteInput.value = existing?.note ?? '';
  noteInput.placeholder = 'Optionnel';

  const grid = document.createElement('div');
  grid.className = 'form-grid';
  grid.append(field('Hôte', hostInput), field('Port', portInput));
  form.append(
    field('Nom', nameInput),
    grid,
    field('Utilisateur', userInput),
    field('Mot de passe', pwdInput),
    field('Note', noteInput),
  );

  let removePwd = null;
  if (isEdit && existing.hasPassword) {
    const check = document.createElement('label');
    check.className = 'form-check';
    removePwd = document.createElement('input');
    removePwd.type = 'checkbox';
    check.append(removePwd, document.createTextNode('Supprimer le mot de passe enregistré'));
    form.appendChild(check);
  }

  const errorBox = document.createElement('div');
  errorBox.className = 'form-error';
  form.appendChild(errorBox);

  const actions = [];
  if (isEdit) {
    actions.push({ label: 'Supprimer', kind: 'danger', onClick: () => deleteSession(existing, () => modal.close()) });
    actions.push({ label: 'Dupliquer', kind: 'ghost', onClick: () => duplicateSession(existing, () => modal.close()) });
    actions.push({ label: "Oublier la clé d'hôte", kind: 'ghost', onClick: () => forgetHostKey(existing, errorBox) });
    actions.push({ spacer: true });
  }
  actions.push({ label: 'Annuler', kind: 'ghost', onClick: () => modal.close() });
  actions.push({ label: 'Enregistrer', kind: 'primary', onClick: () => submit() });

  const modal = openModal({ title: isEdit ? 'Modifier la session' : 'Nouvelle session', content: form, actions });
  form.addEventListener('submit', (event) => {
    event.preventDefault();
    submit();
  });

  async function submit() {
    errorBox.textContent = '';
    const port = Number(portInput.value);
    if (!Number.isInteger(port) || port < 1 || port > 65535) {
      errorBox.textContent = 'Le port doit être compris entre 1 et 65535';
      portInput.focus();
      return;
    }
    let password;
    if (removePwd?.checked) password = { action: 'clear' };
    else if (pwdInput.value) password = { action: 'set', value: pwdInput.value };
    else password = { action: 'keep' };

    const input = {
      id: existing?.id ?? null,
      name: nameInput.value,
      host: hostInput.value,
      port,
      username: userInput.value,
      note: noteInput.value,
      password,
    };
    try {
      await invoke('save_session', { input });
      await refreshSessions();
      modal.close();
      toast('Session enregistrée', 'success');
    } catch (err) {
      errorBox.textContent = errorMessage(err);
    }
  }
}

async function forgetHostKey(session, errorBox) {
  try {
    await invoke('forget_host_key', { sessionId: session.id });
    errorBox.textContent = '';
    toast("Clé d'hôte oubliée. Elle sera redemandée à la prochaine connexion.", 'success');
  } catch (err) {
    errorBox.textContent = errorMessage(err);
  }
}

async function duplicateSession(session, after = null) {
  try {
    await invoke('duplicate_session', { id: session.id });
    await refreshSessions();
    after?.();
    toast('Session dupliquée', 'success');
  } catch (err) {
    toast(errorMessage(err), 'error');
  }
}

async function deleteSession(session, after = null) {
  const ok = await confirmDialog({
    title: 'Supprimer la session',
    message: `Supprimer définitivement la session « ${session.name} » ? Le mot de passe enregistré sera effacé.`,
    confirmLabel: 'Supprimer',
  });
  if (!ok) return;
  try {
    if (state.tabs.has(session.id)) disposeTab(session.id);
    await invoke('delete_session', { id: session.id });
    await refreshSessions();
    after?.();
    toast('Session supprimée', 'success');
  } catch (err) {
    toast(errorMessage(err), 'error');
  }
}

// ---------- Dialogues de connexion ----------

function askPassword(session) {
  return new Promise((resolve) => {
    let done = false;
    const finish = (value) => {
      if (!done) {
        done = true;
        resolve(value);
      }
    };

    const form = document.createElement('form');
    form.noValidate = true;
    const pwdInput = textInput('password', '', 'Mot de passe');
    pwdInput.autocomplete = 'off';
    form.appendChild(field(`Mot de passe pour ${session.name}`, pwdInput));

    const rememberLabel = document.createElement('label');
    rememberLabel.className = 'form-check';
    const remember = document.createElement('input');
    remember.type = 'checkbox';
    remember.checked = true;
    rememberLabel.append(remember, document.createTextNode('Enregistrer le mot de passe'));
    form.appendChild(rememberLabel);

    const errorBox = document.createElement('div');
    errorBox.className = 'form-error';
    form.appendChild(errorBox);

    const modal = openModal({
      title: 'Mot de passe requis',
      content: form,
      onClose: () => finish(null),
      actions: [
        { label: 'Annuler', kind: 'ghost', onClick: () => { finish(null); modal.close(); } },
        { label: 'Se connecter', kind: 'primary', onClick: () => submit() },
      ],
    });
    form.addEventListener('submit', (event) => {
      event.preventDefault();
      submit();
    });

    function submit() {
      if (!pwdInput.value) {
        errorBox.textContent = 'Saisissez le mot de passe.';
        pwdInput.focus();
        return;
      }
      finish({ password: pwdInput.value, remember: remember.checked });
      modal.close();
    }
  });
}

function confirmHostKey(session, detail) {
  return new Promise((resolve) => {
    let done = false;
    const finish = (value) => {
      if (!done) {
        done = true;
        resolve(value);
      }
    };

    const body = document.createElement('div');
    const desc = document.createElement('p');
    desc.className = 'modal-desc';
    desc.textContent = `Première connexion à ${session.host}:${session.port}. Vérifiez l'empreinte auprès d'une source de confiance avant d'accepter.`;
    const fingerprint = document.createElement('div');
    fingerprint.className = 'fingerprint';
    const label = document.createElement('span');
    label.className = 'label';
    label.textContent = `Clé ${detail.keyType}`;
    fingerprint.append(label, document.createTextNode(detail.fingerprint));
    body.append(desc, fingerprint);

    const modal = openModal({
      title: "Nouvelle clé d'hôte",
      content: body,
      onClose: () => finish(false),
      actions: [
        { label: 'Annuler', kind: 'ghost', onClick: () => { finish(false); modal.close(); } },
        { label: 'Accepter et mémoriser', kind: 'primary', onClick: () => { finish(true); modal.close(); } },
      ],
    });
  });
}

function showConnectError(session, err) {
  if (err?.code === 'host_key_mismatch') {
    const body = document.createElement('div');
    const desc = document.createElement('p');
    desc.className = 'modal-desc';
    desc.textContent = `L'empreinte présentée par ${session.host}:${session.port} ne correspond pas à celle mémorisée. La connexion a été refusée. Si le changement est légitime (réinstallation, nouvelle VM), oubliez la clé d'hôte depuis l'édition de la session.`;
    const fingerprint = document.createElement('div');
    fingerprint.className = 'fingerprint';
    const expectedLabel = document.createElement('span');
    expectedLabel.className = 'label';
    expectedLabel.textContent = 'Empreinte attendue';
    const gotLabel = document.createElement('span');
    gotLabel.className = 'label';
    gotLabel.style.marginTop = '8px';
    gotLabel.textContent = 'Empreinte reçue';
    fingerprint.append(expectedLabel, document.createTextNode(err.detail.expected), gotLabel, document.createTextNode(err.detail.got));
    body.append(desc, fingerprint);
    openModal({
      title: "Clé d'hôte modifiée — connexion refusée",
      content: body,
      actions: [{ label: 'Fermer', kind: 'primary', onClick: ({ close }) => close() }],
    });
  } else {
    toast(errorMessage(err), 'error', 6000);
  }
}

// ---------- Terminal et onglets ----------

function showActivePane() {
  const hasTabs = state.tabs.size > 0;
  el('welcome').classList.toggle('hidden', hasTabs);
  for (const [id, tab] of state.tabs) {
    tab.el.classList.toggle('hidden', id !== state.activeId);
  }
}

function tabLabel(tab) {
  const siblings = tabsForSession(tab.session.id);
  if (siblings.length <= 1) return tab.session.name;
  const index = siblings.findIndex((item) => item.id === tab.id);
  return `${tab.session.name} (${index + 1})`;
}

function activateTab(id) {
  const tab = state.tabs.get(id);
  if (!tab) return;
  state.activeId = id;
  showActivePane();
  renderTabs();
  renderSessions();
  updateStatus();
  requestAnimationFrame(() => {
    const current = state.tabs.get(id);
    if (!current) return;
    try { current.fit.fit(); } catch { /* onglet en cours de masquage */ }
    if (current.status === 'connected') {
      invoke('ssh_resize', { connectionId: id, cols: current.term.cols, rows: current.term.rows }).catch(() => {});
    }
    current.term.focus();
  });
}

function disposeTab(id) {
  const tab = state.tabs.get(id);
  if (!tab) return;
  if (tab.status === 'connected') {
    tab.status = 'closing';
    invoke('ssh_disconnect', { connectionId: id }).catch(() => {});
  }
  tab.observer?.disconnect();
  try { tab.term.dispose(); } catch { /* déjà libéré */ }
  tab.el.remove();
  state.tabs.delete(id);
  if (state.activeId === id) {
    const remaining = [...state.tabs.keys()];
    state.activeId = remaining.length ? remaining[remaining.length - 1] : null;
    showActivePane();
  }
  renderTabs();
  renderSessions();
  updateStatus();
}

/**
 * Ouvre une console sur `session`. Sans `newConsole`, active la console déjà ouverte
 * de cette session (ou en ouvre une première). Avec `newConsole`, ouvre toujours un
 * nouvel onglet, même si une console est déjà ouverte sur le même hôte.
 */
async function connectSession(session, { newConsole = false } = {}) {
  if (!newConsole) {
    const existing = tabsForSession(session.id)[0];
    if (existing) {
      if (existing.status === 'connected' || existing.status === 'connecting') {
        activateTab(existing.id);
        return;
      }
      disposeTab(existing.id);
    }
  }

  const id = nextConnectionId();
  const pane = document.createElement('div');
  pane.className = 'terminal-pane hidden';
  const host = document.createElement('div');
  host.className = 'terminal-host';
  pane.appendChild(host);
  el('terminals').appendChild(pane);

  const term = new Terminal({
    fontFamily: "'Cascadia Mono', 'Cascadia Code', Consolas, monospace",
    fontSize: 13,
    lineHeight: 1.25,
    cursorBlink: true,
    scrollback: 5000,
    theme: TERMINAL_THEME,
  });
  const fit = new FitAddon.FitAddon();
  term.loadAddon(fit);
  term.open(host);
  fit.fit();

  const tab = { id, session, term, fit, el: pane, status: 'connecting', observer: null };
  state.tabs.set(id, tab);
  activateTab(id);

  term.onData((data) => {
    invoke('ssh_send', { connectionId: id, data: encodeBase64(data) }).catch(() => {});
  });

  const observer = new ResizeObserver(() => {
    if (!state.tabs.has(id)) return;
    try { fit.fit(); } catch { /* onglet masqué */ }
    if (tab.status === 'connected') {
      invoke('ssh_resize', { connectionId: id, cols: term.cols, rows: term.rows }).catch(() => {});
    }
  });
  observer.observe(host);
  tab.observer = observer;

  // Attendre le premier rendu visible pour que fit() mesure le panneau réel
  // et que le PTY initial ait la bonne taille (pas 80×24 par défaut).
  await new Promise((resolve) => requestAnimationFrame(() => resolve()));
  try { fit.fit(); } catch { /* panneau non mesurable */ }

  try {
    const result = await connectFlow({
      session,
      invoke,
      connectionId: id,
      cols: term.cols,
      rows: term.rows,
      askPassword: (target) => askPassword(target),
      confirmHostKey: (detail) => confirmHostKey(session, detail),
    });
    if (result === false) {
      disposeTab(id);
      return;
    }
    if (!state.tabs.has(id)) {
      invoke('ssh_disconnect', { connectionId: id }).catch(() => {});
      return;
    }
    tab.status = 'connected';
    try { fit.fit(); } catch { /* panneau non mesurable */ }
    invoke('ssh_resize', { connectionId: id, cols: term.cols, rows: term.rows }).catch(() => {});
    renderTabs();
    renderSessions();
    updateStatus();
    term.focus();
  } catch (err) {
    if (state.tabs.has(id)) disposeTab(id);
    showConnectError(session, err);
  }
}

function renderTabs() {
  const bar = el('tab-bar');
  bar.innerHTML = '';
  for (const [id, tab] of state.tabs) {
    const label = tabLabel(tab);
    const item = document.createElement('div');
    item.className = `tab${state.activeId === id ? ' active' : ''}`;
    item.setAttribute('role', 'tab');
    item.setAttribute('aria-selected', state.activeId === id ? 'true' : 'false');
    item.tabIndex = 0;
    item.title = `${tab.session.username}@${tab.session.host}:${tab.session.port}`;

    const dot = document.createElement('span');
    dot.className = `dot${dotClassForStatus(tab.status)}`;
    const name = document.createElement('span');
    name.className = 'tab-name';
    name.textContent = label;
    const closeBtn = document.createElement('button');
    closeBtn.type = 'button';
    closeBtn.className = 'icon-btn sm tab-close';
    closeBtn.title = 'Fermer la console';
    closeBtn.setAttribute('aria-label', `Fermer ${label}`);
    closeBtn.innerHTML = ICONS.close;
    closeBtn.addEventListener('click', (event) => {
      event.stopPropagation();
      disposeTab(id);
    });

    item.append(dot, name, closeBtn);
    item.addEventListener('click', () => activateTab(id));
    item.addEventListener('keydown', (event) => {
      if (event.target !== event.currentTarget) return;
      if (event.key === 'Enter' || event.key === ' ') {
        event.preventDefault();
        activateTab(id);
      }
    });
    bar.appendChild(item);
  }
}

function updateStatus() {
  const dot = el('status-dot');
  const text = el('status-text');
  const tab = state.activeId !== null ? state.tabs.get(state.activeId) : null;
  if (!tab) {
    dot.className = 'dot';
    text.textContent = 'Aucune session active';
    return;
  }
  const session = tab.session;
  const statusClass = tab.status === 'connected' ? ' connected' : tab.status === 'connecting' ? ' connecting' : ' closed';
  dot.className = `dot${statusClass}`;
  const label = tab.status === 'connected' ? 'connecté' : tab.status === 'connecting' ? 'connexion…' : 'déconnecté';
  text.textContent = `${tabLabel(tab)} · ${session.username}@${session.host}:${session.port} · ${label}`;
}

async function bindSshEvents() {
  await listen('ssh://data', (event) => {
    const payload = event.payload;
    const tab = state.tabs.get(payload.connectionId);
    if (tab) tab.term.write(decodeBase64ToBytes(payload.data));
  });
  await listen('ssh://closed', (event) => {
    const payload = event.payload;
    const tab = state.tabs.get(payload.connectionId);
    if (!tab || tab.status !== 'connected') return;
    tab.status = 'closed';
    tab.term.write('\r\n\x1b[38;5;244m[connexion fermée]\x1b[0m\r\n');
    renderTabs();
    renderSessions();
    updateStatus();
    toast(`Console « ${tabLabel(tab)} » déconnectée`, 'info');
  });
}

// ---------- Capture de la console ----------

const CAPTURE_MAX_LINES = 200;

function cellColor(cell, which, fallback) {
  const isDefault = which === 'fg' ? cell.isFgDefault() : cell.isBgDefault();
  if (isDefault) return fallback;
  const isRgb = which === 'fg' ? cell.isFgRGB() : cell.isBgRGB();
  const value = which === 'fg' ? cell.getFgColor() : cell.getBgColor();
  return colorToCss({ isDefault, isRgb, value }, TERMINAL_THEME, fallback);
}

/**
 * Rend le contenu de la console (dernières lignes, couleurs, largeur réelle)
 * dans un canvas et renvoie une data URL PNG.
 */
function renderTerminalCapture(term, title) {
  const buffer = term.buffer.active;
  const cols = term.cols;
  const lastLine = Math.min(buffer.length - 1, buffer.baseY + buffer.cursorY);
  const firstLine = Math.max(0, lastLine - CAPTURE_MAX_LINES + 1);
  const lineCount = Math.max(1, lastLine - firstLine + 1);

  const fontSize = 13;
  const lineHeight = 18;
  const padding = 16;
  const headerHeight = 34;
  const fontFamily = '"Cascadia Mono", "Cascadia Code", Consolas, monospace';
  const font = `${fontSize}px ${fontFamily}`;
  const boldFont = `600 ${fontSize}px ${fontFamily}`;

  const canvas = document.createElement('canvas');
  const probe = canvas.getContext('2d');
  probe.font = font;
  const cellWidth = Math.max(6, Math.ceil(probe.measureText('M').width * 100) / 100);
  canvas.width = Math.ceil(cols * cellWidth + padding * 2);
  canvas.height = headerHeight + padding + lineCount * lineHeight + padding;

  const ctx = canvas.getContext('2d');
  ctx.fillStyle = TERMINAL_THEME.background;
  ctx.fillRect(0, 0, canvas.width, canvas.height);

  // Bandeau : nom de la console + date de capture.
  ctx.fillStyle = '#15181D';
  ctx.fillRect(0, 0, canvas.width, headerHeight);
  ctx.fillStyle = '#8B929E';
  ctx.font = '12px "Segoe UI", sans-serif';
  ctx.textBaseline = 'middle';
  ctx.fillText(`${title} — ${new Date().toLocaleString('fr-FR')}`, padding, headerHeight / 2 + 1);
  ctx.textBaseline = 'alphabetic';

  let currentFont = font;
  ctx.font = currentFont;
  for (let row = 0; row < lineCount; row += 1) {
    const line = buffer.getLine(firstLine + row);
    if (!line) continue;
    const y = headerHeight + padding + row * lineHeight;
    for (let x = 0; x < cols; x += 1) {
      const cell = line.getCell(x);
      if (!cell) continue;
      const width = cell.getWidth();
      if (width === 0) continue; // cellule de continuation d'un caractère large
      const inverse = cell.isInverse();
      let fg = cellColor(cell, 'fg', TERMINAL_THEME.foreground);
      let bg = cellColor(cell, 'bg', TERMINAL_THEME.background);
      if (inverse) [fg, bg] = [bg, fg];
      const px = padding + x * cellWidth;
      if (bg !== TERMINAL_THEME.background) {
        ctx.fillStyle = bg;
        ctx.fillRect(px, y, cellWidth * Math.max(1, width), lineHeight);
      }
      const chars = cell.getChars();
      if (chars && !cell.isInvisible()) {
        const wantedFont = cell.isBold() ? boldFont : font;
        if (wantedFont !== currentFont) {
          ctx.font = wantedFont;
          currentFont = wantedFont;
        }
        ctx.fillStyle = fg;
        ctx.fillText(chars, px, y + lineHeight - 5);
      }
    }
  }
  return canvas.toDataURL('image/png');
}

async function captureActiveConsole() {
  const tab = state.activeId !== null ? state.tabs.get(state.activeId) : null;
  if (!tab) {
    toast('Aucune console active à capturer.', 'warning');
    return;
  }
  try {
    const dataUrl = renderTerminalCapture(tab.term, tabLabel(tab));
    const base64 = dataUrl.slice(dataUrl.indexOf(',') + 1);
    const savedPath = await invoke('save_console_capture', { data: base64 });
    toast(`Capture enregistrée : ${savedPath}`, 'success', 6000);
  } catch (err) {
    toast(errorMessage(err), 'error', 6000);
  }
}

// ---------- Bibliothèque ----------

let searchTimer = null;

function hasActiveFilters() {
  const f = state.filter;
  return Boolean(f.search.trim() || f.tag !== null || f.favoritesOnly);
}

function resetFilters() {
  clearTimeout(searchTimer);
  state.filter = { search: '', tag: null, favoritesOnly: false };
  el('command-search').value = '';
}

async function refreshLibrary() {
  try {
    state.library = await invoke('list_library', { filter: state.filter });
  } catch (err) {
    toast(errorMessage(err), 'error');
  }
  // Sous filtre, déplier les dossiers qui contiennent des résultats.
  if (hasActiveFilters()) {
    for (const id of visibleFolderIds(state.library.folders, state.library.commands)) {
      state.expandedFolders.add(id);
    }
  }
  renderLibrary();
}

function renderLibrary() {
  el('filter-favorites').classList.toggle('active', state.filter.favoritesOnly);
  el('filter-favorites').setAttribute('aria-pressed', String(state.filter.favoritesOnly));
  el('btn-clear-filters').hidden = !hasActiveFilters();
  renderTagFilters();
  renderLibraryTree();
}

function renderTagFilters() {
  const wrap = el('tag-filters');
  wrap.innerHTML = '';
  for (const tag of state.library.tags) {
    const chip = document.createElement('button');
    chip.type = 'button';
    chip.className = `tag-chip${state.filter.tag === tag ? ' active' : ''}`;
    chip.textContent = `#${tag}`;
    chip.title = state.filter.tag === tag ? 'Retirer le filtre' : `Filtrer sur #${tag}`;
    chip.addEventListener('click', () => {
      state.filter.tag = state.filter.tag === tag ? null : tag;
      refreshLibrary();
    });
    wrap.appendChild(chip);
  }
}

function toggleFolder(folderId) {
  if (state.expandedFolders.has(folderId)) state.expandedFolders.delete(folderId);
  else state.expandedFolders.add(folderId);
  renderLibraryTree();
}

/**
 * Arborescence dépliable : « Tous les dossiers » (racine), dossiers et commandes
 * regroupées sous leur dossier. Cliquer un dossier le déplie (commandes visibles),
 * re-cliquer le replie (commandes masquées).
 */
function renderLibraryTree() {
  const tree = el('folder-tree');
  tree.innerHTML = '';
  const items = buildLibraryView({
    folders: state.library.folders,
    commands: state.library.commands,
    filterActive: hasActiveFilters(),
    expandedFolders: state.expandedFolders,
    rootExpanded: state.rootExpanded,
  });

  for (const item of items) {
    if (item.type === 'root') {
      const row = document.createElement('div');
      row.className = 'folder-row root-row';
      const toggle = document.createElement('button');
      toggle.type = 'button';
      toggle.className = `folder-toggle${item.expanded ? '' : ' collapsed'}`;
      toggle.innerHTML = ICONS.chevron;
      toggle.title = item.expanded ? 'Replier toute la bibliothèque' : 'Déplier toute la bibliothèque';
      toggle.setAttribute('aria-label', toggle.title);
      toggle.setAttribute('aria-expanded', String(item.expanded));
      const nameBtn = document.createElement('button');
      nameBtn.type = 'button';
      nameBtn.className = 'folder-name';
      nameBtn.innerHTML = ICONS.layers;
      nameBtn.appendChild(document.createTextNode('Tous les dossiers'));
      nameBtn.setAttribute('aria-expanded', String(item.expanded));
      const onToggle = () => {
        state.rootExpanded = !state.rootExpanded;
        renderLibraryTree();
      };
      toggle.addEventListener('click', (event) => { event.stopPropagation(); onToggle(); });
      nameBtn.addEventListener('click', onToggle);
      row.append(toggle, nameBtn);
      tree.appendChild(row);
    } else if (item.type === 'folder') {
      const folder = item.folder;
      const row = document.createElement('div');
      row.className = 'folder-row';
      row.style.paddingLeft = `${item.depth * 14}px`;
      row.dataset.folderId = String(folder.id);

      const toggle = document.createElement('button');
      toggle.type = 'button';
      toggle.className = `folder-toggle${item.expanded ? '' : ' collapsed'}${item.hasChildren ? '' : ' leaf'}`;
      toggle.innerHTML = ICONS.chevron;
      toggle.title = item.expanded ? 'Replier le dossier' : 'Déplier le dossier';
      toggle.setAttribute('aria-label', `${item.expanded ? 'Replier' : 'Déplier'} ${folder.name}`);
      toggle.setAttribute('aria-expanded', String(item.expanded));
      toggle.addEventListener('click', (event) => { event.stopPropagation(); toggleFolder(folder.id); });

      const nameBtn = document.createElement('button');
      nameBtn.type = 'button';
      nameBtn.className = 'folder-name';
      nameBtn.innerHTML = ICONS.folder;
      nameBtn.appendChild(document.createTextNode(folder.name));
      nameBtn.title = `${item.expanded ? 'Replier' : 'Déplier'} ${folder.name}`;
      nameBtn.setAttribute('aria-expanded', String(item.expanded));
      nameBtn.addEventListener('click', () => toggleFolder(folder.id));

      const actions = document.createElement('div');
      actions.className = 'row-actions';
      actions.append(
        iconButton(ICONS.plus, 'Nouveau sous-dossier', (event) => { event.stopPropagation(); openFolderModal(null, folder.id); }),
        iconButton(ICONS.edit, 'Renommer ou déplacer', (event) => { event.stopPropagation(); openFolderModal(folder); }),
        iconButton(ICONS.trash, 'Supprimer le dossier', (event) => { event.stopPropagation(); deleteFolder(folder); }, { danger: true }),
      );

      row.append(toggle, nameBtn, actions);
      tree.appendChild(row);
    } else if (item.type === 'command') {
      tree.appendChild(commandItem(item.command, item.depth));
    }
  }

  renderLibraryEmptyState();
}

function renderLibraryEmptyState() {
  const empty = el('commands-empty');
  empty.innerHTML = '';
  if (state.library.commands.length > 0) {
    empty.hidden = true;
    return;
  }
  empty.hidden = false;
  const message = document.createElement('span');
  const action = document.createElement('button');
  action.type = 'button';
  action.className = 'btn sm';
  if (hasActiveFilters()) {
    message.textContent = 'Aucune commande ne correspond à votre recherche.';
    action.textContent = 'Effacer les filtres';
    action.addEventListener('click', () => { resetFilters(); refreshLibrary(); });
  } else {
    message.textContent = "Aucune commande pour l'instant. Ajoutez vos commandes récurrentes pour les lancer d'un clic.";
    action.textContent = 'Nouvelle commande';
    action.classList.add('primary');
    action.addEventListener('click', () => openCommandModal());
  }
  empty.append(message, document.createElement('br'), action);
}

function folderPathLabel(folderId) {
  if (folderId == null) return '';
  const byId = new Map(state.library.folders.map((f) => [f.id, f]));
  const parts = [];
  const seen = new Set();
  let current = byId.get(folderId);
  while (current && !seen.has(current.id)) {
    seen.add(current.id);
    parts.unshift(current.name);
    current = current.parentId != null ? byId.get(current.parentId) : null;
  }
  return parts.join(' / ');
}

const DRAG_MIME = 'application/x-wsshelly-command';

function commandClickModeLabel() {
  return state.settings.directExecute
    ? 'Clic : exécuter · Ctrl+clic : insérer'
    : 'Clic : insérer · Ctrl+clic : exécuter';
}

function updateInteractionHints() {
  el('status-hint').textContent = `${commandClickModeLabel()} · Glisser vers le terminal : insérer (Ctrl : exécuter)`;
  renderLibraryTree();
}

function toggleDirectExecute() {
  state.settings.directExecute = !state.settings.directExecute;
  saveSettings();
  updateInteractionHints();
  toast(
    state.settings.directExecute
      ? 'Exécution directe activée : clic = exécuter, Ctrl+clic = insérer.'
      : 'Exécution directe désactivée : clic = insérer, Ctrl+clic = exécuter.',
    'info',
  );
}

function commandItem(cmd, depth) {
  const li = document.createElement('li');
  li.className = 'command-item';
  li.tabIndex = 0;
  li.setAttribute('role', 'button');
  li.draggable = true;
  li.dataset.commandId = String(cmd.id);
  li.style.paddingLeft = `${10 + depth * 14}px`;
  const path = folderPathLabel(cmd.folderId);
  li.title = `${commandClickModeLabel()} · Glisser vers le terminal${path ? ` · Dossier : ${path}` : ''}`;

  const head = document.createElement('div');
  head.className = 'command-head';
  const title = document.createElement('span');
  title.className = 'command-title';
  title.textContent = cmd.title;
  head.appendChild(title);

  if (cmd.favorite) {
    const flag = document.createElement('span');
    flag.className = 'command-flag';
    flag.title = 'Favori';
    flag.innerHTML = ICONS.starFilled;
    head.appendChild(flag);
  }

  const actions = document.createElement('div');
  actions.className = 'command-actions';
  actions.append(
    iconButton(
      cmd.favorite ? ICONS.starFilled : ICONS.star,
      cmd.favorite ? 'Retirer des favoris' : 'Ajouter aux favoris',
      async (event) => {
        event.stopPropagation();
        try {
          await invoke('set_favorite', { id: cmd.id, favorite: !cmd.favorite });
          await refreshLibrary();
        } catch (err) {
          toast(errorMessage(err), 'error');
        }
      },
      { extraClass: cmd.favorite ? 'on' : '' },
    ),
    iconButton(ICONS.insert, 'Insérer sans exécuter', (event) => {
      event.stopPropagation();
      runCommand(cmd, false);
    }),
    iconButton(ICONS.more, "Plus d'actions", (event) => {
      event.stopPropagation();
      const rect = event.currentTarget.getBoundingClientRect();
      showCommandMenu(cmd, rect.left, rect.bottom + 4);
    }),
  );
  head.appendChild(actions);
  li.appendChild(head);

  const body = document.createElement('div');
  body.className = 'command-body';
  body.textContent = cmd.body;
  li.appendChild(body);

  if (cmd.tags.length) {
    const tags = document.createElement('div');
    tags.className = 'command-tags';
    for (const tag of cmd.tags) {
      const chip = document.createElement('span');
      chip.className = 'tag-chip';
      chip.textContent = `#${tag}`;
      tags.appendChild(chip);
    }
    li.appendChild(tags);
  }

  // Mode par défaut : clic = insérer (sans exécuter), Ctrl+clic = exécuter.
  // Mode « exécution directe » : clic = exécuter, Ctrl+clic = insérer.
  const activate = (event) => {
    const ctrl = event.ctrlKey || event.metaKey;
    runCommand(cmd, state.settings.directExecute ? !ctrl : ctrl);
  };
  li.addEventListener('click', activate);
  li.addEventListener('keydown', (event) => {
    if (event.target !== event.currentTarget) return;
    if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault();
      activate(event);
    }
  });
  li.addEventListener('contextmenu', (event) => {
    event.preventDefault();
    showCommandMenu(cmd, event.clientX, event.clientY);
  });
  li.addEventListener('dragstart', (event) => {
    event.dataTransfer.setData(DRAG_MIME, String(cmd.id));
    event.dataTransfer.effectAllowed = 'copy';
  });
  return li;
}

function showCommandMenu(cmd, x, y) {
  showContextMenu(x, y, [
    { label: 'Exécuter', onClick: () => runCommand(cmd, true) },
    { label: 'Insérer sans exécuter', onClick: () => runCommand(cmd, false) },
    { separator: true },
    { label: 'Modifier', onClick: () => openCommandModal(cmd) },
    { label: 'Dupliquer', onClick: () => duplicateCommand(cmd) },
    { label: 'Déplacer vers…', onClick: () => moveCommand(cmd) },
    { separator: true },
    { label: 'Supprimer', danger: true, onClick: () => deleteCommand(cmd) },
  ]);
}

async function runCommand(cmd, execute) {
  await runCommandById(cmd.id, execute);
}

async function runCommandById(commandId, execute) {
  const tab = state.activeId !== null ? state.tabs.get(state.activeId) : null;
  if (!tab || tab.status !== 'connected') {
    toast("Aucune console active : connectez-vous d'abord à une session.", 'warning');
    return;
  }
  try {
    await invoke('ssh_run', { connectionId: tab.id, commandId, execute });
    tab.term.focus();
  } catch (err) {
    toast(errorMessage(err), 'error');
  }
}

/** Glisser une commande de la bibliothèque vers le terminal actif. */
function bindTerminalDropZone() {
  const area = el('terminal-area');
  const carriesCommand = (event) => Array.from(event.dataTransfer?.types ?? []).includes(DRAG_MIME);

  area.addEventListener('dragover', (event) => {
    if (!carriesCommand(event)) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = 'copy';
    area.classList.add('drop-target');
  });
  area.addEventListener('dragleave', (event) => {
    if (!area.contains(event.relatedTarget)) area.classList.remove('drop-target');
  });
  area.addEventListener('drop', (event) => {
    if (!carriesCommand(event)) return;
    event.preventDefault();
    area.classList.remove('drop-target');
    const commandId = Number(event.dataTransfer.getData(DRAG_MIME));
    if (!Number.isInteger(commandId)) return;
    runCommandById(commandId, event.ctrlKey || event.metaKey);
  });
  document.addEventListener('dragend', () => area.classList.remove('drop-target'));
}

function folderSelect(folders, selectedId = null, excludeId = null, noneLabel = 'Aucun dossier') {
  const select = document.createElement('select');
  const none = document.createElement('option');
  none.value = '';
  none.textContent = noneLabel;
  select.appendChild(none);
  for (const opt of folderOptions(folders, excludeId)) {
    const option = document.createElement('option');
    option.value = String(opt.id);
    option.textContent = `${'\u00A0\u00A0'.repeat(opt.depth)}${opt.label}`;
    select.appendChild(option);
  }
  select.value = selectedId != null ? String(selectedId) : '';
  return select;
}

function openCommandModal(existing = null) {
  const isEdit = Boolean(existing);
  const form = document.createElement('form');
  form.noValidate = true;

  const titleInput = textInput('text', existing?.title ?? '', 'Voir les IP');
  const bodyInput = document.createElement('textarea');
  bodyInput.className = 'mono';
  bodyInput.rows = 3;
  bodyInput.value = existing?.body ?? '';
  bodyInput.placeholder = 'ip -br a';
  bodyInput.spellcheck = false;
  const descInput = document.createElement('textarea');
  descInput.rows = 2;
  descInput.value = existing?.description ?? '';
  descInput.placeholder = 'Optionnel';
  const selectedFolder = existing?.folderId ?? null;
  const folderSel = folderSelect(state.library.folders, selectedFolder);
  const tagsInput = textInput('text', existing ? existing.tags.join(', ') : '', 'réseau, docker, urgent');
  tagsInput.spellcheck = false;

  form.append(
    field('Titre', titleInput),
    field('Commande', bodyInput, 'Une seule ligne. Utilisez ; ou && pour enchaîner.'),
    field('Description', descInput),
    field('Dossier', folderSel),
    field('Tags', tagsInput, 'Séparés par des virgules ou des espaces.'),
  );

  const errorBox = document.createElement('div');
  errorBox.className = 'form-error';
  form.appendChild(errorBox);

  const actions = [];
  if (isEdit) {
    actions.push({ label: 'Supprimer', kind: 'danger', onClick: () => deleteCommand(existing, () => modal.close()) });
    actions.push({ spacer: true });
  }
  actions.push({ label: 'Annuler', kind: 'ghost', onClick: () => modal.close() });
  actions.push({ label: 'Enregistrer', kind: 'primary', onClick: () => submit() });

  const modal = openModal({ title: isEdit ? 'Modifier la commande' : 'Nouvelle commande', content: form, actions, wide: true });
  form.addEventListener('submit', (event) => {
    event.preventDefault();
    submit();
  });

  async function submit() {
    errorBox.textContent = '';
    if (/[\r\n]/.test(bodyInput.value)) {
      errorBox.textContent = 'La commande doit tenir sur une seule ligne.';
      bodyInput.focus();
      return;
    }
    const input = {
      id: existing?.id ?? null,
      title: titleInput.value,
      body: bodyInput.value,
      description: descInput.value,
      folderId: folderSel.value ? Number(folderSel.value) : null,
      tags: parseTags(tagsInput.value),
    };
    try {
      await invoke('save_command', { input });
      await refreshLibrary();
      modal.close();
      toast('Commande enregistrée', 'success');
    } catch (err) {
      errorBox.textContent = errorMessage(err);
    }
  }
}

function openFolderModal(existing = null, parentId = null) {
  const isEdit = Boolean(existing);
  const form = document.createElement('form');
  form.noValidate = true;
  const nameInput = textInput('text', existing?.name ?? '', 'Réseau');
  form.appendChild(field('Nom', nameInput));

  let parentSel = null;
  if (isEdit) {
    parentSel = folderSelect(state.library.folders, existing.parentId ?? null, existing.id, 'Racine');
    form.appendChild(field('Dossier parent', parentSel));
  }

  const errorBox = document.createElement('div');
  errorBox.className = 'form-error';
  form.appendChild(errorBox);

  const actions = [];
  if (isEdit) {
    actions.push({ label: 'Supprimer', kind: 'danger', onClick: () => deleteFolder(existing, () => modal.close()) });
    actions.push({ spacer: true });
  }
  actions.push({ label: 'Annuler', kind: 'ghost', onClick: () => modal.close() });
  actions.push({ label: 'Enregistrer', kind: 'primary', onClick: () => submit() });

  const modal = openModal({
    title: isEdit ? 'Modifier le dossier' : (parentId != null ? 'Nouveau sous-dossier' : 'Nouveau dossier'),
    content: form,
    actions,
  });
  form.addEventListener('submit', (event) => {
    event.preventDefault();
    submit();
  });

  async function submit() {
    errorBox.textContent = '';
    const folder = {
      id: existing?.id ?? null,
      name: nameInput.value,
      parentId: isEdit ? (parentSel.value ? Number(parentSel.value) : null) : parentId,
    };
    try {
      await invoke('save_folder', { folder });
      await refreshLibrary();
      modal.close();
      toast('Dossier enregistré', 'success');
    } catch (err) {
      errorBox.textContent = errorMessage(err);
    }
  }
}

async function deleteFolder(folder, after = null) {
  const ok = await confirmDialog({
    title: 'Supprimer le dossier',
    message: `Supprimer le dossier « ${folder.name} » ? Les commandes et sous-dossiers qu'il contient seront déplacés d'un niveau au-dessus.`,
    confirmLabel: 'Supprimer',
  });
  if (!ok) return;
  try {
    await invoke('delete_folder', { id: folder.id });
    state.expandedFolders.delete(folder.id);
    await refreshLibrary();
    after?.();
    toast('Dossier supprimé', 'success');
  } catch (err) {
    toast(errorMessage(err), 'error', 6000);
  }
}

async function deleteCommand(cmd, after = null) {
  const ok = await confirmDialog({
    title: 'Supprimer la commande',
    message: `Supprimer définitivement la commande « ${cmd.title} » ?`,
    confirmLabel: 'Supprimer',
  });
  if (!ok) return;
  try {
    await invoke('delete_command', { id: cmd.id });
    await refreshLibrary();
    after?.();
    toast('Commande supprimée', 'success');
  } catch (err) {
    toast(errorMessage(err), 'error');
  }
}

async function duplicateCommand(cmd) {
  try {
    await invoke('duplicate_command', { id: cmd.id });
    await refreshLibrary();
    toast('Commande dupliquée', 'success');
  } catch (err) {
    toast(errorMessage(err), 'error');
  }
}

function moveCommand(cmd) {
  return new Promise((resolve) => {
    let done = false;
    const finish = (value) => {
      if (!done) {
        done = true;
        resolve(value);
      }
    };

    const form = document.createElement('form');
    form.noValidate = true;
    const select = folderSelect(state.library.folders, cmd.folderId ?? null, null, 'Aucun dossier (racine)');
    form.appendChild(field('Dossier de destination', select));
    const errorBox = document.createElement('div');
    errorBox.className = 'form-error';
    form.appendChild(errorBox);

    const modal = openModal({
      title: 'Déplacer vers…',
      content: form,
      onClose: () => finish(false),
      actions: [
        { label: 'Annuler', kind: 'ghost', onClick: () => { finish(false); modal.close(); } },
        { label: 'Déplacer', kind: 'primary', onClick: () => submit() },
      ],
    });
    form.addEventListener('submit', (event) => {
      event.preventDefault();
      submit();
    });

    async function submit() {
      try {
        await invoke('save_command', {
          input: {
            id: cmd.id,
            title: cmd.title,
            body: cmd.body,
            description: cmd.description,
            folderId: select.value ? Number(select.value) : null,
            tags: cmd.tags,
          },
        });
        await refreshLibrary();
        finish(true);
        modal.close();
        toast('Commande déplacée', 'success');
      } catch (err) {
        errorBox.textContent = errorMessage(err);
      }
    }
  });
}

// ---------- Démarrage ----------

function bindGlobalUi() {
  el('btn-new-session').addEventListener('click', () => openSessionModal());
  el('welcome-new-session').addEventListener('click', () => openSessionModal());
  el('btn-new-command').addEventListener('click', () => openCommandModal());
  el('btn-new-folder').addEventListener('click', () => openFolderModal());
  el('btn-capture-console').addEventListener('click', () => captureActiveConsole());
  el('btn-library-menu').addEventListener('click', (event) => {
    event.stopPropagation();
    const rect = event.currentTarget.getBoundingClientRect();
    showContextMenu(rect.left, rect.bottom + 4, [
      {
        label: `${state.settings.directExecute ? '✓ ' : ''}Exécution directe au clic`,
        onClick: () => toggleDirectExecute(),
      },
    ]);
  });

  el('filter-favorites').addEventListener('click', () => {
    state.filter.favoritesOnly = !state.filter.favoritesOnly;
    refreshLibrary();
  });
  el('btn-clear-filters').addEventListener('click', () => {
    resetFilters();
    refreshLibrary();
  });
  el('command-search').addEventListener('input', (event) => {
    const value = event.target.value;
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => {
      state.filter.search = value;
      refreshLibrary();
    }, 120);
  });

  document.addEventListener('keydown', (event) => {
    const ctrl = event.ctrlKey || event.metaKey;
    const key = event.key.toLowerCase();
    if (event.key === 'Escape') {
      if (!el('context-menu').hidden) {
        hideContextMenu();
        return;
      }
      const top = modalStack[modalStack.length - 1];
      if (top && top.dismissible) {
        event.preventDefault();
        top.close();
      }
      return;
    }
    if (ctrl && !event.shiftKey && key === 'f') {
      event.preventDefault();
      const input = el('command-search');
      input.focus();
      input.select();
      return;
    }
    if (ctrl && event.shiftKey && key === 'n') {
      event.preventDefault();
      openCommandModal();
      return;
    }
    if (ctrl && event.shiftKey && key === 's') {
      event.preventDefault();
      openSessionModal();
    }
  });
  document.addEventListener('mousedown', (event) => {
    const menu = el('context-menu');
    if (!menu.hidden && !menu.contains(event.target)) hideContextMenu();
  });
  window.addEventListener('blur', hideContextMenu);
  window.addEventListener('resize', hideContextMenu);
}

async function boot() {
  loadSettings();
  bindGlobalUi();
  bindTerminalDropZone();
  try {
    await bindSshEvents();
  } catch (err) {
    console.error('Écoute des événements SSH impossible', err);
  }
  await refreshSessions();
  await refreshLibrary();
  updateInteractionHints();
}

boot();
