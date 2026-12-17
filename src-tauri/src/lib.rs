pub mod error;
pub mod library;
pub mod secrets;
pub mod ssh;
pub mod store;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine as _;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};
use zeroize::Zeroizing;

use error::AppError;
use ssh::{ConnectionId, SessionId, SshEvent, SshManager};

pub struct AppState {
    pub db: Mutex<rusqlite::Connection>,
    pub ssh: Arc<SshManager>,
    pub events: UnboundedSender<SshEvent>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SshDataPayload {
    connection_id: ConnectionId,
    data: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SshClosedPayload {
    connection_id: ConnectionId,
    reason: Option<String>,
}

fn lock_db(state: &AppState) -> MutexGuard<'_, rusqlite::Connection> {
    state.db.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Mot de passe saisi prioritaire ; sinon celui stocké ; sinon erreur.
fn choose_password(
    typed: Option<Zeroizing<String>>,
    stored: Option<Zeroizing<String>>,
) -> Result<Zeroizing<String>, AppError> {
    if let Some(typed) = typed.filter(|p| !p.is_empty()) {
        return Ok(typed);
    }
    stored.ok_or(AppError::PasswordRequired)
}

#[tauri::command]
fn list_sessions(state: State<AppState>) -> Result<Vec<store::Session>, AppError> {
    store::list_sessions(&lock_db(&state))
}

#[tauri::command]
fn save_session(state: State<AppState>, input: store::SessionInput) -> Result<store::Session, AppError> {
    store::save_session(&lock_db(&state), input)
}

#[tauri::command]
fn duplicate_session(state: State<AppState>, id: i64) -> Result<store::Session, AppError> {
    store::duplicate_session(&lock_db(&state), id)
}

#[tauri::command]
fn delete_session(state: State<AppState>, id: i64) -> Result<(), AppError> {
    store::delete_session(&lock_db(&state), id)
}

#[tauri::command]
fn forget_host_key(state: State<AppState>, session_id: SessionId) -> Result<(), AppError> {
    let (host, port) = {
        let secret = store::session_secret(&lock_db(&state), session_id)?;
        (secret.host, secret.port)
    };
    store::delete_host_key(&lock_db(&state), &host, port)
}

struct ConnectRequest {
    connection_id: ConnectionId,
    session_id: SessionId,
    accept_host_key: bool,
    password: Option<String>,
    remember_password: bool,
    cols: u32,
    rows: u32,
}

/// Cœur de `ssh_connect`, testable sans runtime Tauri.
/// Le mot de passe saisi n'est mémorisé qu'après une connexion réussie.
async fn connect_session(
    db: &Mutex<rusqlite::Connection>,
    ssh: &SshManager,
    events: UnboundedSender<SshEvent>,
    request: ConnectRequest,
) -> Result<(), AppError> {
    let ConnectRequest { connection_id, session_id, accept_host_key, password, remember_password, cols, rows } = request;
    // Verrous de base toujours relâchés avant le moindre `.await`.
    let (secret, known) = {
        let conn = db.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let secret = store::session_secret(&conn, session_id)?;
        let known = store::host_key(&conn, &secret.host, secret.port)?;
        (secret, known)
    };
    let typed: Option<Zeroizing<String>> = password.filter(|p| !p.is_empty()).map(Zeroizing::new);
    let chosen = choose_password(typed.clone(), secret.password)?;
    let _ = ssh.disconnect(&connection_id);
    let params = ssh::ConnectParams {
        connection_id,
        host: secret.host.clone(),
        port: secret.port,
        username: secret.username.clone(),
        password: chosen,
        cols,
        rows,
        known,
        accept_host_key,
    };
    let (conn, new_host_key) = ssh::connect(params, events).await?;
    if let Some(key) = new_host_key {
        let conn_db = db.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        store::save_host_key(&conn_db, &secret.host, secret.port, &key)?;
    }
    if remember_password {
        if let Some(value) = &typed {
            let conn_db = db.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Err(err) = store::set_session_password(&conn_db, session_id, value.as_str()) {
                conn.close();
                return Err(err);
            }
        }
    }
    ssh.insert(conn);
    Ok(())
}

#[tauri::command]
async fn ssh_connect(
    state: State<'_, AppState>,
    connection_id: ConnectionId,
    session_id: SessionId,
    accept_host_key: bool,
    password: Option<String>,
    remember_password: bool,
    cols: u32,
    rows: u32,
) -> Result<(), AppError> {
    connect_session(
        &state.db,
        &state.ssh,
        state.events.clone(),
        ConnectRequest { connection_id, session_id, accept_host_key, password, remember_password, cols, rows },
    )
    .await
}

#[tauri::command]
fn ssh_disconnect(state: State<AppState>, connection_id: ConnectionId) -> Result<(), AppError> {
    state.ssh.disconnect(&connection_id)
}

#[tauri::command]
fn ssh_send(state: State<AppState>, connection_id: ConnectionId, data: String) -> Result<(), AppError> {
    let bytes = BASE64
        .decode(data.as_bytes())
        .map_err(|_| AppError::Validation("données terminal invalides".into()))?;
    state.ssh.send_input(&connection_id, bytes)
}

#[tauri::command]
fn ssh_resize(state: State<AppState>, connection_id: ConnectionId, cols: u32, rows: u32) -> Result<(), AppError> {
    state.ssh.resize(&connection_id, cols, rows)
}

#[tauri::command]
fn ssh_run(
    state: State<AppState>,
    connection_id: ConnectionId,
    command_id: i64,
    execute: bool,
) -> Result<(), AppError> {
    let body = library::command_body(&lock_db(&state), command_id)?;
    state.ssh.run_text(&connection_id, &body, execute)
}

#[tauri::command]
fn list_library(state: State<AppState>, filter: library::LibraryFilter) -> Result<library::Library, AppError> {
    library::list_library(&lock_db(&state), filter)
}

#[tauri::command]
fn save_folder(state: State<AppState>, folder: library::FolderInput) -> Result<library::Folder, AppError> {
    library::save_folder(&lock_db(&state), folder)
}

#[tauri::command]
fn delete_folder(state: State<AppState>, id: i64) -> Result<(), AppError> {
    library::delete_folder(&lock_db(&state), id)
}

#[tauri::command]
fn save_command(state: State<AppState>, input: library::CommandInput) -> Result<library::Command, AppError> {
    library::save_command(&lock_db(&state), input)
}

#[tauri::command]
fn delete_command(state: State<AppState>, id: i64) -> Result<(), AppError> {
    library::delete_command(&lock_db(&state), id)
}

#[tauri::command]
fn duplicate_command(state: State<AppState>, id: i64) -> Result<library::Command, AppError> {
    library::duplicate_command(&lock_db(&state), id)
}

const PNG_SIGNATURE: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

fn decode_png_capture(data: &str) -> Result<Vec<u8>, AppError> {
    let bytes = BASE64
        .decode(data.as_bytes())
        .map_err(|_| AppError::Validation("capture invalide : base64 attendu".into()))?;
    if !bytes.starts_with(PNG_SIGNATURE) {
        return Err(AppError::Validation("capture invalide : PNG attendu".into()));
    }
    Ok(bytes)
}

/// Dossier par défaut des captures : `%USERPROFILE%\Pictures\WSShelly`
/// (repli : `%APPDATA%\WSShelly\captures`, puis dossier temporaire).
fn capture_dir() -> PathBuf {
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        return PathBuf::from(profile).join("Pictures").join("WSShelly");
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return PathBuf::from(appdata).join("WSShelly").join("captures");
    }
    std::env::temp_dir().join("WSShelly").join("captures")
}

/// Nom de fichier sûr dérivé de l'horodatage UTC : `console-AAAAMMJJ-HHMMSS`.
fn capture_stem_from(utc: &str) -> String {
    let digits: String = utc.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() >= 14 {
        format!("console-{}-{}", &digits[..8], &digits[8..14])
    } else {
        "console".to_string()
    }
}

fn capture_stem() -> String {
    capture_stem_from(&store::now_utc())
}

fn save_capture_to(dir: &Path, bytes: &[u8], stem: &str) -> Result<PathBuf, AppError> {
    std::fs::create_dir_all(dir)
        .map_err(|e| AppError::Capture(format!("création du dossier {} : {e}", dir.display())))?;
    let mut path = dir.join(format!("{stem}.png"));
    let mut suffix = 2;
    while path.exists() {
        path = dir.join(format!("{stem}-{suffix}.png"));
        suffix += 1;
    }
    std::fs::write(&path, bytes)
        .map_err(|e| AppError::Capture(format!("écriture de {} : {e}", path.display())))?;
    Ok(path)
}

/// Enregistre une capture PNG (base64) de la console dans le dossier par défaut
/// et renvoie le chemin complet du fichier créé.
#[tauri::command]
fn save_console_capture(data: String) -> Result<String, AppError> {
    let bytes = decode_png_capture(&data)?;
    let path = save_capture_to(&capture_dir(), &bytes, &capture_stem())?;
    Ok(path.to_string_lossy().into_owned())
}

#[tauri::command]
fn set_favorite(state: State<AppState>, id: i64, favorite: bool) -> Result<(), AppError> {
    library::set_favorite(&lock_db(&state), id, favorite)
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let conn = store::open_default()?;
            let ssh = Arc::new(SshManager::new());
            let (events_tx, mut events_rx) = unbounded_channel::<SshEvent>();
            let app_handle: AppHandle = app.handle().clone();
            let bridge_ssh = ssh.clone();
            tauri::async_runtime::spawn(async move {
                while let Some(event) = events_rx.recv().await {
                    match event {
                        SshEvent::Data { connection_id, generation, data } => {
                            if !bridge_ssh.is_current(&connection_id, generation) {
                                continue;
                            }
                            let _ = app_handle.emit(
                                "ssh://data",
                                SshDataPayload { connection_id, data: BASE64.encode(data) },
                            );
                        }
                        SshEvent::Closed { connection_id, generation, reason } => {
                            if !bridge_ssh.remove_if(&connection_id, generation) {
                                continue;
                            }
                            let _ = app_handle.emit(
                                "ssh://closed",
                                SshClosedPayload { connection_id, reason },
                            );
                        }
                    }
                }
            });
            app.manage(AppState { db: Mutex::new(conn), ssh, events: events_tx });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_sessions,
            save_session,
            duplicate_session,
            delete_session,
            forget_host_key,
            ssh_connect,
            ssh_disconnect,
            ssh_send,
            ssh_resize,
            ssh_run,
            list_library,
            save_folder,
            delete_folder,
            save_command,
            delete_command,
            duplicate_command,
            set_favorite,
            save_console_capture
        ])
        .run(tauri::generate_context!())
        .expect("erreur au lancement de WSShelly");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ssh::test_server::start_test_server;
    use crate::store::{self, PasswordChange, SessionInput};
    use std::net::SocketAddr;

    fn session_input(addr: SocketAddr, password: PasswordChange) -> SessionInput {
        SessionInput {
            id: None,
            name: "web".into(),
            host: "127.0.0.1".into(),
            port: addr.port(),
            username: "david".into(),
            note: String::new(),
            password,
        }
    }

    #[test]
    fn choose_password_prefers_typed_then_stored_else_requires() {
        let z = |s: &str| Some(Zeroizing::new(s.to_string()));
        assert_eq!(choose_password(z("saisi"), z("stocke")).unwrap().as_str(), "saisi");
        assert_eq!(choose_password(None, z("stocke")).unwrap().as_str(), "stocke");
        assert_eq!(choose_password(z(""), z("stocke")).unwrap().as_str(), "stocke");
        assert!(matches!(choose_password(None, None), Err(AppError::PasswordRequired)));
        assert!(matches!(choose_password(z(""), None), Err(AppError::PasswordRequired)));
    }

    #[test]
    fn save_capture_writes_png_and_avoids_collision() {
        let dir = std::env::temp_dir().join(format!("wsshelly-capture-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let png = [0x89u8, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3];
        let first = save_capture_to(&dir, &png, "console-20261217-114721").unwrap();
        assert_eq!(first, dir.join("console-20261217-114721.png"));
        assert_eq!(std::fs::read(&first).unwrap(), png);
        let second = save_capture_to(&dir, &png, "console-20261217-114721").unwrap();
        assert_eq!(second, dir.join("console-20261217-114721-2.png"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn decode_png_capture_rejects_invalid_payloads() {
        assert!(matches!(decode_png_capture("pas-du-base64!"), Err(AppError::Validation(_))));
        assert!(matches!(decode_png_capture(&BASE64.encode(b"pas un png")), Err(AppError::Validation(_))));
        let png = [0x89u8, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1];
        assert_eq!(decode_png_capture(&BASE64.encode(png)).unwrap(), png);
    }

    #[test]
    fn capture_stem_is_a_safe_timestamped_name() {
        assert_eq!(capture_stem_from("2026-12-17T11:47:21Z"), "console-20261217-114721");
    }

    #[tokio::test]
    async fn connect_session_does_not_overwrite_password_on_failure() {
        let (addr, _fp, _srv) = start_test_server("david", "s3cret").await;
        let db = Mutex::new(store::open_in_memory().unwrap());
        let saved = {
            let conn = db.lock().unwrap();
            store::save_session(&conn, session_input(addr, PasswordChange::Set { value: "premier".into() })).unwrap()
        };
        let ssh = SshManager::new();
        let (tx, _rx) = unbounded_channel();
        let err = connect_session(
            &db,
            &ssh,
            tx,
            ConnectRequest {
                connection_id: "c1".into(),
                session_id: saved.id,
                accept_host_key: true,
                password: Some("mauvais".into()),
                remember_password: true,
                cols: 80,
                rows: 24,
            },
        )
        .await
        .unwrap_err();
        assert!(matches!(err, AppError::AuthFailed));
        let conn = db.lock().unwrap();
        assert_eq!(store::session_secret(&conn, saved.id).unwrap().password.unwrap().as_str(), "premier");
        assert!(!ssh.is_connected("c1"));
    }

    #[tokio::test]
    async fn connect_session_persists_typed_password_only_after_success() {
        let (addr, _fp, _srv) = start_test_server("david", "s3cret").await;
        let db = Mutex::new(store::open_in_memory().unwrap());
        let saved = {
            let conn = db.lock().unwrap();
            store::save_session(&conn, session_input(addr, PasswordChange::Keep)).unwrap()
        };
        let ssh = SshManager::new();
        let (tx, _rx) = unbounded_channel();
        connect_session(
            &db,
            &ssh,
            tx,
            ConnectRequest {
                connection_id: "c1".into(),
                session_id: saved.id,
                accept_host_key: true,
                password: Some("s3cret".into()),
                remember_password: true,
                cols: 80,
                rows: 24,
            },
        )
        .await
        .unwrap();
        assert!(ssh.is_connected("c1"));
        {
            let conn = db.lock().unwrap();
            assert_eq!(store::session_secret(&conn, saved.id).unwrap().password.unwrap().as_str(), "s3cret");
            assert!(store::host_key(&conn, "127.0.0.1", addr.port()).unwrap().is_some());
        }
        // Connexion suivante sans mot de passe saisi : utilise le secret mémorisé et la clé connue.
        let (tx2, _rx2) = unbounded_channel();
        connect_session(
            &db,
            &ssh,
            tx2,
            ConnectRequest {
                connection_id: "c2".into(),
                session_id: saved.id,
                accept_host_key: false,
                password: None,
                remember_password: false,
                cols: 100,
                rows: 30,
            },
        )
        .await
        .unwrap();
        assert!(ssh.is_connected("c2"));
        ssh.disconnect("c2").unwrap();
    }

    #[tokio::test]
    async fn connect_session_opens_two_consoles_for_same_session() {
        let (addr, _fp, _srv) = start_test_server("david", "s3cret").await;
        let db = Mutex::new(store::open_in_memory().unwrap());
        let saved = {
            let conn = db.lock().unwrap();
            store::save_session(&conn, session_input(addr, PasswordChange::Set { value: "s3cret".into() })).unwrap()
        };
        let ssh = SshManager::new();
        let (tx1, _rx1) = unbounded_channel();
        connect_session(
            &db,
            &ssh,
            tx1,
            ConnectRequest {
                connection_id: "c1".into(),
                session_id: saved.id,
                accept_host_key: true,
                password: None,
                remember_password: false,
                cols: 80,
                rows: 24,
            },
        )
        .await
        .unwrap();
        let (tx2, _rx2) = unbounded_channel();
        connect_session(
            &db,
            &ssh,
            tx2,
            ConnectRequest {
                connection_id: "c2".into(),
                session_id: saved.id,
                accept_host_key: false,
                password: None,
                remember_password: false,
                cols: 100,
                rows: 30,
            },
        )
        .await
        .unwrap();
        assert!(ssh.is_connected("c1"));
        assert!(ssh.is_connected("c2"));
        // Fermer la première console ne touche pas la seconde.
        ssh.disconnect("c1").unwrap();
        assert!(!ssh.is_connected("c1"));
        assert!(ssh.is_connected("c2"));
        ssh.disconnect("c2").unwrap();
    }
}
