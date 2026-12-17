use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::error::AppError;
use crate::secrets;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: i64,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub has_password: bool,
    pub note: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionInput {
    pub id: Option<i64>,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    #[serde(default)]
    pub note: String,
    pub password: PasswordChange,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum PasswordChange {
    Keep,
    Clear,
    Set { value: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostKey {
    pub key_type: String,
    pub fingerprint: String,
}

pub struct SessionSecret {
    pub id: i64,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: Option<Zeroizing<String>>,
}

const SCHEMA: &str = r#"
PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS sessions (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    host TEXT NOT NULL,
    port INTEGER NOT NULL DEFAULT 22,
    username TEXT NOT NULL,
    password_enc BLOB NULL,
    note TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS folders (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    parent_id INTEGER NULL REFERENCES folders(id)
);

CREATE TABLE IF NOT EXISTS commands (
    id INTEGER PRIMARY KEY,
    title TEXT NOT NULL,
    body TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    folder_id INTEGER NULL REFERENCES folders(id),
    favorite INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS tags (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE
);

CREATE TABLE IF NOT EXISTS command_tags (
    command_id INTEGER NOT NULL REFERENCES commands(id) ON DELETE CASCADE,
    tag_id INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
    PRIMARY KEY (command_id, tag_id)
);

CREATE TABLE IF NOT EXISTS known_hosts (
    host TEXT NOT NULL,
    port INTEGER NOT NULL,
    key_type TEXT NOT NULL,
    fingerprint TEXT NOT NULL,
    PRIMARY KEY (host, port)
);
"#;

pub fn app_db_path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("WSShelly").join("wsshelly.db")
}

pub fn open_default() -> Result<Connection, AppError> {
    let path = app_db_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| AppError::Store(format!("création du dossier de données : {e}")))?;
    }
    let conn = Connection::open(&path)?;
    init_schema(&conn)?;
    Ok(conn)
}

pub fn open_in_memory() -> Result<Connection, AppError> {
    let conn = Connection::open_in_memory()?;
    init_schema(&conn)?;
    Ok(conn)
}

fn init_schema(conn: &Connection) -> Result<(), AppError> {
    conn.execute_batch(SCHEMA)?;
    Ok(())
}

pub(crate) fn now_utc() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// Conversion jours depuis l'époque Unix → (année, mois, jour), algorithme civil de Hinnant.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn normalize_host(host: &str) -> String {
    host.trim().to_lowercase()
}

fn row_to_session(row: &rusqlite::Row<'_>) -> rusqlite::Result<Session> {
    let password_enc: Option<Vec<u8>> = row.get(5)?;
    Ok(Session {
        id: row.get(0)?,
        name: row.get(1)?,
        host: row.get(2)?,
        port: row.get(3)?,
        username: row.get(4)?,
        has_password: password_enc.is_some(),
        note: row.get(6)?,
    })
}

fn get_session(conn: &Connection, id: i64) -> Result<Session, AppError> {
    conn.query_row(
        "SELECT id, name, host, port, username, password_enc, note FROM sessions WHERE id = ?1",
        [id],
        row_to_session,
    )
    .optional()?
    .ok_or(AppError::SessionNotFound)
}

pub fn list_sessions(conn: &Connection) -> Result<Vec<Session>, AppError> {
    let mut stmt = conn.prepare(
        "SELECT id, name, host, port, username, password_enc, note
         FROM sessions ORDER BY name COLLATE NOCASE, id",
    )?;
    let rows = stmt.query_map([], row_to_session)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn protect_non_empty(value: &str) -> Result<Vec<u8>, AppError> {
    if value.is_empty() {
        return Err(AppError::Validation(
            "Le mot de passe ne peut pas être vide".into(),
        ));
    }
    secrets::protect(value)
}

pub fn save_session(conn: &Connection, input: SessionInput) -> Result<Session, AppError> {
    let name = input.name.trim().to_string();
    let host = input.host.trim().to_string();
    let username = input.username.trim().to_string();
    let note = input.note.trim().to_string();
    if name.is_empty() {
        return Err(AppError::Validation("Le nom de la session est requis".into()));
    }
    if host.is_empty() {
        return Err(AppError::Validation("L'hôte est requis".into()));
    }
    if username.is_empty() {
        return Err(AppError::Validation("L'utilisateur est requis".into()));
    }
    if input.port == 0 {
        return Err(AppError::Validation(
            "Le port doit être compris entre 1 et 65535".into(),
        ));
    }
    let now = now_utc();
    let id = match input.id {
        None => {
            let enc = match &input.password {
                PasswordChange::Set { value } => Some(protect_non_empty(value)?),
                PasswordChange::Keep | PasswordChange::Clear => None,
            };
            conn.execute(
                "INSERT INTO sessions (name, host, port, username, password_enc, note, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
                params![name, host, input.port, username, enc, note, now],
            )?;
            conn.last_insert_rowid()
        }
        Some(id) => {
            let existing: Option<Option<Vec<u8>>> = conn
                .query_row("SELECT password_enc FROM sessions WHERE id = ?1", [id], |r| r.get(0))
                .optional()?;
            let Some(existing) = existing else {
                return Err(AppError::SessionNotFound);
            };
            let enc = match &input.password {
                PasswordChange::Keep => existing,
                PasswordChange::Clear => None,
                PasswordChange::Set { value } => Some(protect_non_empty(value)?),
            };
            conn.execute(
                "UPDATE sessions SET name = ?1, host = ?2, port = ?3, username = ?4,
                 password_enc = ?5, note = ?6, updated_at = ?7 WHERE id = ?8",
                params![name, host, input.port, username, enc, note, now, id],
            )?;
            id
        }
    };
    get_session(conn, id)
}

/// Duplique une session (nom suffixé « (copie) »), mot de passe chiffré compris.
pub fn duplicate_session(conn: &Connection, id: i64) -> Result<Session, AppError> {
    let source = get_session(conn, id)?;
    let password_enc: Option<Vec<u8>> = conn.query_row(
        "SELECT password_enc FROM sessions WHERE id = ?1",
        [id],
        |r| r.get(0),
    )?;
    let now = now_utc();
    conn.execute(
        "INSERT INTO sessions (name, host, port, username, password_enc, note, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
        params![
            format!("{} (copie)", source.name),
            source.host,
            source.port,
            source.username,
            password_enc,
            source.note,
            now
        ],
    )?;
    get_session(conn, conn.last_insert_rowid())
}

pub fn delete_session(conn: &Connection, id: i64) -> Result<(), AppError> {
    let changed = conn.execute("DELETE FROM sessions WHERE id = ?1", [id])?;
    if changed == 0 {
        return Err(AppError::SessionNotFound);
    }
    Ok(())
}

pub fn session_secret(conn: &Connection, id: i64) -> Result<SessionSecret, AppError> {
    let row = conn
        .query_row(
            "SELECT id, name, host, port, username, password_enc FROM sessions WHERE id = ?1",
            [id],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, u16>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, Option<Vec<u8>>>(5)?,
                ))
            },
        )
        .optional()?;
    let Some((id, name, host, port, username, enc)) = row else {
        return Err(AppError::SessionNotFound);
    };
    let password = match enc {
        Some(blob) => Some(secrets::unprotect(&blob)?),
        None => None,
    };
    Ok(SessionSecret { id, name, host, port, username, password })
}

pub fn set_session_password(conn: &Connection, id: i64, password: &str) -> Result<(), AppError> {
    let exists: Option<i64> = conn
        .query_row("SELECT id FROM sessions WHERE id = ?1", [id], |r| r.get(0))
        .optional()?;
    if exists.is_none() {
        return Err(AppError::SessionNotFound);
    }
    let enc = protect_non_empty(password)?;
    conn.execute(
        "UPDATE sessions SET password_enc = ?1, updated_at = ?2 WHERE id = ?3",
        params![enc, now_utc(), id],
    )?;
    Ok(())
}

pub fn host_key(conn: &Connection, host: &str, port: u16) -> Result<Option<HostKey>, AppError> {
    let host = normalize_host(host);
    let key = conn
        .query_row(
            "SELECT key_type, fingerprint FROM known_hosts WHERE host = ?1 AND port = ?2",
            params![host, port],
            |r| Ok(HostKey { key_type: r.get(0)?, fingerprint: r.get(1)? }),
        )
        .optional()?;
    Ok(key)
}

pub fn save_host_key(conn: &Connection, host: &str, port: u16, key: &HostKey) -> Result<(), AppError> {
    let host = normalize_host(host);
    conn.execute(
        "INSERT INTO known_hosts (host, port, key_type, fingerprint) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(host, port) DO UPDATE SET key_type = excluded.key_type, fingerprint = excluded.fingerprint",
        params![host, port, key.key_type, key.fingerprint],
    )?;
    Ok(())
}

pub fn delete_host_key(conn: &Connection, host: &str, port: u16) -> Result<(), AppError> {
    let host = normalize_host(host);
    conn.execute(
        "DELETE FROM known_hosts WHERE host = ?1 AND port = ?2",
        params![host, port],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(name: &str, password: PasswordChange) -> SessionInput {
        SessionInput { id: None, name: name.into(), host: "10.0.0.5".into(), port: 22, username: "david".into(), note: "prod".into(), password }
    }

    #[test]
    fn save_and_list_sessions_roundtrip_without_leaking_password() {
        let conn = open_in_memory().unwrap();
        let saved = save_session(&conn, input("web-1", PasswordChange::Set { value: "s3cret!".into() })).unwrap();
        assert!(saved.has_password);
        assert_eq!(list_sessions(&conn).unwrap(), vec![saved.clone()]);
        let json = serde_json::to_string(&saved).unwrap();
        assert!(!json.contains("s3cret!"));
        assert!(!json.contains("password_enc"));
        assert!(json.contains("\"hasPassword\":true"));
    }

    #[test]
    fn password_keep_clear_and_set_semantics() {
        let conn = open_in_memory().unwrap();
        let saved = save_session(&conn, input("web-1", PasswordChange::Set { value: "premier".into() })).unwrap();
        let mut keep = input("web-1", PasswordChange::Keep);
        keep.id = Some(saved.id);
        let kept = save_session(&conn, keep).unwrap();
        assert!(kept.has_password);
        assert_eq!(session_secret(&conn, saved.id).unwrap().password.unwrap().as_str(), "premier");
        let mut clear = input("web-1", PasswordChange::Clear);
        clear.id = Some(saved.id);
        assert!(!save_session(&conn, clear).unwrap().has_password);
        assert!(session_secret(&conn, saved.id).unwrap().password.is_none());
        set_session_password(&conn, saved.id, "nouveau").unwrap();
        assert_eq!(session_secret(&conn, saved.id).unwrap().password.unwrap().as_str(), "nouveau");
    }

    #[test]
    fn session_validation_rejects_bad_input() {
        let conn = open_in_memory().unwrap();
        let err = save_session(&conn, input("  ", PasswordChange::Keep)).unwrap_err();
        assert!(matches!(err, AppError::Validation(ref m) if m == "Le nom de la session est requis"));
        let mut bad_port = input("a", PasswordChange::Keep);
        bad_port.port = 0;
        assert!(matches!(save_session(&conn, bad_port), Err(AppError::Validation(_))));
        assert!(matches!(save_session(&conn, input("a", PasswordChange::Set { value: String::new() })), Err(AppError::Validation(_))));
    }

    #[test]
    fn delete_session_and_missing_session_errors() {
        let conn = open_in_memory().unwrap();
        let saved = save_session(&conn, input("web-1", PasswordChange::Keep)).unwrap();
        delete_session(&conn, saved.id).unwrap();
        assert!(list_sessions(&conn).unwrap().is_empty());
        assert!(matches!(delete_session(&conn, saved.id), Err(AppError::SessionNotFound)));
        assert!(matches!(session_secret(&conn, saved.id), Err(AppError::SessionNotFound)));
    }

    #[test]
    fn host_key_roundtrip_normalizes_host_and_deletes() {
        let conn = open_in_memory().unwrap();
        let key = HostKey { key_type: "ssh-ed25519".into(), fingerprint: "SHA256:abc".into() };
        assert!(host_key(&conn, "10.0.0.5", 22).unwrap().is_none());
        save_host_key(&conn, " 10.0.0.5 ", 22, &key).unwrap();
        assert_eq!(host_key(&conn, "10.0.0.5", 22).unwrap(), Some(key.clone()));
        assert!(host_key(&conn, "10.0.0.5", 2222).unwrap().is_none());
        delete_host_key(&conn, "10.0.0.5", 22).unwrap();
        assert!(host_key(&conn, "10.0.0.5", 22).unwrap().is_none());
    }

    #[test]
    fn duplicate_session_copies_fields_and_password() {
        let conn = open_in_memory().unwrap();
        let saved = save_session(&conn, input("web-1", PasswordChange::Set { value: "s3cret!".into() })).unwrap();
        let copy = duplicate_session(&conn, saved.id).unwrap();
        assert_ne!(copy.id, saved.id);
        assert_eq!(copy.name, "web-1 (copie)");
        assert_eq!(
            (copy.host.as_str(), copy.port, copy.username.as_str(), copy.note.as_str(), copy.has_password),
            ("10.0.0.5", 22, "david", "prod", true)
        );
        assert_eq!(session_secret(&conn, copy.id).unwrap().password.unwrap().as_str(), "s3cret!");
        assert_eq!(list_sessions(&conn).unwrap().len(), 2);
        assert!(matches!(duplicate_session(&conn, 999), Err(AppError::SessionNotFound)));
    }
}
