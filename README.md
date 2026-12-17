# WSShelly

Application de bureau Windows pour administrer des VM Linux en SSH : sessions
enregistrées (hôte/IP, port, utilisateur, mot de passe chiffré), terminal interactif
multi-onglets, et bibliothèque de commandes prêtes à l'emploi rangées en dossiers,
tags et favoris, exécutables d'un clic.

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

## Prérequis de build

- Windows 10/11 x64, WebView2 Runtime (présent par défaut sur Windows 11 et Windows 10
  à jour).
- Rust stable (`rustup`, https://rustup.rs).
- Un éditeur de liens :
  - **recommandé** : Visual Studio Build Tools avec la charge de travail
    « Développement Desktop en C++ » (toolchain `stable-x86_64-pc-windows-msvc`) ;
  - **repli sans droits admin** : MinGW-w64 portable (UCRT) + toolchain
    `stable-x86_64-pc-windows-gnu`, `mingw64\bin` dans le `PATH`, et un fichier
    `src-tauri/.cargo/config.toml` pointant `linker`, `ar`, `CC_x86_64_pc_windows_gnu`
    et `AR_x86_64_pc_windows_gnu` vers ce MinGW (c'est la configuration utilisée sur
    le poste de développement : chemins dans `C:/Users/David/AppData/Local/wsshelly-tools/mingw64/bin`,
    à adapter sur un autre poste ou à supprimer avec une toolchain MSVC).
- Node.js 20+ (uniquement pour la CLI Tauri `@tauri-apps/cli` et les tests frontend).

## Build et lancement

```powershell
npm install
npx tauri build
```

L'exécutable autonome est produit dans `src-tauri/target/release/wsshelly.exe` et se
lance sans installation.

Développement : `npx tauri dev` (nécessite `mingw64\bin` et `%USERPROFILE%\.cargo\bin`
dans le `PATH` avec le repli MinGW).

## Tests

```powershell
cd src-tauri; cargo test        # backend : DPAPI, SQLite, bibliothèque, SSH loopback (31 tests)
cd ..; npm test                 # frontend : helpers purs, contrat Rust↔JS, câblage app.js (15 tests, node --test)
```

Les tests SSH démarrent un vrai serveur russh en boucle locale (authentification par
mot de passe, clé d'hôte générée) : clé inconnue, acceptation, clé connue, clé
modifiée, mauvais mot de passe, flux d'octets bruts, insertion/exécution, déconnexion.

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

## Limites connues

- Authentification par **mot de passe uniquement** (pas de clé privée SSH ni d'agent).
- Pas de SFTP, de tunnels/port forwarding, ni d'exécution sur plusieurs VM à la fois.
- Commandes **mono-ligne** uniquement.
- Application mono-poste, mono-utilisateur (compte Windows courant), sans
  synchronisation ni import/export.
- Les certificats de clé d'hôte ne sont pas pris en charge (clés publiques seules).
- Pas de repli clavier-interactif testé contre un serveur réel (implémenté, couvert
  indirectement par le flux mot de passe).
