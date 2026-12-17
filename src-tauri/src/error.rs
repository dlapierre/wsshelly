#[derive(Debug, thiserror::Error, serde::Serialize)]
#[serde(tag = "code", content = "detail", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum AppError {
    #[error("erreur de chiffrement : {0}")]
    Crypto(String),
}
