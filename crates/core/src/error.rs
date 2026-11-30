use std::{io, path::PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("failed to open file: {path}")]
    Open {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("failed to read file: {0}")]
    Read(#[from] io::Error),

    #[error("invalid chunk size {0} byte")]
    InvalidChunkSize(u32),
}

pub type Result<T> = std::result::Result<T, CoreError>;
