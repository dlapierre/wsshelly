use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use russh::client::{self, Handle};
use russh::keys::{HashAlg, PublicKeyOrCertificate};
use russh::{ChannelMsg, Disconnect};
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};
use tokio::task::JoinHandle;
use zeroize::Zeroizing;

use crate::error::AppError;
use crate::store::HostKey;

pub type SessionId = i64;

/// Identifiant d'une console/connexion (un onglet). Plusieurs connexions peuvent
/// partager la même session (même hôte) : tout le gestionnaire SSH est indexé par
/// `ConnectionId`, pas par session.
pub type ConnectionId = String;

/// Événements émis par une connexion SSH vers la couche applicative.
/// `generation` identifie la connexion : les événements d'une connexion remplacée
/// (même `connection_id`) sont ignorés par le pont.
pub enum SshEvent {
    Data { connection_id: ConnectionId, generation: u64, data: Vec<u8> },
    Closed { connection_id: ConnectionId, generation: u64, reason: Option<String> },
}

/// Chaque nouvelle connexion SSH reçoit une génération unique, y compris pour un même onglet.
static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);

pub struct ConnectParams {
    pub connection_id: ConnectionId,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: Zeroizing<String>,
    pub cols: u32,
    pub rows: u32,
    pub known: Option<HostKey>,
    pub accept_host_key: bool,
}

enum SshRequest {
    Input(Vec<u8>),
    Resize { cols: u32, rows: u32 },
    Close,
}

pub struct SshConnection {
    connection_id: ConnectionId,
    generation: u64,
    tx: UnboundedSender<SshRequest>,
    _task: JoinHandle<()>,
}

impl SshConnection {
    pub fn connection_id(&self) -> &str {
        &self.connection_id
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn send_input(&self, data: Vec<u8>) -> Result<(), AppError> {
        self.tx.send(SshRequest::Input(data)).map_err(|_| AppError::NotConnected)
    }

    pub fn resize(&self, cols: u32, rows: u32) -> Result<(), AppError> {
        self.tx.send(SshRequest::Resize { cols, rows }).map_err(|_| AppError::NotConnected)
    }

    pub fn close(&self) {
        let _ = self.tx.send(SshRequest::Close);
    }
}

#[derive(Clone, Debug)]
enum SeenKey {
    None,
    Unknown { key_type: String, fingerprint: String },
    Mismatch { expected: String, got: String },
    Unsupported,
}

struct ClientHandler {
    known: Option<HostKey>,
    accept_new: bool,
    seen: Arc<Mutex<SeenKey>>,
}

impl client::Handler for ClientHandler {
    type Error = russh::Error;

    async fn check_server_key(&mut self, key: &PublicKeyOrCertificate) -> Result<bool, Self::Error> {
        let public_key = match key {
            PublicKeyOrCertificate::PublicKey { key, .. } => key.clone(),
            PublicKeyOrCertificate::Certificate(_) => {
                *self.seen.lock().unwrap() = SeenKey::Unsupported;
                return Ok(false);
            }
        };
        let fingerprint = public_key.fingerprint(HashAlg::Sha256).to_string();
        let key_type = public_key.algorithm().to_string();
        match &self.known {
            Some(known) if known.fingerprint == fingerprint => Ok(true),
            Some(known) => {
                *self.seen.lock().unwrap() = SeenKey::Mismatch {
                    expected: known.fingerprint.clone(),
                    got: fingerprint,
                };
                Ok(false)
            }
            None => {
                *self.seen.lock().unwrap() = SeenKey::Unknown { key_type, fingerprint };
                Ok(self.accept_new)
            }
        }
    }
}

fn ssh_err(e: russh::Error) -> AppError {
    AppError::Ssh(e.to_string())
}

/// Ouvre une session SSH interactive (PTY + shell).
///
/// - `Err(HostKeyUnknown)` si la clé du serveur est inconnue et non acceptée ;
/// - `Err(HostKeyMismatch)` si elle diffère de `known` ;
/// - `Ok((conn, Some(clé)))` si une clé inconnue vient d'être acceptée (à persister par l'appelant).
pub async fn connect(
    params: ConnectParams,
    events: UnboundedSender<SshEvent>,
) -> Result<(SshConnection, Option<HostKey>), AppError> {
    let seen = Arc::new(Mutex::new(SeenKey::None));
    let handler = ClientHandler {
        known: params.known.clone(),
        accept_new: params.accept_host_key,
        seen: seen.clone(),
    };
    let config = Arc::new(client::Config { inactivity_timeout: None, ..Default::default() });
    let mut handle: Handle<ClientHandler> =
        match client::connect(config, (params.host.as_str(), params.port), handler).await {
            Ok(handle) => handle,
            Err(e) => {
                let seen = seen.lock().unwrap().clone();
                return Err(match seen {
                    SeenKey::Unknown { key_type, fingerprint } => {
                        AppError::HostKeyUnknown { fingerprint, key_type }
                    }
                    SeenKey::Mismatch { expected, got } => AppError::HostKeyMismatch { expected, got },
                    SeenKey::Unsupported => {
                        AppError::Ssh("clé d'hôte de type certificat non prise en charge".into())
                    }
                    SeenKey::None => AppError::Ssh(e.to_string()),
                });
            }
        };

    let auth = handle
        .authenticate_password(params.username.as_str(), params.password.as_str())
        .await
        .map_err(ssh_err)?;
    if !auth.success() {
        // Repli keyboard-interactive : mêmes réponses que le mot de passe.
        let mut response = handle
            .authenticate_keyboard_interactive_start(params.username.as_str(), None::<String>)
            .await
            .map_err(ssh_err)?;
        loop {
            match response {
                client::KeyboardInteractiveAuthResponse::Success => break,
                client::KeyboardInteractiveAuthResponse::Failure { .. } => {
                    return Err(AppError::AuthFailed)
                }
                client::KeyboardInteractiveAuthResponse::InfoRequest { prompts, .. } => {
                    let answers = vec![params.password.as_str().to_string(); prompts.len()];
                    response = handle
                        .authenticate_keyboard_interactive_respond(answers)
                        .await
                        .map_err(ssh_err)?;
                }
            }
        }
    }

    let mut channel = handle.channel_open_session().await.map_err(ssh_err)?;
    channel
        .request_pty(false, "xterm-256color", params.cols, params.rows, 0, 0, &[])
        .await
        .map_err(ssh_err)?;
    channel.request_shell(true).await.map_err(ssh_err)?;

    let new_host_key = match seen.lock().unwrap().clone() {
        SeenKey::Unknown { key_type, fingerprint } => Some(HostKey { key_type, fingerprint }),
        _ => None,
    };

    let (tx, mut rx) = unbounded_channel::<SshRequest>();
    let connection_id = params.connection_id;
    let generation = NEXT_GENERATION.fetch_add(1, Ordering::Relaxed);
    let task_events = events;
    let task_connection_id = connection_id.clone();
    let task = tokio::spawn(async move {
        loop {
            tokio::select! {
                request = rx.recv() => match request {
                    Some(SshRequest::Input(bytes)) => {
                        if channel.data(&bytes[..]).await.is_err() {
                            break;
                        }
                    }
                    Some(SshRequest::Resize { cols, rows }) => {
                        let _ = channel.window_change(cols, rows, 0, 0).await;
                    }
                    Some(SshRequest::Close) | None => {
                        let _ = channel.eof().await;
                        let _ = handle.disconnect(Disconnect::ByApplication, "", "fr").await;
                        break;
                    }
                },
                msg = channel.wait() => match msg {
                    Some(ChannelMsg::Data { data }) | Some(ChannelMsg::ExtendedData { data, .. }) => {
                        let _ = task_events.send(SshEvent::Data {
                            connection_id: task_connection_id.clone(),
                            generation,
                            data: data.to_vec(),
                        });
                    }
                    Some(ChannelMsg::Eof) | Some(ChannelMsg::Close) | None => break,
                    _ => {}
                }
            }
        }
        let _ = task_events.send(SshEvent::Closed {
            connection_id: task_connection_id,
            generation,
            reason: None,
        });
    });

    Ok((SshConnection { connection_id, generation, tx, _task: task }, new_host_key))
}

/// Envoie `body + "\r"` si `execute`, `body` seul sinon (insertion sans exécution).
pub fn run_text(conn: &SshConnection, body: &str, execute: bool) -> Result<(), AppError> {
    if body.contains('\n') || body.contains('\r') {
        return Err(AppError::Validation(
            "La commande doit tenir sur une seule ligne".into(),
        ));
    }
    let payload = if execute { format!("{body}\r") } else { body.to_string() };
    conn.send_input(payload.into_bytes())
}

#[derive(Default)]
pub struct SshManager {
    conns: Mutex<HashMap<ConnectionId, SshConnection>>,
}

impl SshManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&self, conn: SshConnection) {
        let key = conn.connection_id.clone();
        let previous = self.conns.lock().unwrap().insert(key, conn);
        if let Some(previous) = previous {
            previous.close();
        }
    }

    /// Retire la connexion `id` seulement si sa génération est encore `generation`.
    /// Un `Closed` retardé d'une ancienne connexion ne peut donc pas retirer la nouvelle.
    pub fn remove_if(&self, id: &str, generation: u64) -> bool {
        let mut conns = self.conns.lock().unwrap();
        if conns.get(id).is_some_and(|conn| conn.generation == generation) {
            conns.remove(id);
            true
        } else {
            false
        }
    }

    /// Vrai si la connexion `generation` est toujours la connexion courante de `id`.
    pub fn is_current(&self, id: &str, generation: u64) -> bool {
        self.conns
            .lock()
            .unwrap()
            .get(id)
            .is_some_and(|conn| conn.generation == generation)
    }

    pub fn is_connected(&self, id: &str) -> bool {
        self.conns.lock().unwrap().contains_key(id)
    }

    fn with_conn<T>(&self, id: &str, f: impl FnOnce(&SshConnection) -> Result<T, AppError>) -> Result<T, AppError> {
        let guard = self.conns.lock().unwrap();
        let conn = guard.get(id).ok_or(AppError::NotConnected)?;
        f(conn)
    }

    pub fn send_input(&self, id: &str, data: Vec<u8>) -> Result<(), AppError> {
        self.with_conn(id, |conn| conn.send_input(data))
    }

    pub fn resize(&self, id: &str, cols: u32, rows: u32) -> Result<(), AppError> {
        self.with_conn(id, |conn| conn.resize(cols, rows))
    }

    pub fn run_text(&self, id: &str, body: &str, execute: bool) -> Result<(), AppError> {
        self.with_conn(id, |conn| run_text(conn, body, execute))
    }

    pub fn disconnect(&self, id: &str) -> Result<(), AppError> {
        let conn = self.conns.lock().unwrap().remove(id).ok_or(AppError::NotConnected)?;
        conn.close();
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod test_server {
    use russh::keys::{Algorithm, HashAlg, PrivateKey};
    use russh::server::{self, Auth, Msg as ServerMsg, Server as _, Session as ServerSession};
    use russh::{Channel, ChannelId, Pty};
    use std::net::SocketAddr;
    use std::sync::Arc;
    use std::time::Duration;
    use tokio::net::TcpListener;
    use tokio::task::JoinHandle;

    #[derive(Clone)]
    struct TestServer {
        username: String,
        password: String,
    }

    struct TestHandler {
        username: String,
        password: String,
        line: Vec<u8>,
    }

    impl server::Server for TestServer {
        type Handler = TestHandler;
        fn new_client(&mut self, _: Option<SocketAddr>) -> TestHandler {
            TestHandler {
                username: self.username.clone(),
                password: self.password.clone(),
                line: Vec::new(),
            }
        }
    }

    impl server::Handler for TestHandler {
        type Error = russh::Error;

        async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
            if user == self.username && password == self.password {
                Ok(Auth::Accept)
            } else {
                Ok(Auth::Reject { proceed_with_methods: None, partial_success: false })
            }
        }

        async fn channel_open_session(
            &mut self,
            _channel: Channel<ServerMsg>,
            reply: server::ChannelOpenHandle,
            _session: &mut ServerSession,
        ) -> Result<(), Self::Error> {
            reply.accept().await;
            Ok(())
        }

        async fn pty_request(
            &mut self,
            _channel: ChannelId,
            _term: &str,
            _cols: u32,
            _rows: u32,
            _pw: u32,
            _ph: u32,
            _modes: &[(Pty, u32)],
            _session: &mut ServerSession,
        ) -> Result<(), Self::Error> {
            Ok(())
        }

        async fn shell_request(
            &mut self,
            channel: ChannelId,
            session: &mut ServerSession,
        ) -> Result<(), Self::Error> {
            session.data(channel, b"$ ".to_vec())?;
            Ok(())
        }

        async fn data(
            &mut self,
            channel: ChannelId,
            data: &[u8],
            session: &mut ServerSession,
        ) -> Result<(), Self::Error> {
            for &b in data {
                if b == b'\r' || (b == b'\n' && !self.line.is_empty()) {
                    let mut resp = b"ran:".to_vec();
                    resp.extend_from_slice(&self.line);
                    resp.extend_from_slice(b"\r\n$ ");
                    self.line.clear();
                    session.data(channel, resp)?;
                } else if b != b'\n' {
                    self.line.push(b);
                }
            }
            Ok(())
        }
    }

    pub(crate) async fn start_test_server(
        username: &str,
        password: &str,
    ) -> (SocketAddr, String, JoinHandle<()>) {
        let host_key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
        let fingerprint = host_key.public_key().fingerprint(HashAlg::Sha256).to_string();
        let config = Arc::new(server::Config {
            keys: vec![host_key],
            auth_rejection_time: Duration::from_millis(10),
            auth_rejection_time_initial: Some(Duration::ZERO),
            ..Default::default()
        });
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let mut server = TestServer { username: username.to_string(), password: password.to_string() };
        let task = tokio::spawn(async move {
            let _ = server.run_on_socket(config, &listener).await;
        });
        (addr, fingerprint, task)
    }
}

#[cfg(test)]
mod tests {
    use super::test_server::start_test_server;
    use super::*;
    use crate::error::AppError;
    use crate::store::HostKey;
    use std::net::SocketAddr;
    use std::time::Duration;
    use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};
    use zeroize::Zeroizing;

    fn connect_params(
        connection_id: &str,
        addr: SocketAddr,
        password: &str,
        known: Option<HostKey>,
        accept: bool,
    ) -> ConnectParams {
        ConnectParams {
            connection_id: connection_id.into(),
            host: "127.0.0.1".into(),
            port: addr.port(),
            username: "david".into(),
            password: Zeroizing::new(password.to_string()),
            cols: 80,
            rows: 24,
            known,
            accept_host_key: accept,
        }
    }

    fn params(addr: SocketAddr, password: &str, known: Option<HostKey>, accept: bool) -> ConnectParams {
        connect_params("c1", addr, password, known, accept)
    }

    async fn connect_test(
        addr: SocketAddr,
        password: &str,
        known: Option<HostKey>,
        accept: bool,
    ) -> (
        Result<(SshConnection, Option<HostKey>), AppError>,
        UnboundedReceiver<SshEvent>,
    ) {
        let (tx, rx) = unbounded_channel();
        let result = connect(params(addr, password, known, accept), tx).await;
        (result, rx)
    }

    async fn next_data(rx: &mut UnboundedReceiver<SshEvent>, timeout: Duration) -> Option<Vec<u8>> {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            match tokio::time::timeout_at(deadline, rx.recv()).await {
                Ok(Some(SshEvent::Data { data, .. })) => return Some(data),
                Ok(Some(SshEvent::Closed { .. })) | Ok(None) => return None,
                Err(_) => return None,
            }
        }
    }

    async fn next_closed(
        rx: &mut UnboundedReceiver<SshEvent>,
        timeout: Duration,
    ) -> Option<Option<String>> {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            match tokio::time::timeout_at(deadline, rx.recv()).await {
                Ok(Some(SshEvent::Closed { reason, .. })) => return Some(reason),
                Ok(Some(SshEvent::Data { .. })) => continue,
                Ok(None) | Err(_) => return None,
            }
        }
    }

    #[tokio::test]
    async fn unknown_host_key_is_reported_without_accept() {
        let (addr, fp, _srv) = start_test_server("david", "s3cret").await;
        let (res, _rx) = connect_test(addr, "s3cret", None, false).await;
        match res {
            Err(AppError::HostKeyUnknown { fingerprint, key_type }) => {
                assert_eq!(fingerprint, fp);
                assert_eq!(key_type, "ssh-ed25519");
            }
            other => panic!("attendu HostKeyUnknown, obtenu {:?}", other.map(|_| ())),
        }
    }

    #[tokio::test]
    async fn accepting_unknown_host_key_returns_it_and_opens_shell() {
        let (addr, fp, _srv) = start_test_server("david", "s3cret").await;
        let (res, mut rx) = connect_test(addr, "s3cret", None, true).await;
        let (conn, new_key) = res.unwrap();
        assert_eq!(new_key, Some(HostKey { key_type: "ssh-ed25519".into(), fingerprint: fp }));
        let prompt = next_data(&mut rx, Duration::from_secs(2)).await.unwrap();
        assert_eq!(prompt, b"$ ");
        conn.send_input(b"echo hi\r".to_vec()).unwrap();
        let out = next_data(&mut rx, Duration::from_secs(2)).await.unwrap();
        assert_eq!(out, b"ran:echo hi\r\n$ ");
        conn.close();
        assert!(next_closed(&mut rx, Duration::from_secs(2)).await.is_some());
    }

    #[tokio::test]
    async fn known_matching_host_key_connects_without_new_key() {
        let (addr, fp, _srv) = start_test_server("david", "s3cret").await;
        let known = Some(HostKey { key_type: "ssh-ed25519".into(), fingerprint: fp });
        let (res, _rx) = connect_test(addr, "s3cret", known, false).await;
        assert!(res.unwrap().1.is_none());
    }

    #[tokio::test]
    async fn changed_host_key_is_refused() {
        let (addr, fp, _srv) = start_test_server("david", "s3cret").await;
        let known = Some(HostKey { key_type: "ssh-ed25519".into(), fingerprint: "SHA256:different".into() });
        let (res, _rx) = connect_test(addr, "s3cret", known, true).await;
        match res {
            Err(AppError::HostKeyMismatch { expected, got }) => {
                assert_eq!(expected, "SHA256:different");
                assert_eq!(got, fp);
            }
            _ => panic!("attendu HostKeyMismatch"),
        }
    }

    #[tokio::test]
    async fn wrong_password_is_rejected() {
        let (addr, _fp, _srv) = start_test_server("david", "s3cret").await;
        let (res, _rx) = connect_test(addr, "mauvais", None, true).await;
        assert!(matches!(res, Err(AppError::AuthFailed)));
    }

    #[tokio::test]
    async fn raw_bytes_are_streamed_unchanged() {
        let (addr, _fp, _srv) = start_test_server("david", "s3cret").await;
        let (res, mut rx) = connect_test(addr, "s3cret", None, true).await;
        let (conn, _) = res.unwrap();
        assert_eq!(next_data(&mut rx, Duration::from_secs(2)).await.unwrap(), b"$ ");
        let payload: &[u8] = &[0xC3, 0xA9, 0xFF, 0x00, 0x1B, 0x5B, 0x41];
        conn.send_input(payload.to_vec()).unwrap();
        conn.send_input(b"\r".to_vec()).unwrap();
        let out = next_data(&mut rx, Duration::from_secs(2)).await.unwrap();
        let mut expected = b"ran:".to_vec();
        expected.extend_from_slice(payload);
        expected.extend_from_slice(b"\r\n$ ");
        assert_eq!(out, expected);
    }

    #[tokio::test]
    async fn run_text_inserts_without_executing_then_executes() {
        let (addr, _fp, _srv) = start_test_server("david", "s3cret").await;
        let (res, mut rx) = connect_test(addr, "s3cret", None, true).await;
        let (conn, _) = res.unwrap();
        assert_eq!(next_data(&mut rx, Duration::from_secs(2)).await.unwrap(), b"$ ");
        run_text(&conn, "echo hi", false).unwrap();
        assert!(next_data(&mut rx, Duration::from_millis(250)).await.is_none(), "l'insertion ne doit rien exécuter");
        conn.send_input(b"\r".to_vec()).unwrap();
        assert_eq!(next_data(&mut rx, Duration::from_secs(2)).await.unwrap(), b"ran:echo hi\r\n$ ");
        run_text(&conn, "uptime", true).unwrap();
        assert_eq!(next_data(&mut rx, Duration::from_secs(2)).await.unwrap(), b"ran:uptime\r\n$ ");
        assert!(matches!(run_text(&conn, "ls\nwhoami", true), Err(AppError::Validation(m)) if m == "La commande doit tenir sur une seule ligne"));
    }

    #[tokio::test]
    async fn manager_disconnect_then_run_fails_not_connected() {
        let (addr, _fp, _srv) = start_test_server("david", "s3cret").await;
        let (res, mut rx) = connect_test(addr, "s3cret", None, true).await;
        let (conn, _) = res.unwrap();
        let id = conn.connection_id().to_string();
        let manager = SshManager::new();
        manager.insert(conn);
        assert!(manager.is_connected(&id));
        assert_eq!(next_data(&mut rx, Duration::from_secs(2)).await.unwrap(), b"$ ");
        manager.run_text(&id, "id", false).unwrap();
        assert!(next_data(&mut rx, Duration::from_millis(250)).await.is_none());
        manager.disconnect(&id).unwrap();
        assert!(next_closed(&mut rx, Duration::from_secs(2)).await.is_some());
        assert!(!manager.is_connected(&id));
        assert!(matches!(manager.run_text(&id, "id", true), Err(AppError::NotConnected)));
        assert!(matches!(manager.send_input(&id, b"x".to_vec()), Err(AppError::NotConnected)));
        assert!(matches!(manager.resize(&id, 80, 24), Err(AppError::NotConnected)));
        assert!(matches!(manager.disconnect(&id), Err(AppError::NotConnected)));
    }

    #[tokio::test]
    async fn manager_routes_resize_and_rejects_unknown_session() {
        let (addr, _fp, _srv) = start_test_server("david", "s3cret").await;
        let (res, mut rx) = connect_test(addr, "s3cret", None, true).await;
        let (conn, _) = res.unwrap();
        let id = conn.connection_id().to_string();
        let manager = SshManager::new();
        manager.insert(conn);
        assert_eq!(next_data(&mut rx, Duration::from_secs(2)).await.unwrap(), b"$ ");
        manager.resize(&id, 120, 40).unwrap();
        manager.send_input(&id, b"echo ok\r".to_vec()).unwrap();
        assert_eq!(next_data(&mut rx, Duration::from_secs(2)).await.unwrap(), b"ran:echo ok\r\n$ ");
        assert!(matches!(manager.run_text("inconnue", "ls", true), Err(AppError::NotConnected)));
    }

    #[tokio::test]
    async fn two_connections_same_session_are_independent() {
        let (addr, _fp, _srv) = start_test_server("david", "s3cret").await;
        let (tx1, mut rx1) = unbounded_channel();
        let (conn1, _) = connect(connect_params("c1", addr, "s3cret", None, true), tx1).await.unwrap();
        let (tx2, mut rx2) = unbounded_channel();
        let (conn2, _) = connect(connect_params("c2", addr, "s3cret", None, true), tx2).await.unwrap();
        let manager = SshManager::new();
        manager.insert(conn1);
        manager.insert(conn2);
        assert!(manager.is_connected("c1"));
        assert!(manager.is_connected("c2"));
        assert_eq!(next_data(&mut rx1, Duration::from_secs(2)).await.unwrap(), b"$ ");
        assert_eq!(next_data(&mut rx2, Duration::from_secs(2)).await.unwrap(), b"$ ");
        manager.send_input("c1", b"echo un\r".to_vec()).unwrap();
        assert_eq!(next_data(&mut rx1, Duration::from_secs(2)).await.unwrap(), b"ran:echo un\r\n$ ");
        assert!(
            next_data(&mut rx2, Duration::from_millis(200)).await.is_none(),
            "la console 2 ne doit pas recevoir la sortie de la console 1"
        );
        manager.disconnect("c1").unwrap();
        assert!(next_closed(&mut rx1, Duration::from_secs(2)).await.is_some());
        assert!(!manager.is_connected("c1"));
        assert!(manager.is_connected("c2"));
        manager.run_text("c2", "uptime", true).unwrap();
        assert_eq!(next_data(&mut rx2, Duration::from_secs(2)).await.unwrap(), b"ran:uptime\r\n$ ");
    }

    #[tokio::test]
    async fn stale_closed_generation_cannot_remove_new_connection() {
        let (addr, _fp, _srv) = start_test_server("david", "s3cret").await;
        let (res1, _rx1) = connect_test(addr, "s3cret", None, true).await;
        let (conn1, _) = res1.unwrap();
        let gen1 = conn1.generation();
        let manager = SshManager::new();
        manager.insert(conn1);
        let (res2, _rx2) = connect_test(addr, "s3cret", None, true).await;
        let (conn2, _) = res2.unwrap();
        let gen2 = conn2.generation();
        assert_ne!(gen1, gen2);
        manager.insert(conn2);
        assert!(!manager.remove_if("c1", gen1), "un Closed d'une ancienne génération ne doit pas retirer la nouvelle connexion");
        assert!(manager.is_connected("c1"));
        assert!(manager.is_current("c1", gen2));
        assert!(!manager.is_current("c1", gen1));
        assert!(manager.remove_if("c1", gen2));
        assert!(!manager.is_connected("c1"));
    }
}
