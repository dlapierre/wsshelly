# WSShelly — Conception

Date : 2026-12-17
Statut : en attente d'approbation

## Intention

WSShelly est une application de bureau Windows pour administrer des VM Linux en SSH :
enregistrer des sessions (hôte/IP, port, utilisateur, mot de passe), ouvrir un vrai
terminal interactif sur chacune, et lancer en un clic des commandes enregistrées et
rangées logiquement (dossiers, tags, favoris, recherche).

L'utilisateur veut gagner du temps sur les tâches répétitives d'administration sans
sacrifier la sécurité : les mots de passe sont stockés, mais chiffrés par Windows, et
la connexion SSH vérifie l'identité du serveur.

## Objectifs

- Gérer des sessions : créer, modifier, dupliquer, supprimer (nom, hôte, port 22 par
  défaut, utilisateur, mot de passe, note).
- Se connecter en SSH par mot de passe et obtenir un terminal interactif complet
  (couleurs, sudo, vim, redimensionnement) dans une fenêtre native Windows.
- Ouvrir plusieurs sessions en parallèle dans des onglets.
- Bibliothèque de commandes : titre, contenu, description optionnelle, dossier, tags,
  favori.
- Ranger les commandes dans une arborescence de dossiers libre, avec tags transversaux,
  favoris et recherche instantanée (titre, contenu, description, tag, dossier).
- Exécuter une commande enregistrée dans la session active : clic = envoi + Entrée ;
  Ctrl+clic (ou bouton « Insérer ») = insertion sans exécution.
- Une commande enregistrée tient sur une seule ligne : les retours à la ligne sont
  refusés à l'enregistrement (l'utilisateur les remplace par `;` ou `&&`).
- Sécurité : mots de passe chiffrés DPAPI, jamais renvoyés à l'interface, vérification
  de la clé d'hôte SSH, aucune ressource distante chargée par l'interface.

## Non-objectifs

- Pas de SFTP, tunnels/port forwarding, agent SSH, ni authentification par clé privée
  (mot de passe uniquement, comme demandé).
- Pas d'exécution d'une commande sur plusieurs VM à la fois.
- Pas de synchronisation/partage entre postes, pas d'import/export, pas de comptes
  multiples : l'application sert le compte Windows courant.
- Pas de commandes pré-remplies : la bibliothèque démarre vide.
- Pas de signature de code ni de publication sur le Microsoft Store.

## Contraintes

- Windows 10/11 x64 ; WebView2 déjà installé (version 159 constatée).
- Rust + Tauri v2, interface HTML/CSS/JS avec xterm.js embarqué (fichiers locaux, aucun
  CDN, aucun bundler frontend).
- Machine de développement : ni Rust ni éditeur de liens installés. Rustup s'installe
  via winget sans admin. Compte dans le groupe Administrateurs : VS Build Tools
  (chaîne MSVC, support officiel Tauri) s'installe avec une confirmation UAC. Repli si
  UAC refusé : MinGW-w64 portable + cible `x86_64-pc-windows-gnu`.
- Données locales dans `%APPDATA%\WSShelly\` : `wsshelly.db` (SQLite).

## Approches envisagées

1. **Python local (FastAPI + paramiko + pywebview + xterm.js)** — rapide à produire,
   mais exige Python et des paquets pip sur chaque poste ; distribution moins propre.
2. **Electron + ssh2** — tout en JavaScript, mais ~200 Mo de dépendances npm et
   redondant avec WebView2 déjà présent.
3. **Rust + Tauri v2 (retenue)** — binaire autonome, WebView2 déjà là, vrai terminal
   via xterm.js, SSH par `russh` (pur Rust), DPAPI par le crate `windows`, stockage
   SQLite par `rusqlite`. Choisie par l'utilisateur.

## Architecture

```
D:\WSShelly\
  docs\superpowers\specs\   documents de conception et plans
  src\                      frontend statique (index.html, app.js, styles.css, vendor\xterm…)
  src-tauri\                backend Rust (crate wsshelly)
    src\main.rs             point d'entrée
    src\lib.rs              montage Tauri, état partagé, commandes exposées
    src\secrets.rs          DPAPI (CryptProtectData / CryptUnprotectData)
    src\store.rs            SQLite : schéma, migrations, CRUD, recherche
    src\ssh.rs              client russh : connexion, auth, PTY, events, known_hosts
    src\commands.rs         logique bibliothèque (dossiers, commandes, tags, filtre)
    tauri.conf.json, capabilities\, icons\
```

### Backend (Rust)

- **secrets.rs** : chiffre un secret avec `CryptProtectData` (portée utilisateur
  Windows courant, `CRYPTPROTECT_UI_FORBIDDEN`, entropie applicative fixe) et le
  déchiffre avec `CryptUnprotectData`. Retourne un `Vec<u8>` stocké en BLOB.
- **store.rs** : SQLite via `rusqlite` (feature `bundled`), schéma ci-dessous,
  requêtes paramétrées uniquement. Ouvre/crée la base au démarrage dans
  `%APPDATA%\WSShelly\`.
- **ssh.rs** : une tâche tokio par session connectée. Connexion TCP, handshake russh,
  vérification de la clé d'hôte, authentification par mot de passe (repli
  keyboard-interactive avec le même mot de passe si le serveur l'exige), ouverture
  d'un channel avec PTY (`xterm-256color`, taille initiale du terminal) et shell.
  Les octets reçus sont émis vers le frontend via l'événement Tauri `ssh://data`
  (identifiant de session + base64) ; la fermeture via `ssh://closed`. Les entrées
  clavier et les redimensionnements arrivent par commandes Tauri.
- **commands.rs** : CRUD dossiers, commandes, tags ; filtre combinant recherche texte,
  dossier (sous-dossiers inclus), tag et favoris.
- **lib.rs** : état partagé `Mutex<HashMap<SessionId, SshHandle>>` ; commandes Tauri
  exposées (voir Flux clés).

### Frontend (statique)

- `index.html` + `app.js` + `styles.css` en JavaScript vanilla ; xterm.js et
  l'addon-fit copiés dans `src/vendor/xterm/` (récupérés une fois depuis npm, puis
  servis localement). Accès aux API Tauri via `window.__TAURI__` (`withGlobalTauri`),
  donc aucun build frontend.
- Thème sombre sobre, interface en français.

### Dépendances Rust

`tauri` 2, `russh` (client SSH), `tokio`, `rusqlite` (bundled), `windows` (DPAPI),
`serde` / `serde_json`, `base64`, `zeroize`, `thiserror`. Aucun plugin Tauri
supplémentaire (pas de shell, pas de fs, pas de http).

## Modèle de données

```sql
sessions(
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  host TEXT NOT NULL,
  port INTEGER NOT NULL DEFAULT 22,
  username TEXT NOT NULL,
  password_enc BLOB NULL,          -- chiffré DPAPI ; NULL = pas de mot de passe enregistré
  note TEXT NOT NULL DEFAULT '',
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL
)
folders(
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  parent_id INTEGER NULL REFERENCES folders(id)
)
commands(
  id INTEGER PRIMARY KEY,
  title TEXT NOT NULL,
  body TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  folder_id INTEGER NULL REFERENCES folders(id),
  favorite INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL
)
tags(id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE COLLATE NOCASE)
command_tags(command_id INTEGER NOT NULL REFERENCES commands(id) ON DELETE CASCADE,
             tag_id INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
             PRIMARY KEY(command_id, tag_id))
known_hosts(host TEXT NOT NULL, port INTEGER NOT NULL, key_type TEXT NOT NULL,
            fingerprint TEXT NOT NULL, PRIMARY KEY(host, port))
```

Règles :

- Supprimer un dossier ne supprime pas ses commandes : ses commandes et ses
  sous-dossiers directs remontent dans le dossier parent du dossier supprimé (à la
  racine s'il était à la racine). Interdit de créer un cycle.
- Supprimer une commande supprime ses liens de tags ; les tags orphelins sont purgés.
- Un nom de dossier peut être réutilisé ailleurs dans l'arbre ; dans un même parent,
  les noms sont uniques (insensible à la casse). Si un déplacement ou la remontée de
  sous-dossiers après suppression d'un parent provoque une collision de noms,
  l'opération est refusée en bloc avec un message explicite (« Un dossier “X” existe
  déjà à cet emplacement ») ; rien n'est modifié.
- Le contenu d'une commande (`body`) est non vide et sans retour à la ligne (`\n` ou
  `\r`) ; le backend le refuse, l'interface l'explique à la saisie. Le titre est
  obligatoire.
- Un nom de session n'a pas de contrainte d'unicité bloquante.

## Organisation et recherche des commandes

- **Dossiers** : arborescence libre sur plusieurs niveaux (ex. Réseau, Docker, Système,
  Maintenance), créés/renommés/déplacés/supprimés depuis la bibliothèque.
- **Tags** : libellés transversaux (ex. `#réseau`, `#urgent`) affichés et filtrables.
- **Favoris** : étoile pour regrouper les commandes les plus utilisées.
- **Recherche instantanée** : filtre sur titre, contenu, description, tags et nom du
  dossier. Se combine avec le dossier sélectionné (sous-dossiers inclus), le tag
  actif et le filtre favoris.
- Tri : favoris d'abord puis alphabétique ; dossiers par ordre alphabétique.

## Interface (esquisse)

```
┌──────────────────────────────────────────────────────────────────┐
│ WSShelly                                              —  □  ×    │
├──────────────────┬───────────────────────────────────────────────┤
│ SESSIONS     [+] │ [prod-web-1 ×] [db-02 ×]                      │
│ ● prod-web-1     │ ┌───────────────────────────────────────────┐ │
│   db-02          │ │ david@prod-web-1:~$ ip a                  │ │
│                  │ │ 1: lo: <LOOPBACK,UP,LOWER_UP> ...         │ │
│ COMMANDES    [+] │ │                                           │ │
│ 🔍 rechercher    │ │                                           │ │
│ ▾ Réseau         │ └───────────────────────────────────────────┘ │
│   ip a           │                                               │
│   ss -tulpn      │                                               │
│ ▾ Docker         │                                               │
│   ★ docker ps    │                                               │
│ Filtres: #réseau │                                               │
├──────────────────┴───────────────────────────────────────────────┤
│ ● prod-web-1 · david@10.0.0.5:22 · connecté                      │
└──────────────────────────────────────────────────────────────────┘
```

- Clic gauche sur une commande : envoie le texte + Entrée dans le terminal de la
  session active. Ctrl+clic ou bouton « Insérer » : envoie le texte sans Entrée.
- Clic droit sur une commande : Modifier, Dupliquer, Déplacer vers…, Supprimer.
- Sans session active connectée, un clic sur une commande affiche un message dans la
  barre d'état et n'envoie rien.
- Formulaires d'édition en panneau latéral ou modale (session, commande, dossier).
  Le mot de passe d'une session n'est jamais réaffiché : champ vide = inchangé,
  case « Supprimer le mot de passe enregistré ».

### Direction visuelle et UX (2026)

Exigence de l'utilisateur : sobre, classe, actuel 2026, UX efficace et agréable.

- **Palette** : sombre, gris graphite neutre (fond `#0E1013`, panneaux `#15181D`,
  surfaces surélevées `#1B1F26`, bordures blanches à 7 %), texte `#E8EAED`, texte
  secondaire `#8B929E`, un seul accent menthe douce `#6EE7B7` utilisé avec parcimonie
  (session connectée, onglet actif, focus), rouge `#F87171` pour le destructif,
  ambre `#FBBF24` pour les avertissements. Pas de dégradés, pas de néon.
- **Typographie** : interface en `Segoe UI Variable Text` / `Segoe UI` ; terminal et
  contenus de commandes en `Cascadia Mono` / `Consolas`. Titres de section en petites
  capitales espacées, 11 px, couleur secondaire.
- **Formes** : coins arrondis 8–12 px, bordures 1 px, ombres douces, espacements
  généreux et réguliers, transitions de 120–160 ms, icônes SVG au trait fin (1,5 px),
  barres de défilement fines et discrètes.
- **Hiérarchie** : barre latérale de 300 px (Sessions en haut, Commandes en dessous),
  zone terminal avec onglets, barre d'état de 28 px. Le terminal est le héros visuel :
  fond identique au fond général, padding confortable, thème xterm assorti à la palette.
- **Efficacité** : recherche de commandes toujours à portée (Ctrl+F), création rapide
  (bouton + en tête de section, Ctrl+Maj+N pour une commande, Ctrl+Maj+S pour une
  session), Échap ferme tout éditeur, Entrée valide, clic sur commande = exécution
  immédiate avec retour visuel dans le terminal, infobulle et rappel discret
  « Clic : exécuter · Ctrl+clic : insérer ».
- **États** : états vides soignés avec une phrase et un bouton d'action, toasts
  discrets en bas à droite (3,5 s), confirmation pour les suppressions, états de
  survol/focus/actif visibles, focus clavier accessible (`:focus-visible`).
- **Langue** : interface entièrement en français, ton direct et professionnel.

## Flux clés

1. **Connexion** : clic sur une session → le backend déchiffre le mot de passe en
   mémoire, ouvre la connexion, vérifie la clé d'hôte, s'authentifie, ouvre le PTY et
   le shell. Un onglet terminal apparaît et reçoit les octets via `ssh://data`.
   - Session sans mot de passe enregistré (`password_enc = NULL`) : l'interface
     demande le mot de passe dans une boîte de dialogue avec la case « Enregistrer le
     mot de passe » (cochée par défaut) et le transmet à `ssh_connect` ; s'il est
     enregistré, il est chiffré puis stocké.
   - Clé d'hôte inconnue : le backend répond `host_key_unknown` avec l'empreinte
     SHA-256 ; l'interface demande confirmation ; si l'utilisateur accepte, la clé est
     mémorisée dans `known_hosts` et la connexion reprend (le mot de passe saisi
     éventuellement est transmis à nouveau, ou repris du stockage s'il a été
     enregistré).
   - Clé d'hôte différente de celle mémorisée : connexion refusée avec l'empreinte
     attendue et l'empreinte reçue. L'utilisateur peut « oublier » la clé depuis
     l'édition de la session, puis se reconnecter.
2. **Saisie clavier** : xterm.js envoie le texte via `ssh_send(session_id, data)`
   (base64) ; le backend l'écrit dans le channel. Redimensionnement →
   `ssh_resize(session_id, cols, rows)`.
3. **Exécution d'une commande** : clic → `ssh_run(session_id, command_id, execute)` ;
   le backend lit le contenu de la commande en base et écrit `body + "\r"` (si
   `execute`) ou `body` (si insertion) dans le channel. Le contenu étant garanti sur
   une seule ligne, l'insertion ne déclenche jamais d'exécution. Si la session n'est
   pas connectée, erreur explicite. En mode insertion, l'utilisateur peut ainsi
   relire/modifier la commande dans le terminal avant de valider.
4. **Déconnexion** : fermeture du channel et de la connexion, arrêt de la tâche,
   événement `ssh://closed`, onglet fermé.

## Sécurité

- **Mots de passe** : chiffrés par DPAPI en mode utilisateur courant ; stockés en BLOB.
  Déchiffrés seulement dans le backend, au moment de la connexion, puis remis à zéro
  en mémoire autant que possible (`zeroize`). L'API frontend n'expose jamais un mot de
  passe : uniquement `has_password: bool`. Les erreurs et journaux ne contiennent ni
  mot de passe ni contenu de commande.
- **Clé d'hôte SSH** : vérification systématique. Première connexion = confiance sur
  présentation (l'empreinte est montrée avant d'accepter) ; tout changement ultérieur
  est bloquant par défaut.
- **Surface Tauri** : CSP stricte (`default-src 'self'`, pas de sources distantes),
  capacités minimales (core par défaut + événements), pas de plugin shell/fs/http.
  Le frontend ne peut qu'appeler les commandes Tauri listées ci-dessous.
- **Injection** : requêtes SQL paramétrées ; aucune commande shell locale. Les
  commandes de la bibliothèque sont envoyées telles quelles au shell distant, ce qui
  est la fonction du produit ; l'envoi est toujours déclenché par une action explicite
  de l'utilisateur (jamais à la connexion).
- **Données locales** : `%APPDATA%\WSShelly\wsshelly.db` hérite des ACL du profil
  utilisateur. Aucune télémétrie, aucun appel réseau autre que les connexions SSH
  demandées.

## Commandes Tauri exposées

- Sessions : `list_sessions`, `save_session` (création/modif, mot de passe optionnel),
  `delete_session`.
- SSH : `ssh_connect(session_id, accept_host_key: bool, password: Option<String>,
  remember_password: bool)`, `ssh_disconnect`,
  `ssh_send`, `ssh_resize`, `ssh_run(session_id, command_id, execute)`,
  `forget_host_key(session_id)`.
- Bibliothèque : `list_library(filter)` (arbre dossiers + commandes filtrées),
  `save_folder`, `delete_folder`, `save_command`, `delete_command`,
  `duplicate_command`, `set_favorite`.
- Événements backend → frontend : `ssh://data`, `ssh://closed`, `ssh://state`.

## Tests et vérification

- `cargo test` :
  - `secrets` : aller-retour DPAPI (chiffré ≠ clair, déchiffré = clair).
  - `store` : CRUD sessions/dossiers/commandes/tags, remontée à la racine à la
    suppression d'un dossier, refus de cycle, refus en bloc des collisions de noms de
    dossiers, purge des tags orphelins, refus des contenus multi-lignes ou vides,
    recherche et filtres combinés.
  - `ssh` : serveur russh de test en boucle locale (auth par mot de passe, clé d'hôte
    générée) ; connexion de l'app (mot de passe stocké ou fourni à la volée),
    exécution d'une commande, réception de la sortie, refus si la clé d'hôte change,
    acceptation et mémorisation à la première connexion.
  - `commands` (logique d'exécution) : `ssh_run` avec `execute=true/false` écrit
    `body + "\r"` / `body`, et échoue proprement si la session n'est pas connectée.
- Frontend : logique pure (filtre/recherche, formatage d'envoi) testée avec le lanceur
  de tests intégré à Node (`node --test`) ; le reste vérifié manuellement dans la
  fenêtre Tauri.
- Vérification finale : `cargo test`, `npx tauri build` (production d'un `.exe`
  autonome dans `src-tauri/target/release/`), lancement réel de l'application et
  parcours manuel : créer une session, se connecter, exécuter une commande, ranger,
  rechercher, fermer/relancer (données conservées).

## Distribution et documentation

- README en français : prérequis de build, commandes de build et de lancement,
  emplacement des données, fonctionnement de la sécurité, limites connues.
- Livrable : le `.exe` compilé en mode release, lançable sans installation.

## Ce qui reste à décider par le constructeur

- Versions exactes des crates et détails d'API russh (callback de vérification de clé
  d'hôte, requêtes PTY, fallback keyboard-interactive).
- Chaîne d'outils : MSVC via UAC, sinon MinGW-w64 portable + cible GNU.
- Découpage fin des modules et détail visuel (espacements, icônes, raccourcis
  clavier : Ctrl+F pour la recherche, Échap pour fermer un éditeur).
