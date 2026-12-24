//! Error type shared by `qexed_world`.

use thiserror::Error;

pub type WorldResult<T> = Result<T, WorldError>;

#[derive(Debug, Error)]
pub enum WorldError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("nbt: {0}")]
    Nbt(#[from] qexed_nbt::NbtError),
    #[error("data: {0}")]
    Data(String),
    #[error("unknown registry entry `{kind}:{id}`")]
    UnknownEntry { kind: String, id: String },
    #[error("unsupported: {0}")]
    Unsupported(String),
    #[error("generation: {0}")]
    Generation(String),
}
