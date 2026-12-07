use thiserror::Error;

#[derive(Debug, Error, uniffi::Error)]
pub enum HermitError {
    #[error("Invalid input: {message}")]
    InvalidInput { message: String },

    #[error("Cryptography error: {message}")]
    Crypto { message: String },

    #[error("Authentication or signature verification failed: {message}")]
    Unauthorized { message: String },

    #[error("Creator immunity violation: {message}")]
    CreatorImmunity { message: String },

    #[error("Storage error: {message}")]
    Storage { message: String },

    #[error("Network error: {message}")]
    Network { message: String },

    #[error("Backup error: {message}")]
    Backup { message: String },

    #[error("Payload exceeds 8KB limit ({size} bytes)")]
    PayloadTooLarge { size: u64 },
}

impl From<rusqlite::Error> for HermitError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Storage {
            message: err.to_string(),
        }
    }
}

impl From<serde_json::Error> for HermitError {
    fn from(err: serde_json::Error) -> Self {
        Self::InvalidInput {
            message: err.to_string(),
        }
    }
}

impl From<reqwest::Error> for HermitError {
    fn from(err: reqwest::Error) -> Self {
        Self::Network {
            message: err.to_string(),
        }
    }
}
