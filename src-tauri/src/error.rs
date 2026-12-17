#[derive(Debug, thiserror::Error, serde::Serialize)]
#[serde(tag = "code", content = "detail", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum AppError {
    #[error("session introuvable")]
    SessionNotFound,
    #[error("commande introuvable")]
    CommandNotFound,
    #[error("dossier introuvable")]
    FolderNotFound,
    #[error("{0}")]
    Validation(String),
    #[error("un dossier « {0} » existe déjà à cet emplacement")]
    FolderNameConflict(String),
    #[error("mot de passe requis")]
    PasswordRequired,
    #[error("clé d'hôte inconnue")]
    HostKeyUnknown { fingerprint: String, key_type: String },
    #[error("clé d'hôte modifiée : attendue {expected}, reçue {got}")]
    HostKeyMismatch { expected: String, got: String },
    #[error("authentification refusée par le serveur")]
    AuthFailed,
    #[error("session non connectée")]
    NotConnected,
    #[error("connexion SSH impossible : {0}")]
    Ssh(String),
    #[error("erreur de stockage : {0}")]
    Store(String),
    #[error("erreur de chiffrement : {0}")]
    Crypto(String),
    #[error("enregistrement de la capture impossible : {0}")]
    Capture(String),
}

impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        AppError::Store(e.to_string())
    }
}
