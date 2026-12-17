use std::collections::HashSet;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::error::AppError;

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
}
