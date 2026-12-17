# WSShelly

Application de bureau Windows pour administrer des VM Linux en SSH : sessions
enregistrées (hôte/IP, port, utilisateur, mot de passe chiffré), terminal interactif
multi-onglets, et bibliothèque de commandes prêtes à l'emploi rangées en dossiers,
tags et favoris, exécutables d'un clic.

Rust + Tauri v2 · WebView2 · xterm.js embarqué · SQLite · chiffrement DPAPI · aucune
ressource distante.

## Sommaire

- [Fonctionnalités](#fonctionnalités)
- [Sécurité](#sécurité)
- [Téléchargement (release GitHub)](#téléchargement-release-github)
- [Prérequis de build](#prérequis-de-build)
- [Build et lancement](#build-et-lancement)
- [Tests](#tests)
- [Utilisation](#utilisation)
- [Données](#données)
- [Développement](#développement)
- [Dépannage](#dépannage)
- [Limites connues](#limites-connues)
- [Documentation](#documentation)

## Fonctionnalités

- **Sessions** : créer, modifier, dupliquer, supprimer une session (nom, hôte, port 22
  par défaut, utilisateur, mot de passe, note). Plusieurs sessions ouvertes en parallèle
  dans des onglets.
- **Terminal** : vrai terminal interactif (xterm.js) — couleurs, `sudo`, `vim`,
  redimensionnement automatique.
- **Bibliothèque de commandes** :
  - commandes sur **une seule ligne** (les retours à la ligne sont refusés ;
    enchaînez avec `;` ou `&&`), avec titre, description, dossier, tags et favori ;
  - **dossiers** en arborescence libre (plusieurs niveaux), **tags** transversaux,
    **favoris**, **recherche instantanée** (titre, contenu, description, tag, dossier) ;
  - filtre par dossier (sous-dossiers inclus), par tag et par favoris, combinables
    avec la recherche.
- **Exécution** : dans le terminal de la session active,
  - **clic** sur une commande → envoi + Entrée (exécution) ;
  - **Ctrl+clic** (ou bouton « Insérer ») → insertion sans exécution, à relire avant
    de valider avec Entrée.
- Interface entièrement en français, thème sombre sobre.

## Sécurité

- **Mots de passe** : chiffrés par **DPAPI** (portée utilisateur Windows courant,
  entropie applicative) et stockés en BLOB dans la base locale. Ils ne sont **jamais**
  renvoyés à l'interface (seul un indicateur « mot de passe enregistré » l'est) et ne
  figurent ni dans les erreurs ni dans les journaux. Ils ne sont déchiffrés qu'au
  moment de la connexion, puis remis à zéro en mémoire (`zeroize`) autant que possible.
  Un mot de passe saisi dans la boîte de dialogue n'est mémorisé qu'après une connexion
  réussie (une faute de frappe ou une clé d'hôte refusée n'écrase pas le mot de passe
  enregistré).
  - *Limite connue* : comme pour tout stockage DPAPI sans mot de passe maître, un
    programme s'exécutant sous votre session Windows ouverte peut déchiffrer ces
    secrets. DPAPI protège des autres comptes Windows et d'une copie du disque.
- **Clé d'hôte SSH** : vérifiée à chaque connexion. Première connexion : l'empreinte
  SHA-256 est affichée et doit être acceptée explicitement (confiance sur présentation).
  Si la clé change ensuite, la connexion est refusée et les empreintes attendue/reçue
  sont montrées. Pour un changement légitime (VM réinstallée), utilisez « Oublier la
  clé d'hôte » dans l'édition de la session.
- **Surface applicative** : CSP stricte (`default-src 'self'`, aucune source distante),
  aucune ressource CDN (xterm.js est embarqué), aucun plugin Tauri shell/fs/http —
  seules les commandes listées dans le code Rust sont appelées par l'interface.
- **Données utilisateur** : rendues dans l'interface via `textContent` (pas
  d'injection HTML). Requêtes SQL paramétrées. Aucune commande n'est exécutée
  automatiquement à la connexion : chaque envoi vient d'une action explicite.
- **Données locales** : `%APPDATA%\WSShelly\wsshelly.db` (SQLite), protégé par les
  ACL de votre profil Windows. Aucune télémétrie ; seul réseau : les connexions SSH
  que vous demandez.

## Téléchargement (release GitHub)

Les versions prêtes à l'emploi sont publiées sur la page
[Releases](https://github.com/dlapierre/wsshelly/releases) :

- **`wsshelly.exe`** — exécutable Windows 10/11 x64 **autonome** (13,9 Mo, aucune DLL ni
  installation requise depuis la v0.1.1) : téléchargez-le et lancez-le.
- `wsshelly.exe.sha256` — empreinte SHA-256 pour vérifier le téléchargement :
  `Get-FileHash .\wsshelly.exe -Algorithm SHA256`.

Prérequis : Windows 10/11 x64 avec le WebView2 Runtime (présent par défaut sur
Windows 11 et Windows 10 à jour ; sinon installez-le depuis le site Microsoft).

### Avertissement Windows « application non fiable » (SmartScreen)

L'exécutable n'est **pas signé numériquement** (un certificat de signature de code
Authenticode est payant). Sur un PC où le fichier vient d'être téléchargé, SmartScreen
affiche donc « Windows a protégé votre ordinateur » au premier lancement. C'est un
avertissement de réputation, pas un virus détecté.

Pour lancer l'application :

- cliquez sur **Informations complémentaires** puis **Exécuter quand même** ; ou
- retirez la marque « téléchargé depuis Internet » du fichier : clic droit →
  **Propriétés** → cochez **Débloquer** → OK, ou en PowerShell
  `Unblock-File .\wsshelly.exe` (SmartScreen ne redemande plus pour ce fichier).

Pour supprimer l'avertissement à la source pour tous les utilisateurs, il faut signer
l'exécutable avec un certificat de signature de code reconnu (certificat OV/EV ou
service de signature de code dans le cloud, par exemple Azure Trusted Signing), puis
publier l'exécutable signé.

### Si vous compilez vous-même avec MinGW (repli sans Visual Studio)

Les exécutables compilés avec la chaîne GNU/MinGW lient `WebView2Loader.dll`
dynamiquement : il faut copier `WebView2Loader.dll` (produit dans
`src-tauri/target/release/`) **dans le même dossier** que `wsshelly.exe`, sinon
Windows affiche « Impossible d'exécuter le code, car WebView2Loader.dll est
introuvable ». Les versions officielles publiées ici sont compilées avec MSVC et
n'ont pas ce problème.

## Prérequis de build

- Windows 10/11 x64, WebView2 Runtime (présent par défaut sur Windows 11 et Windows 10
  à jour).
- Rust stable (`rustup`, <https://rustup.rs>).
- Un éditeur de liens :
  - **recommandé** : Visual Studio Build Tools avec la charge de travail
    « Développement Desktop en C++ » (toolchain `stable-x86_64-pc-windows-msvc`) ;
  - **repli sans droits admin** : MinGW-w64 portable (UCRT) + toolchain
    `stable-x86_64-pc-windows-gnu`, `mingw64\bin` dans le `PATH`, et un fichier local
    non versionné `src-tauri/.cargo/config.toml` (voir [Dépannage](#dépannage)).
- Node.js 20+ (uniquement pour la CLI Tauri `@tauri-apps/cli` et les tests frontend).

## Build et lancement

```powershell
npm install
npx tauri build
```

L'exécutable autonome est produit dans `src-tauri/target/release/wsshelly.exe` et se
lance sans installation.

Développement : `npx tauri dev`.

## Tests

```powershell
cd src-tauri; cargo test        # backend : DPAPI, SQLite, bibliothèque, SSH loopback (31 tests)
cd ..; npm test                 # frontend : helpers purs, contrat Rust↔JS, câblage app.js (15 tests, node --test)
```

- Les tests SSH démarrent un vrai serveur russh en boucle locale (authentification par
  mot de passe, clé d'hôte générée) : clé inconnue, acceptation, clé connue, clé
  modifiée, mauvais mot de passe, flux d'octets bruts, insertion/exécution, déconnexion,
  génération de connexion face à un `Closed` retardé.
- Côté frontend, `tests/frontend/contract.test.mjs` vérifie statiquement que chaque
  `invoke('…', args)` fournit exactement les arguments requis par sa commande Tauri, et
  `tests/frontend/app-wiring.test.mjs` garde les points sensibles de `src/app.js`
  (taille du PTY, gardes clavier, duplication de session).

## Utilisation

1. **Nouvelle session** (bouton `+` de la section Sessions, `Ctrl+Maj+S`, ou le bouton
   de l'écran d'accueil) : renseignez nom, hôte, port, utilisateur, mot de passe.
2. Cliquez la session dans la liste : la connexion s'ouvre dans un onglet. Sans mot
   de passe enregistré, il est demandé (case « Enregistrer le mot de passe » cochée
   par défaut). À la première connexion, vérifiez l'empreinte de la clé d'hôte.
3. **Commandes** : créez des dossiers (`+` dossier) et des commandes (`+` commande,
   `Ctrl+Maj+N`). Rangez-les dans un dossier, donnez-leur des tags
   (`réseau, docker`), marquez les plus utiles en favoris (★).
4. Cliquez une commande : elle s'exécute dans la session active. `Ctrl+clic` l'insère
   seulement dans le terminal. Clic droit (ou bouton `⋯`) : Exécuter, Insérer,
   Modifier, Dupliquer, Déplacer vers…, Supprimer.
5. Recherchez avec `Ctrl+F` ; filtrez par dossier, tag ou favoris ; « Effacer les
   filtres » remet tout à zéro. `Échap` ferme un éditeur ou un menu.

### Raccourcis clavier

| Raccourci | Action |
|---|---|
| `Ctrl+F` | Focus sur la recherche de commandes |
| `Ctrl+Maj+N` | Nouvelle commande |
| `Ctrl+Maj+S` | Nouvelle session |
| `Échap` | Fermer le menu contextuel puis la modale du dessus |
| `Entrée` | Valider un formulaire / exécuter la commande ciblée au clavier |

## Données

- Base : `%APPDATA%\WSShelly\wsshelly.db` (sessions, mots de passe chiffrés, clés
  d'hôte connues, dossiers, commandes, tags).
- Supprimer ce fichier réinitialise l'application.

## Développement

### Structure du projet

```
WSShelly/
├─ src/                          frontend statique (aucun bundler)
│  ├─ index.html                 structure de l'interface
│  ├─ styles.css                 design system (tokens, composants, thèmes)
│  ├─ app.js                     état, rendu, événements Tauri, terminal xterm.js
│  ├─ lib.js                     fonctions pures testées sous Node
│  └─ vendor/xterm/              xterm.js 6.0 + addon-fit 0.11 embarqués
├─ src-tauri/                    backend Rust (crate wsshelly)
│  ├─ src/main.rs                point d'entrée binaire
│  ├─ src/lib.rs                 AppState, pont d'événements, commandes Tauri
│  ├─ src/error.rs               AppError sérialisé { code, detail }
│  ├─ src/secrets.rs             chiffrement / déchiffrement DPAPI
│  ├─ src/store.rs               SQLite : schéma, sessions, known_hosts
│  ├─ src/library.rs             dossiers, commandes, tags, recherche
│  ├─ src/ssh.rs                 client russh : connexion, PTY, shell, gestionnaire
│  ├─ capabilities/default.json  permissions Tauri minimales (core:default)
│  └─ tauri.conf.json            fenêtre, CSP, configuration
├─ tests/frontend/               tests node:test (helpers, contrat, câblage)
└─ docs/superpowers/             conception et plan d'implémentation
```

### Architecture

- Le **backend Rust** détient toutes les données et tous les secrets. Les commandes
  Tauri exposées à l'interface sont : sessions (`list_sessions`, `save_session`,
  `duplicate_session`, `delete_session`, `forget_host_key`), SSH (`ssh_connect`,
  `ssh_disconnect`, `ssh_send`, `ssh_resize`, `ssh_run`) et bibliothèque
  (`list_library`, `save_folder`, `delete_folder`, `save_command`, `delete_command`,
  `duplicate_command`, `set_favorite`).
- Le **terminal** circule en binaire : russh → `Vec<u8>` → base64 → événement
  `ssh://data` → `Uint8Array` → xterm.js. La saisie suit le chemin inverse
  (`ssh_send`). La fermeture est signalée par `ssh://closed`.
- Chaque connexion SSH porte une **génération** : les événements d'une connexion
  remplacée (même identifiant de session) sont ignorés par le pont, ce qui évite
  qu'un `Closed` retardé ne coupe la nouvelle connexion.
- Le **contrat JSON** entre Rust et JS est en `camelCase` partout.
- La bibliothèque SQLite (`sessions`, `folders`, `commands`, `tags`, `command_tags`,
  `known_hosts`) est créée au démarrage dans `%APPDATA%\WSShelly\wsshelly.db`.

### Modifier le code

1. Modifier le code concerné ; ajouter ou adapter le test correspondant.
2. `cd src-tauri; cargo test` puis `npm test`.
3. `npx tauri build` pour régénérer l'exécutable.

Les documents de conception et le plan d'implémentation détaillé (interfaces, tests,
décisions) sont dans [`docs/superpowers/`](docs/superpowers/).

## Dépannage

- **`link.exe not found` / erreur de liaison avec la toolchain MSVC** : installez
  Visual Studio Build Tools avec la charge de travail C++ (voir Prérequis), ou passez
  au repli MinGW ci-dessous. Les versions publiées officiellement sont compilées avec
  MSVC (WebView2Loader lié statiquement, exe autonome) ; la chaîne MSVC exige aussi
  que `russh` utilise le backend crypto `ring` (déjà configuré dans `Cargo.toml`,
  `aws-lc-rs` ayant besoin de NASM sous MSVC).
- **Repli MinGW-w64 (sans droits admin)** :
  1. téléchargez une archive winlibs MinGW-w64 x86_64 UCRT et extrayez-la (par ex.
     dans `%LOCALAPPDATA%\wsshelly-tools\mingw64`) ;
  2. `rustup toolchain install stable-x86_64-pc-windows-gnu` puis
     `rustup default stable-x86_64-pc-windows-gnu` ;
  3. ajoutez `…\mingw64\bin` et `%USERPROFILE%\.cargo\bin` au `PATH` ;
  4. créez `src-tauri/.cargo/config.toml` (ignoré par git) en adaptant les chemins :

     ```toml
     [target.x86_64-pc-windows-gnu]
     linker = "C:/Users/<vous>/AppData/Local/wsshelly-tools/mingw64/bin/x86_64-w64-mingw32-gcc.exe"
     ar = "C:/Users/<vous>/AppData/Local/wsshelly-tools/mingw64/bin/ar.exe"

     [env]
     CC_x86_64_pc_windows_gnu = "C:/Users/<vous>/AppData/Local/wsshelly-tools/mingw64/bin/x86_64-w64-mingw32-gcc.exe"
     AR_x86_64_pc_windows_gnu = "C:/Users/<vous>/AppData/Local/wsshelly-tools/mingw64/bin/ar.exe"
     ```

  Avec cette toolchain, `crate-type = ["rlib"]` est utilisé dans `src-tauri/Cargo.toml`
  (ld GNU échoue sur la cdylib du gabarit Tauri, inutile pour une application bureau).
  Un avertissement d'édition de liens `.rsrc merge failure` peut apparaître pendant
  les tests : sans conséquence.
- **« Impossible d'exécuter le code, car WebView2Loader.dll est introuvable »** :
  l'exécutable utilisé a été compilé avec MinGW et `WebView2Loader.dll` n'est pas dans
  son dossier (voir [la note MinGW](#si-vous-compilez-vous-même-avec-mingw-repli-sans-visual-studio)).
  Téléchargez la version officielle de la release (compilée avec MSVC, autonome).
- **La fenêtre s'ouvre mais reste blanche** : vérifiez que le WebView2 Runtime est
  installé (il l'est par défaut sur Windows 11 ; sinon installez-le depuis le site
  Microsoft).
- **« Authentification refusée par le serveur »** : le mot de passe enregistré n'est
  pas le bon ; modifiez la session pour saisir le bon mot de passe (ou cochez
  « Supprimer le mot de passe enregistré » pour qu'il soit redemandé).
- **« Clé d'hôte modifiée — connexion refusée »** : l'empreinte du serveur a changé.
  Vérifiez l'identité de la machine ; si le changement est légitime, « Oublier la clé
  d'hôte » depuis l'édition de la session.

## Limites connues

- Authentification par **mot de passe uniquement** (pas de clé privée SSH ni d'agent).
- Pas de SFTP, de tunnels/port forwarding, ni d'exécution sur plusieurs VM à la fois.
- Commandes **mono-ligne** uniquement.
- Application mono-poste, mono-utilisateur (compte Windows courant), sans
  synchronisation ni import/export.
- Les certificats de clé d'hôte ne sont pas pris en charge (clés publiques seules).
- Le repli clavier-interactif est implémenté mais n'a pas été testé contre un serveur
  réel (couvert indirectement par le flux mot de passe).
- Améliorations mineures différées après revue : voir les points listés dans le
  compte rendu de revue (déchiffrement superflu dans deux cas, fermeture du menu
  contextuel à la molette, minuterie de recherche, tri des commandes avec le collateur
  français, raccourcis globaux pendant une modale).

## Documentation

- [Conception](docs/superpowers/specs/2026-12-17-wsshelly-design.md) : intention,
  objectifs, sécurité, modèle de données, interface, direction visuelle.
- [Plan d'implémentation](docs/superpowers/plans/2026-12-17-wsshelly.md) : tâches,
  interfaces exactes, tests et critères de vérification.
