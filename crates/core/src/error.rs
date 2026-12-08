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

    //Fehler beim Empfangen: Datei anlegen, Block schreiben, Hash passt nicht
    #[error("failed to create file: {path}")]
    Create {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("failed to write file")]
    Write {
        #[source]
        source: io::Error,
    },

    #[error("file hash does not match")]
    HashMismatch,

    #[error("file too large: {size} byte")]
    FileTooLarge { size: u64 },

    #[error("wrong number of chunk hashes: expected {expected}, found {found}")]
    ChunkCountMissmatch { expected: u64, found: usize },

    #[error("manifest hash does not match the chunk hashes")]
    ManifestHashMissmatch,

    #[error("file already exists: {path}")]
    AlreadyExists { path: PathBuf },

    #[error("invalid file name: {name:?}")]
    InvalidFileName { name: String },

    #[error("invalid bitmap: expected {expected} byte, found {found}")]
    InvalidBitmap { expected: usize, found: usize },

    #[error("chunk index {index} out of range ({count} chunks)")]
    ChunkIndexOutOfRange { index: usize, count: usize },
}

pub type Result<T> = std::result::Result<T, CoreError>;
