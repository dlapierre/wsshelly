# WSShelly — évolutions : multi-consoles, dossiers dépliables, signature open source

Date : 2026-12-17
Statut : approuvé par les choix de l'utilisateur (questionnaire)

## 1. Plusieurs consoles pour un même hôte

- Aujourd'hui : une seule connexion par session (clé = identifiant de session).
- Cible : chaque onglet possède un **identifiant de connexion** propre (`connectionId`,
  généré par le frontend) ; le backend (`SshManager`, événements, commandes Tauri)
  indexe tout par `connectionId` et non plus par session.
- UI : clic sur une session = active la console existante de cette session, ou en
  ouvre une si aucune n'est ouverte ; un bouton « Nouvelle console » sur la ligne de
  session ouvre toujours un nouvel onglet sur le même hôte. Les onglets d'une même
  session sont numérotés `nom (1)`, `nom (2)`… ; chaque onglet a sa propre session SSH,
  son PTY et sa taille.
- Commandes Tauri : `ssh_connect(connectionId, sessionId, acceptHostKey, password,
  rememberPassword, cols, rows)`, `ssh_disconnect(connectionId)`,
  `ssh_send(connectionId, data)`, `ssh_resize(connectionId, cols, rows)`,
  `ssh_run(connectionId, commandId, execute)`. Événements `ssh://data` et
  `ssh://closed` portent `connectionId`. La génération anti-course est conservée.

## 2. Dossiers de commandes dépliables (accordéon)

- Choix utilisateur : **arborescence dépliable**. La liste des commandes est fusionnée
  dans l'arbre des dossiers (un seul panneau défilant).
- « Tous les dossiers » est la racine dépliable (dépliée par défaut) : elle contient
  les commandes sans dossier, puis les dossiers.
- Un dossier est replié par défaut. Cliquer sur un dossier (ligne ou chevron) le
  déplie : ses commandes apparaissent en dessous (indentées), puis ses sous-dossiers.
  Re-cliquer le replie : ses commandes et sous-dossiers ne sont plus visibles.
- Les actions de dossier (nouveau sous-dossier, renommer/déplacer, supprimer) restent
  sur la ligne, révélées au survol/focus.
- Recherche, tags et favoris filtrent les commandes côté backend ; quand un filtre est
  actif, seuls les dossiers contenant au moins une commande correspondante (ou un
  ancêtre de ceux-ci) sont affichés, et ces dossiers sont automatiquement dépliés.
- Le filtre « dossier » du backend reste disponible dans l'API mais l'interface ne
  l'utilise plus (le regroupement se fait dans l'arbre).
- Logique pure extraite dans `src/lib.js` : `visibleFolderIds(folders, commands)` et
  `buildLibraryView({ folders, commands, filterActive, expandedFolders, rootExpanded })`
  (liste plate d'éléments `root`, `folder`, `command` avec profondeur et état déplié),
  testées sous Node.

## 3. SmartScreen — préparation SignPath Foundation

- Rappel : un exécutable non signé téléchargé depuis Internet déclenche SmartScreen ;
  seul un certificat de signature de code reconnu supprime l'avertissement pour tous.
- Choix utilisateur : candidature **SignPath Foundation** (signature gratuite pour les
  projets open source, sur acceptation).
- Préparation dans le dépôt : licence open source MIT (`LICENSE`), workflow GitHub
  Actions `.github/workflows/build.yml` (tests + build MSVC + artefact `wsshelly.exe`),
  guide `docs/SIGNPATH.md` (critères, étapes de candidature, configuration des
  secrets/variables et extrait de workflow de signature à activer après acceptation).
- La candidature elle-même est déposée par l'utilisateur (compte SignPath + installation
  de l'application GitHub SignPath sur le dépôt). Tant que la signature n'est pas
  active, l'avertissement SmartScreen demeure et le contournement documenté
  (`Débloquer` / `Unblock-File`) reste valable.

## Hors périmètre

- Pas de signature auto-signée (sans effet sur SmartScreen).
- Pas de nouvelle fonctionnalité backend pour les dossiers (l'API `list_library` est
  inchangée).
