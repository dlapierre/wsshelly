use std::collections::{HashMap, HashSet};

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::store::now_utc;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    pub id: i64,
    pub name: String,
    pub parent_id: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderInput {
    pub id: Option<i64>,
    pub name: String,
    pub parent_id: Option<i64>,
}

pub fn list_folders(conn: &Connection) -> Result<Vec<Folder>, AppError> {
    let mut stmt = conn.prepare("SELECT id, name, parent_id FROM folders ORDER BY name COLLATE NOCASE, id")?;
    let rows = stmt.query_map([], |r| {
        Ok(Folder { id: r.get(0)?, name: r.get(1)?, parent_id: r.get(2)? })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn folder_exists(conn: &Connection, id: i64) -> Result<bool, AppError> {
    Ok(conn
        .query_row("SELECT 1 FROM folders WHERE id = ?1", [id], |_| Ok(()))
        .optional()?
        .is_some())
}

fn get_folder(conn: &Connection, id: i64) -> Result<Folder, AppError> {
    conn.query_row("SELECT id, name, parent_id FROM folders WHERE id = ?1", [id], |r| {
        Ok(Folder { id: r.get(0)?, name: r.get(1)?, parent_id: r.get(2)? })
    })
    .optional()?
    .ok_or(AppError::FolderNotFound)
}

fn sibling_name_taken(
    conn: &Connection,
    parent_id: Option<i64>,
    name: &str,
    except_id: Option<i64>,
) -> Result<bool, AppError> {
    let mut stmt = conn.prepare("SELECT id, name FROM folders WHERE parent_id IS ?1")?;
    let rows = stmt.query_map([parent_id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    let wanted = name.to_lowercase();
    for row in rows {
        let (id, other) = row?;
        if Some(id) != except_id && other.to_lowercase() == wanted {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Vrai si `folder_id` est `candidate_parent` lui-même ou l'un de ses ancêtres.
fn is_self_or_ancestor(
    conn: &Connection,
    candidate_parent: i64,
    folder_id: i64,
) -> Result<bool, AppError> {
    let mut current = Some(candidate_parent);
    let mut seen = HashSet::new();
    while let Some(id) = current {
        if id == folder_id {
            return Ok(true);
        }
        if !seen.insert(id) {
            break;
        }
        current = conn
            .query_row("SELECT parent_id FROM folders WHERE id = ?1", [id], |r| {
                r.get::<_, Option<i64>>(0)
            })
            .optional()?
            .flatten();
    }
    Ok(false)
}

pub fn save_folder(conn: &Connection, input: FolderInput) -> Result<Folder, AppError> {
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::Validation("Le nom du dossier est requis".into()));
    }
    if let Some(parent) = input.parent_id {
        if !folder_exists(conn, parent)? {
            return Err(AppError::FolderNotFound);
        }
    }
    match input.id {
        Some(id) => {
            get_folder(conn, id)?;
            if let Some(parent) = input.parent_id {
                if is_self_or_ancestor(conn, parent, id)? {
                    return Err(AppError::Validation(
                        "Un dossier ne peut pas être déplacé dans son propre sous-dossier".into(),
                    ));
                }
            }
            if sibling_name_taken(conn, input.parent_id, &name, Some(id))? {
                return Err(AppError::FolderNameConflict(name));
            }
            conn.execute(
                "UPDATE folders SET name = ?1, parent_id = ?2 WHERE id = ?3",
                params![name, input.parent_id, id],
            )?;
            get_folder(conn, id)
        }
        None => {
            if sibling_name_taken(conn, input.parent_id, &name, None)? {
                return Err(AppError::FolderNameConflict(name));
            }
            conn.execute(
                "INSERT INTO folders (name, parent_id) VALUES (?1, ?2)",
                params![name, input.parent_id],
            )?;
            get_folder(conn, conn.last_insert_rowid())
        }
    }
}

pub fn delete_folder(conn: &Connection, id: i64) -> Result<(), AppError> {
    let folder = get_folder(conn, id)?;
    let target = folder.parent_id;
    let tx = conn.unchecked_transaction()?;

    let children: Vec<String> = {
        let mut stmt = tx.prepare("SELECT name FROM folders WHERE parent_id = ?1")?;
        let rows = stmt.query_map([id], |r| r.get::<_, String>(0))?;
        rows.collect::<Result<_, _>>()?
    };
    let sibling_names: HashSet<String> = {
        let mut stmt = tx.prepare("SELECT name FROM folders WHERE parent_id IS ?1 AND id != ?2")?;
        let rows = stmt.query_map(params![target, id], |r| r.get::<_, String>(0))?;
        rows.collect::<Result<Vec<_>, _>>()?
            .iter()
            .map(|n| n.to_lowercase())
            .collect()
    };
    if let Some(conflict) = children.iter().find(|n| sibling_names.contains(&n.to_lowercase())) {
        return Err(AppError::FolderNameConflict(conflict.clone()));
    }

    tx.execute("UPDATE folders SET parent_id = ?1 WHERE parent_id = ?2", params![target, id])?;
    tx.execute("UPDATE commands SET folder_id = ?1 WHERE folder_id = ?2", params![target, id])?;
    tx.execute("DELETE FROM folders WHERE id = ?1", [id])?;
    tx.commit()?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Command {
    pub id: i64,
    pub title: String,
    pub body: String,
    pub description: String,
    pub folder_id: Option<i64>,
    pub favorite: bool,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandInput {
    pub id: Option<i64>,
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub description: String,
    pub folder_id: Option<i64>,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LibraryFilter {
    pub search: String,
    pub folder_id: Option<i64>,
    pub tag: Option<String>,
    pub favorites_only: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    pub folders: Vec<Folder>,
    pub commands: Vec<Command>,
    pub tags: Vec<String>,
}

fn normalize_tag(raw: &str) -> Result<Option<String>, AppError> {
    let tag = raw.trim().trim_start_matches('#').trim().to_lowercase();
    if tag.is_empty() {
        return Ok(None);
    }
    if tag.chars().any(|c| c.is_whitespace()) {
        return Err(AppError::Validation("Un tag ne peut pas contenir d'espace".into()));
    }
    Ok(Some(tag))
}

fn tags_of(conn: &Connection, command_id: i64) -> Result<Vec<String>, AppError> {
    let mut stmt = conn.prepare(
        "SELECT t.name FROM tags t JOIN command_tags ct ON ct.tag_id = t.id
         WHERE ct.command_id = ?1 ORDER BY t.id",
    )?;
    let rows = stmt.query_map([command_id], |r| r.get::<_, String>(0))?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn list_tags(conn: &Connection) -> Result<Vec<String>, AppError> {
    let mut stmt = conn.prepare("SELECT name FROM tags ORDER BY name COLLATE NOCASE")?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn get_command(conn: &Connection, id: i64) -> Result<Command, AppError> {
    let mut command = conn
        .query_row(
            "SELECT id, title, body, description, folder_id, favorite FROM commands WHERE id = ?1",
            [id],
            |r| {
                Ok(Command {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    body: r.get(2)?,
                    description: r.get(3)?,
                    folder_id: r.get(4)?,
                    favorite: r.get::<_, i64>(5)? != 0,
                    tags: Vec::new(),
                })
            },
        )
        .optional()?
        .ok_or(AppError::CommandNotFound)?;
    command.tags = tags_of(conn, id)?;
    Ok(command)
}

fn sort_commands(commands: &mut [Command]) {
    commands.sort_by(|a, b| {
        b.favorite
            .cmp(&a.favorite)
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
            .then_with(|| a.id.cmp(&b.id))
    });
}

pub fn list_commands(conn: &Connection) -> Result<Vec<Command>, AppError> {
    let mut stmt = conn.prepare(
        "SELECT id, title, body, description, folder_id, favorite FROM commands",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(Command {
            id: r.get(0)?,
            title: r.get(1)?,
            body: r.get(2)?,
            description: r.get(3)?,
            folder_id: r.get(4)?,
            favorite: r.get::<_, i64>(5)? != 0,
            tags: Vec::new(),
        })
    })?;
    let mut commands = rows.collect::<Result<Vec<_>, _>>()?;
    for command in &mut commands {
        command.tags = tags_of(conn, command.id)?;
    }
    sort_commands(&mut commands);
    Ok(commands)
}

pub fn save_command(conn: &Connection, input: CommandInput) -> Result<Command, AppError> {
    let title = input.title.trim().to_string();
    let description = input.description.trim().to_string();
    if title.is_empty() {
        return Err(AppError::Validation("Le titre est requis".into()));
    }
    // Validé avant trim : un retour à la ligne, même en fin de saisie, est refusé.
    if input.body.contains('\n') || input.body.contains('\r') {
        return Err(AppError::Validation("La commande doit tenir sur une seule ligne".into()));
    }
    let body = input.body.trim().to_string();
    if body.is_empty() {
        return Err(AppError::Validation("La commande est vide".into()));
    }
    if let Some(folder_id) = input.folder_id {
        if !folder_exists(conn, folder_id)? {
            return Err(AppError::FolderNotFound);
        }
    }
    let mut tags: Vec<String> = Vec::new();
    for raw in &input.tags {
        if let Some(tag) = normalize_tag(raw)? {
            if !tags.contains(&tag) {
                tags.push(tag);
            }
        }
    }
    let now = now_utc();
    let tx = conn.unchecked_transaction()?;
    let id = match input.id {
        Some(id) => {
            let changed = tx.execute(
                "UPDATE commands SET title = ?1, body = ?2, description = ?3, folder_id = ?4,
                 updated_at = ?5 WHERE id = ?6",
                params![title, body, description, input.folder_id, now, id],
            )?;
            if changed == 0 {
                return Err(AppError::CommandNotFound);
            }
            tx.execute("DELETE FROM command_tags WHERE command_id = ?1", [id])?;
            id
        }
        None => {
            tx.execute(
                "INSERT INTO commands (title, body, description, folder_id, favorite, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, 0, ?5, ?5)",
                params![title, body, description, input.folder_id, now],
            )?;
            tx.last_insert_rowid()
        }
    };
    for tag in &tags {
        tx.execute("INSERT OR IGNORE INTO tags (name) VALUES (?1)", [tag])?;
        let tag_id: i64 = tx.query_row("SELECT id FROM tags WHERE name = ?1", [tag], |r| r.get(0))?;
        tx.execute(
            "INSERT OR IGNORE INTO command_tags (command_id, tag_id) VALUES (?1, ?2)",
            params![id, tag_id],
        )?;
    }
    tx.commit()?;
    get_command(conn, id)
}

pub fn delete_command(conn: &Connection, id: i64) -> Result<(), AppError> {
    let tx = conn.unchecked_transaction()?;
    let changed = tx.execute("DELETE FROM commands WHERE id = ?1", [id])?;
    if changed == 0 {
        return Err(AppError::CommandNotFound);
    }
    tx.execute("DELETE FROM tags WHERE id NOT IN (SELECT tag_id FROM command_tags)", [])?;
    tx.commit()?;
    Ok(())
}

pub fn duplicate_command(conn: &Connection, id: i64) -> Result<Command, AppError> {
    let source = get_command(conn, id)?;
    save_command(
        conn,
        CommandInput {
            id: None,
            title: format!("{} (copie)", source.title),
            body: source.body,
            description: source.description,
            folder_id: source.folder_id,
            tags: source.tags,
        },
    )
}

pub fn set_favorite(conn: &Connection, id: i64, favorite: bool) -> Result<(), AppError> {
    let changed = conn.execute(
        "UPDATE commands SET favorite = ?1, updated_at = ?2 WHERE id = ?3",
        params![favorite as i64, now_utc(), id],
    )?;
    if changed == 0 {
        return Err(AppError::CommandNotFound);
    }
    Ok(())
}

pub fn command_body(conn: &Connection, id: i64) -> Result<String, AppError> {
    conn.query_row("SELECT body FROM commands WHERE id = ?1", [id], |r| r.get(0))
        .optional()?
        .ok_or(AppError::CommandNotFound)
}

pub fn list_library(conn: &Connection, filter: LibraryFilter) -> Result<Library, AppError> {
    let folders = list_folders(conn)?;
    let commands = list_commands(conn)?;

    let scope: Option<HashSet<i64>> = match filter.folder_id {
        Some(root) => {
            if !folders.iter().any(|f| f.id == root) {
                return Err(AppError::FolderNotFound);
            }
            let mut set = HashSet::new();
            let mut stack = vec![root];
            while let Some(id) = stack.pop() {
                if set.insert(id) {
                    for f in &folders {
                        if f.parent_id == Some(id) {
                            stack.push(f.id);
                        }
                    }
                }
            }
            Some(set)
        }
        None => None,
    };
    let folder_names: HashMap<i64, String> =
        folders.iter().map(|f| (f.id, f.name.to_lowercase())).collect();
    let terms: Vec<String> = filter.search.split_whitespace().map(|t| t.to_lowercase()).collect();
    let tag_filter = match &filter.tag {
        Some(t) => normalize_tag(t)?,
        None => None,
    };

    let mut commands: Vec<Command> = commands
        .into_iter()
        .filter(|c| {
            if let Some(scope) = &scope {
                match c.folder_id {
                    Some(fid) if scope.contains(&fid) => {}
                    _ => return false,
                }
            }
            if filter.favorites_only && !c.favorite {
                return false;
            }
            if let Some(tag) = &tag_filter {
                if !c.tags.iter().any(|t| t == tag) {
                    return false;
                }
            }
            if !terms.is_empty() {
                let mut hay = format!(
                    "{}\n{}\n{}\n{}",
                    c.title,
                    c.body,
                    c.description,
                    c.folder_id.and_then(|id| folder_names.get(&id)).cloned().unwrap_or_default()
                )
                .to_lowercase();
                for t in &c.tags {
                    hay.push('\n');
                    hay.push_str(t);
                }
                if !terms.iter().all(|term| hay.contains(term)) {
                    return false;
                }
            }
            true
        })
        .collect();
    sort_commands(&mut commands);
    let tags = list_tags(conn)?;
    Ok(Library { folders, commands, tags })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::open_in_memory;

    fn folder(conn: &rusqlite::Connection, name: &str, parent_id: Option<i64>) -> Folder {
        save_folder(conn, FolderInput { id: None, name: name.into(), parent_id }).unwrap()
    }
    fn move_folder(conn: &rusqlite::Connection, id: i64, name: &str, parent_id: Option<i64>) -> Result<Folder, AppError> {
        save_folder(conn, FolderInput { id: Some(id), name: name.into(), parent_id })
    }

    #[test]
    fn sibling_names_are_unique_case_insensitive() {
        let conn = open_in_memory().unwrap();
        let reseau = folder(&conn, "Réseau", None);
        folder(&conn, "Docker", None);
        let err = save_folder(&conn, FolderInput { id: None, name: "réseau".into(), parent_id: None }).unwrap_err();
        assert!(matches!(err, AppError::FolderNameConflict(ref n) if n == "réseau"));
        // Même nom autorisé sous un autre parent
        folder(&conn, "réseau", Some(reseau.id));
    }

    #[test]
    fn folder_validation_and_missing_parent() {
        let conn = open_in_memory().unwrap();
        assert!(matches!(save_folder(&conn, FolderInput { id: None, name: "  ".into(), parent_id: None }), Err(AppError::Validation(m)) if m == "Le nom du dossier est requis"));
        assert!(matches!(save_folder(&conn, FolderInput { id: None, name: "X".into(), parent_id: Some(999) }), Err(AppError::FolderNotFound)));
        assert!(matches!(delete_folder(&conn, 999), Err(AppError::FolderNotFound)));
    }

    #[test]
    fn moving_a_folder_into_its_own_subtree_is_refused() {
        let conn = open_in_memory().unwrap();
        let a = folder(&conn, "A", None);
        let b = folder(&conn, "B", Some(a.id));
        let c = folder(&conn, "C", Some(b.id));
        let err = move_folder(&conn, a.id, "A", Some(c.id)).unwrap_err();
        assert!(matches!(err, AppError::Validation(m) if m == "Un dossier ne peut pas être déplacé dans son propre sous-dossier"));
        assert!(matches!(move_folder(&conn, a.id, "A", Some(a.id)), Err(AppError::Validation(_))));
        // Déplacement valide
        let moved = move_folder(&conn, c.id, "C", None).unwrap();
        assert_eq!(moved.parent_id, None);
    }

    #[test]
    fn deleting_a_folder_promotes_children_and_commands() {
        let conn = open_in_memory().unwrap();
        let a = folder(&conn, "A", None);
        let b = folder(&conn, "B", Some(a.id));
        let c = folder(&conn, "C", Some(b.id));
        conn.execute("INSERT INTO commands (title, body, description, folder_id, favorite, created_at, updated_at) VALUES ('cmd', 'ls', '', ?1, 0, 't', 't')", [b.id]).unwrap();
        delete_folder(&conn, b.id).unwrap();
        let folders = list_folders(&conn).unwrap();
        assert!(folders.iter().all(|f| f.id != b.id));
        assert_eq!(folders.iter().find(|f| f.id == c.id).unwrap().parent_id, Some(a.id));
        let folder_id: Option<i64> = conn.query_row("SELECT folder_id FROM commands WHERE title = 'cmd'", [], |r| r.get(0)).unwrap();
        assert_eq!(folder_id, Some(a.id));
    }

    #[test]
    fn deleting_a_folder_refuses_name_collision_atomically() {
        let conn = open_in_memory().unwrap();
        let a = folder(&conn, "A", None);
        let b = folder(&conn, "B", Some(a.id));
        let x1 = folder(&conn, "X", Some(a.id));
        let x2 = folder(&conn, "x", Some(b.id));
        conn.execute("INSERT INTO commands (title, body, description, folder_id, favorite, created_at, updated_at) VALUES ('cmd', 'ls', '', ?1, 0, 't', 't')", [x2.id]).unwrap();
        let err = delete_folder(&conn, b.id).unwrap_err();
        assert!(matches!(err, AppError::FolderNameConflict(_)));
        // Rien n'a bougé
        let folders = list_folders(&conn).unwrap();
        assert!(folders.iter().any(|f| f.id == b.id));
        assert_eq!(folders.iter().find(|f| f.id == x2.id).unwrap().parent_id, Some(b.id));
        let folder_id: Option<i64> = conn.query_row("SELECT folder_id FROM commands WHERE title = 'cmd'", [], |r| r.get(0)).unwrap();
        assert_eq!(folder_id, Some(x2.id));
        assert!(folders.iter().any(|f| f.id == x1.id));
    }

    fn cmd_input(title: &str, body: &str, folder_id: Option<i64>, tags: &[&str]) -> CommandInput {
        CommandInput { id: None, title: title.into(), body: body.into(), description: String::new(), folder_id, tags: tags.iter().map(|s| s.to_string()).collect() }
    }

    #[test]
    fn command_validation_rejects_empty_and_multiline_bodies() {
        let conn = open_in_memory().unwrap();
        assert!(matches!(save_command(&conn, cmd_input(" ", "ls", None, &[])), Err(AppError::Validation(m)) if m == "Le titre est requis"));
        assert!(matches!(save_command(&conn, cmd_input("t", "   ", None, &[])), Err(AppError::Validation(m)) if m == "La commande est vide"));
        assert!(matches!(save_command(&conn, cmd_input("t", "ls\nwhoami", None, &[])), Err(AppError::Validation(m)) if m == "La commande doit tenir sur une seule ligne"));
        assert!(matches!(save_command(&conn, cmd_input("t", "ls\r", None, &[])), Err(AppError::Validation(m)) if m == "La commande doit tenir sur une seule ligne"));
        assert!(matches!(save_command(&conn, cmd_input("t", "ls", Some(42), &[])), Err(AppError::FolderNotFound)));
        assert!(matches!(save_command(&conn, cmd_input("t", "ls", None, &["a b"])), Err(AppError::Validation(m)) if m == "Un tag ne peut pas contenir d'espace"));
    }

    #[test]
    fn save_command_normalizes_tags_and_roundtrips() {
        let conn = open_in_memory().unwrap();
        let f = folder(&conn, "Réseau", None);
        let saved = save_command(&conn, cmd_input("  Voir les IP  ", "  ip -br a  ", Some(f.id), &["#Réseau", " réseau ", " docker ", ""])).unwrap();
        assert_eq!(saved.title, "Voir les IP");
        assert_eq!(saved.body, "ip -br a");
        assert_eq!(saved.folder_id, Some(f.id));
        assert_eq!(saved.tags, vec!["réseau".to_string(), "docker".to_string()]);
        assert!(!saved.favorite);
        let mut upd = cmd_input("Voir les IP", "ip a", Some(f.id), &["#RÉSEAU"]);
        upd.id = Some(saved.id);
        let updated = save_command(&conn, upd).unwrap();
        assert_eq!(updated.tags, vec!["réseau".to_string()]);
        assert_eq!(get_command(&conn, saved.id).unwrap().body, "ip a");
        assert!(matches!(get_command(&conn, 999), Err(AppError::CommandNotFound)));
    }

    #[test]
    fn delete_purges_orphan_tags_and_duplicate_appends_copie() {
        let conn = open_in_memory().unwrap();
        let a = save_command(&conn, cmd_input("A", "ls", None, &["docker", "réseau"])).unwrap();
        let b = save_command(&conn, cmd_input("B", "pwd", None, &["docker"])).unwrap();
        let copy = duplicate_command(&conn, a.id).unwrap();
        assert_eq!(copy.title, "A (copie)");
        assert_eq!(copy.tags, a.tags);
        delete_command(&conn, a.id).unwrap();
        delete_command(&conn, copy.id).unwrap();
        let tags: Vec<String> = conn.prepare("SELECT name FROM tags ORDER BY name").unwrap().query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect();
        assert_eq!(tags, vec!["docker".to_string()]);
        delete_command(&conn, b.id).unwrap();
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM tags", [], |r| r.get(0)).unwrap();
        assert_eq!(count, 0);
        assert!(matches!(delete_command(&conn, b.id), Err(AppError::CommandNotFound)));
        assert!(matches!(set_favorite(&conn, 999, true), Err(AppError::CommandNotFound)));
        set_favorite(&conn, 999, true).ok();
    }

    #[test]
    fn list_library_combines_search_folder_tag_and_favorites() {
        let conn = open_in_memory().unwrap();
        let net = folder(&conn, "Réseau", None);
        let dns = folder(&conn, "DNS", Some(net.id));
        let docker = folder(&conn, "Docker", None);
        let ip = save_command(&conn, cmd_input("Voir les IP", "ip -br a", Some(dns.id), &["réseau"])).unwrap();
        let ps = save_command(&conn, cmd_input("Conteneurs", "docker ps -a", Some(docker.id), &["docker"])).unwrap();
        let mut logs = cmd_input("Logs nginx", "journalctl -u nginx -n 100", None, &["logs"]);
        logs.description = "Derniers logs du reverse proxy".into();
        let logs = save_command(&conn, logs).unwrap();
        set_favorite(&conn, ps.id, true).unwrap();

        // Filtre dossier inclut les sous-dossiers
        let by_folder = list_library(&conn, LibraryFilter { folder_id: Some(net.id), ..Default::default() }).unwrap();
        assert_eq!(by_folder.commands.iter().map(|c| c.id).collect::<Vec<_>>(), vec![ip.id]);
        // Recherche : titre, corps, description, dossier, tag
        let search = |q: &str| list_library(&conn, LibraryFilter { search: q.into(), ..Default::default() }).unwrap().commands.iter().map(|c| c.id).collect::<Vec<_>>();
        assert_eq!(search("ip -br"), vec![ip.id]);
        assert_eq!(search("reverse proxy"), vec![logs.id]);
        assert_eq!(search("dns"), vec![ip.id]);
        assert_eq!(search("docker"), vec![ps.id]);
        // Recherche multi-termes : tous les termes doivent matcher
        assert_eq!(search("journalctl nginx"), vec![logs.id]);
        assert!(search("journalctl docker").is_empty());
        // Tag + favoris
        let by_tag = list_library(&conn, LibraryFilter { tag: Some("docker".into()), ..Default::default() }).unwrap();
        assert_eq!(by_tag.commands.iter().map(|c| c.id).collect::<Vec<_>>(), vec![ps.id]);
        let favs = list_library(&conn, LibraryFilter { favorites_only: true, ..Default::default() }).unwrap();
        assert_eq!(favs.commands.iter().map(|c| c.id).collect::<Vec<_>>(), vec![ps.id]);
        // Combinaison tag + recherche incompatible → vide
        assert!(list_library(&conn, LibraryFilter { tag: Some("réseau".into()), search: "docker".into(), ..Default::default() }).unwrap().commands.is_empty());
        // Tri : favoris d'abord puis titre ; tags et dossiers complets
        let all = list_library(&conn, LibraryFilter::default()).unwrap();
        assert_eq!(all.commands.iter().map(|c| c.id).collect::<Vec<_>>(), vec![ps.id, logs.id, ip.id]);
        assert_eq!(all.tags, vec!["docker".to_string(), "logs".to_string(), "réseau".to_string()]);
        assert_eq!(all.folders.len(), 3);
        assert!(matches!(list_library(&conn, LibraryFilter { folder_id: Some(999), ..Default::default() }), Err(AppError::FolderNotFound)));
    }
}
