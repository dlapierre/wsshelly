# WSShelly

Application de bureau Windows pour administrer des VM Linux en SSH : sessions
enregistrées (hôte/IP, port, utilisateur, mot de passe chiffré), terminaux interactifs
multi-onglets (plusieurs consoles possibles sur un même hôte), et bibliothèque de
commandes prêtes à l'emploi rangées en dossiers dépliables, tags et favoris, à insérer
ou exécuter dans la console active.

Rust + Tauri v2 · WebView2 · xterm.js embarqué · SQLite · chiffrement DPAPI · aucune
ressource distante.

## Sommaire

- [Fonctionnalités](#fonctionnalités)
- [Sécurité](#sécurité)
- [Téléchargement (release GitHub)](#téléchargement-release-github)
- [Signature du code (SignPath Foundation)](#signature-du-code-signpath-foundation)
- [Prérequis de build](#prérequis-de-build)
- [Build et lancement](#build-et-lancement)
- [Tests](#tests)
- [Utilisation](#utilisation)
- [Données](#données)
- [Développement](#développement)
- [Dépannage](#dépannage)
- [Limites connues](#limites-connues)
- [Documentation](#documentation)
- [Licence](#licence)

## Fonctionnalités

- **Sessions** : créer, modifier, dupliquer, supprimer une session (nom, hôte, port 22
  par défaut, utilisateur, mot de passe, note).
- **Consoles multiples** : plusieurs sessions ouvertes en parallèle dans des onglets,
  et **plusieurs consoles sur un même hôte** (bouton « Nouvelle console » sur la ligne
  de la session ; les onglets d'une même session sont numérotés `nom (1)`, `nom (2)`…).
  Chaque console a sa propre session SSH, son PTY et sa taille. Cliquer sur une session
  active sa console existante (ou en ouvre une première).
- **Terminal** : vrai terminal interactif (xterm.js) — couleurs, `sudo`, `vim`,
  redimensionnement automatique.
- **Bibliothèque de commandes** :
  - commandes sur **une seule ligne** (les retours à la ligne sont refusés ;
    enchaînez avec `;` ou `&&`), avec titre, description, dossier, tags et favori ;
  - **dossiers dépliables** : les commandes sont regroupées sous leur dossier. Un clic
    sur un dossier le déplie (ses commandes et sous-dossiers apparaissent) ; re-cliquer
    le replie et masque ses commandes. « Tous les dossiers » déplie/replie toute la
    bibliothèque ; les commandes sans dossier sont à la racine ;
  - **tags** transversaux, **favoris**, **recherche instantanée** (titre, contenu,
    description, tag, dossier) ; sous filtre (recherche, tag, favoris), seuls les
    dossiers contenant des résultats sont affichés et dépliés automatiquement.
- **Insertion, exécution, glisser-déposer** (dans la console active) :
  - **par défaut, clic = insérer** la commande sans l'exécuter (à relire puis valider
    avec Entrée) ; **Ctrl+clic = exécuter** ;
  - **glisser-déposer** une commande de la bibliothèque vers le terminal : déposer
    l'insère sans l'exécuter ; **Ctrl+déposer** l'exécute ;
  - menu `⋯` de l'en-tête « Commandes » : case **« Exécution directe au clic »** pour
    inverser (clic = exécuter, Ctrl+clic = insérer). Préférence mémorisée, désactivée
    par défaut.
- **Capture de la console** : le bouton appareil photo de la barre d'onglets enregistre
  la console active en image **PNG** dans le dossier par défaut
  `%USERPROFILE%\Pictures\WSShelly\` (`console-AAAAMMJJ-HHMMSS.png`, créé
  automatiquement, suffixe `-2`, `-3`… en cas de doublon). L'image reprend les 200
  dernières lignes, les couleurs, la largeur réelle du terminal et un bandeau avec le
  nom de la console et la date ; le chemin du fichier s'affiche dans une notification.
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
l'exécutable avec un certificat de signature de code reconnu. Le dépôt est préparé pour
une candidature gratuite **SignPath Foundation** (projet open source) : voir
[Signature du code](#signature-du-code-signpath-foundation) et
[`docs/SIGNPATH.md`](docs/SIGNPATH.md).

### Si vous compilez vous-même avec MinGW (repli sans Visual Studio)

Les exécutables compilés avec la chaîne GNU/MinGW lient `WebView2Loader.dll`
dynamiquement : il faut copier `WebView2Loader.dll` (produit dans
`src-tauri/target/release/`) **dans le même dossier** que `wsshelly.exe`, sinon
Windows affiche « Impossible d'exécuter le code, car WebView2Loader.dll est
introuvable ». Les versions officielles publiées ici sont compilées avec MSVC et
n'ont pas ce problème.

## Signature du code (SignPath Foundation)

**État : exécutables non signés.** L'avertissement SmartScreen persiste donc au premier
téléchargement (voir le contournement ci-dessus).

Le dépôt est prêt pour une candidature [SignPath Foundation](https://signpath.org/foundation),
qui signe gratuitement les exécutables des projets open source acceptés :

- licence open source **MIT** ([`LICENSE`](LICENSE)) ;
- build reproductible en CI : [`.github/workflows/build.yml`](.github/workflows/build.yml)
  (tests Rust + frontend, build MSVC, artefact `wsshelly.exe` non signé) ;
- guide de candidature, de configuration et extrait de workflow de signature :
  [`docs/SIGNPATH.md`](docs/SIGNPATH.md).

La candidature est à déposer par le mainteneur du dépôt (compte SignPath + application
GitHub SignPath installée sur `dlapierre/wsshelly`). Une fois le projet accepté et la
signature activée dans le workflow, les releases publiées depuis la CI ne déclencheront
plus SmartScreen.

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
cd src-tauri; cargo test        # backend : DPAPI, SQLite, bibliothèque, SSH loopback, captures (36 tests)
cd ..; npm test                 # frontend : helpers purs, contrat Rust↔JS, câblage app.js (28 tests, node --test)
```

- Les tests SSH démarrent un vrai serveur russh en boucle locale (authentification par
  mot de passe, clé d'hôte générée) : clé inconnue, acceptation, clé connue, clé
  modifiée, mauvais mot de passe, flux d'octets bruts, insertion/exécution, déconnexion,
  génération de connexion face à un `Closed` retardé, deux consoles indépendantes sur
  une même session.
- Côté frontend, `tests/frontend/contract.test.mjs` vérifie statiquement que chaque
  `invoke('…', args)` fournit exactement les arguments requis par sa commande Tauri,
  `tests/frontend/app-wiring.test.mjs` garde les points sensibles de `src/app.js`
  (taille du PTY, gardes clavier, duplication de session, consoles multiples, dossiers
  dépliables, exécution directe et glisser-déposer) et `lib.test.mjs` couvre la vue de
  la bibliothèque (`buildLibraryView`) et le flux de connexion (`connectFlow`).

## Utilisation

1. **Nouvelle session** (bouton `+` de la section Sessions, `Ctrl+Maj+S`, ou le bouton
   de l'écran d'accueil) : renseignez nom, hôte, port, utilisateur, mot de passe.
2. Cliquez la session dans la liste : la connexion s'ouvre dans un onglet. Sans mot
   de passe enregistré, il est demandé (case « Enregistrer le mot de passe » cochée
   par défaut). À la première connexion, vérifiez l'empreinte de la clé d'hôte.
   Pour ouvrir une **deuxième console sur le même hôte**, cliquez sur l'icône terminal
   de la ligne de session (« Nouvelle console sur cet hôte ») ; chaque onglet est
   indépendant (`nom (1)`, `nom (2)`…).
3. **Commandes** : créez des dossiers (`+` dossier) et des commandes (`+` commande,
   `Ctrl+Maj+N`). Rangez-les dans un dossier, donnez-leur des tags
   (`réseau, docker`), marquez les plus utiles en favoris (★). Cliquez un dossier pour
   le déplier et voir ses commandes ; re-cliquez-le pour le replier.
4. **Utiliser une commande** dans la console active :
   - **clic** : insère la commande dans le terminal sans l'exécuter (validez avec
     Entrée après relecture) ; **Ctrl+clic** : l'exécute directement ;
   - **glisser-déposer** la commande sur le terminal : l'insère ; **Ctrl+déposer** :
     l'exécute ;
   - menu `⋯` de l'en-tête « Commandes » → **« Exécution directe au clic »** pour
     inverser clic et Ctrl+clic (clic = exécuter) ; la préférence est mémorisée ;
   - clic droit (ou bouton `⋯` d'une commande) : Exécuter, Insérer, Modifier,
     Dupliquer, Déplacer vers…, Supprimer.
5. Recherchez avec `Ctrl+F` ; filtrez par tag ou favoris ; « Effacer les filtres »
   remet tout à zéro. `Échap` ferme un éditeur ou un menu.
6. **Capturer la console** : cliquez sur l'icône appareil photo à droite de la barre
   d'onglets. L'image PNG de la console active est enregistrée dans
   `%USERPROFILE%\Pictures\WSShelly\` et son chemin s'affiche dans une notification.

### Raccourcis clavier

| Raccourci | Action |
|---|---|
| `Ctrl+F` | Focus sur la recherche de commandes |
| `Ctrl+Maj+N` | Nouvelle commande |
| `Ctrl+Maj+S` | Nouvelle session |
| `Échap` | Fermer le menu contextuel puis la modale du dessus |
| `Entrée` | Valider un formulaire / insérer (ou exécuter en mode « Exécution directe ») la commande ciblée au clavier |
| `Ctrl+clic` / `Ctrl+déposer` | Inverser l'action par défaut (exécuter au lieu d'insérer, et inversement en mode « Exécution directe ») |

## Données

- Base : `%APPDATA%\WSShelly\wsshelly.db` (sessions, mots de passe chiffrés, clés
  d'hôte connues, dossiers, commandes, tags).
- Captures de console : `%USERPROFILE%\Pictures\WSShelly\console-AAAAMMJJ-HHMMSS.png`.
- Supprimer la base réinitialise l'application ; les captures sont de simples fichiers
  PNG indépendants.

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
├─ .github/workflows/build.yml   CI : tests + build MSVC + artefact (base SignPath)
├─ LICENSE                       licence MIT
└─ docs/
   ├─ SIGNPATH.md                candidature et signature SignPath Foundation
   └─ superpowers/               conception, évolutions et plan d'implémentation
```

### Architecture

- Le **backend Rust** détient toutes les données et tous les secrets. Les commandes
  Tauri exposées à l'interface sont : sessions (`list_sessions`, `save_session`,
  `duplicate_session`, `delete_session`, `forget_host_key`), SSH (`ssh_connect`,
  `ssh_disconnect`, `ssh_send`, `ssh_resize`, `ssh_run`), bibliothèque
  (`list_library`, `save_folder`, `delete_folder`, `save_command`, `delete_command`,
  `duplicate_command`, `set_favorite`) et capture (`save_console_capture`, qui valide
  l'en-tête PNG et écrit le fichier dans `Images\WSShelly`).
- Le **terminal** circule en binaire : russh → `Vec<u8>` → base64 → événement
  `ssh://data` → `Uint8Array` → xterm.js. La saisie suit le chemin inverse
  (`ssh_send`). La fermeture est signalée par `ssh://closed`.
- Chaque **console** est identifiée par un `connectionId` (généré par le frontend) :
  le gestionnaire SSH, les commandes Tauri (`ssh_connect(connectionId, sessionId, …)`,
  `ssh_send`, `ssh_resize`, `ssh_run`, `ssh_disconnect`) et les événements
  (`{ connectionId, data | reason }`) sont indexés par connexion, ce qui permet
  plusieurs consoles simultanées sur une même session. Chaque connexion porte en plus
  une **génération** : les événements d'une connexion remplacée (même `connectionId`)
  sont ignorés par le pont, ce qui évite qu'un `Closed` retardé ne coupe la nouvelle.
- La **bibliothèque** est filtrée côté backend (recherche, tag, favoris) puis mise en
  forme côté frontend par `buildLibraryView` (arbre dépliable : racine, dossiers,
  commandes regroupées sous leur dossier, profondeur et état déplié).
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
- Améliorations mineures différées après revue : déchiffrement superflu du mot de passe
  stocké dans deux cas (`forget_host_key`, connexion avec mot de passe saisi), fermeture
  du menu contextuel à la molette, onglet qui peut rester « connexion… » si le serveur
  ferme pendant la connexion, tri des commandes en ordre Unicode plutôt que collateur
  français, raccourcis globaux actifs quand une modale est ouverte, placeholder
  « Inchangé » affiché même sans mot de passe enregistré.

## Documentation

- [Conception](docs/superpowers/specs/2026-12-17-wsshelly-design.md) : intention,
  objectifs, sécurité, modèle de données, interface, direction visuelle.
- [Évolutions](docs/superpowers/specs/2026-12-17-wsshelly-evolutions-design.md) :
  consoles multiples, dossiers dépliables, préparation SignPath.
- [Plan d'implémentation](docs/superpowers/plans/2026-12-17-wsshelly.md) : tâches,
  interfaces exactes, tests et critères de vérification.
- [Signature du code](docs/SIGNPATH.md) : candidature SignPath Foundation.

## Licence

[MIT](LICENSE) © 2026 David Lapierre.
