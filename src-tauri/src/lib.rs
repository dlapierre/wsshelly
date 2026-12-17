pub mod error;
pub mod library;
pub mod secrets;
pub mod ssh;
pub mod store;

use std::sync::{Arc, Mutex, MutexGuard};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine as _;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};
use zeroize::Zeroizing;

use error::AppError;
use ssh::{SessionId, SshEvent, SshManager};

pub struct AppState {
    pub db: Mutex<rusqlite::Connection>,
    pub ssh: Arc<SshManager>,
    pub events: UnboundedSender<SshEvent>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SshDataPayload {
    session_id: SessionId,
    data: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SshClosedPayload {
    session_id: SessionId,
    reason: Option<String>,
}

fn lock_db(state: &AppState) -> MutexGuard<'_, rusqlite::Connection> {
    state.db.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Mot de passe saisi prioritaire ; sinon celui stocké ; sinon erreur.
fn choose_password(
    typed: Option<String>,
    stored: Option<Zeroizing<String>>,
) -> Result<Zeroizing<String>, AppError> {
    if let Some(typed) = typed.filter(|p| !p.is_empty()) {
        return Ok(Zeroizing::new(typed));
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

#[tauri::command]
async fn ssh_connect(
    state: State<'_, AppState>,
    session_id: SessionId,
    accept_host_key: bool,
    password: Option<String>,
    remember_password: bool,
    cols: u32,
    rows: u32,
) -> Result<(), AppError> {
    // Verrous de base toujours relâchés avant le moindre `.await`.
    let (secret, known) = {
        let db = lock_db(&state);
        let secret = store::session_secret(&db, session_id)?;
        let known = store::host_key(&db, &secret.host, secret.port)?;
        (secret, known)
    };
    let typed = password.filter(|p| !p.is_empty());
    if let Some(value) = &typed {
        if remember_password {
            store::set_session_password(&lock_db(&state), session_id, value)?;
        }
    }
    let chosen = choose_password(typed, secret.password)?;
    let _ = state.ssh.disconnect(session_id);
    let params = ssh::ConnectParams {
        session_id,
        host: secret.host.clone(),
        port: secret.port,
        username: secret.username.clone(),
        password: chosen,
        cols,
        rows,
        known,
        accept_host_key,
    };
    let (conn, new_host_key) = ssh::connect(params, state.events.clone()).await?;
    if let Some(key) = new_host_key {
        store::save_host_key(&lock_db(&state), &secret.host, secret.port, &key)?;
    }
    state.ssh.insert(conn);
    Ok(())
}

#[tauri::command]
fn ssh_disconnect(state: State<AppState>, session_id: SessionId) -> Result<(), AppError> {
    state.ssh.disconnect(session_id)
}

#[tauri::command]
fn ssh_send(state: State<AppState>, session_id: SessionId, data: String) -> Result<(), AppError> {
    let bytes = BASE64
        .decode(data.as_bytes())
        .map_err(|_| AppError::Validation("données terminal invalides".into()))?;
    state.ssh.send_input(session_id, bytes)
}

#[tauri::command]
fn ssh_resize(state: State<AppState>, session_id: SessionId, cols: u32, rows: u32) -> Result<(), AppError> {
    state.ssh.resize(session_id, cols, rows)
}

#[tauri::command]
fn ssh_run(
    state: State<AppState>,
    session_id: SessionId,
    command_id: i64,
    execute: bool,
) -> Result<(), AppError> {
    let body = library::command_body(&lock_db(&state), command_id)?;
    state.ssh.run_text(session_id, &body, execute)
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
                        SshEvent::Data { session_id, data } => {
                            let _ = app_handle.emit(
                                "ssh://data",
                                SshDataPayload { session_id, data: BASE64.encode(data) },
                            );
                        }
                        SshEvent::Closed { session_id, reason } => {
                            bridge_ssh.remove(session_id);
                            let _ = app_handle.emit(
                                "ssh://closed",
                                SshClosedPayload { session_id, reason },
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
            set_favorite
        ])
        .run(tauri::generate_context!())
        .expect("erreur au lancement de WSShelly");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choose_password_prefers_typed_then_stored_else_requires() {
        assert_eq!(choose_password(Some("saisi".into()), Some(Zeroizing::new("stocke".into()))).unwrap().as_str(), "saisi");
        assert_eq!(choose_password(None, Some(Zeroizing::new("stocke".into()))).unwrap().as_str(), "stocke");
        assert_eq!(choose_password(Some(String::new()), Some(Zeroizing::new("stocke".into()))).unwrap().as_str(), "stocke");
        assert!(matches!(choose_password(None, None), Err(AppError::PasswordRequired)));
        assert!(matches!(choose_password(Some(String::new()), None), Err(AppError::PasswordRequired)));
    }
}
