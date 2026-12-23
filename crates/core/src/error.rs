use pigeonrs_protocol::{ErrorCode, ProtocolError, RejectReason};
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

    #[error("failed to rename {from} to {to}")]
    Rename {
        from: PathBuf,
        to: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("not all chunks have arrived yet")]
    TransferNotComplete,

    #[error(transparent)]
    Protocol(#[from] ProtocolError),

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

    #[error("unexpected message, expected {expected}")]
    UnexpectedMessage { expected: &'static str },

    #[error("offer too large: {len} byte")]
    OfferTooLarge { len: usize },

    #[error("chunk {index} failed too many times")]
    TooManyRetries { index: usize },

    #[error("receiver rejected the offer: {0:?}")]
    Rejected(RejectReason),

    #[error("error from receiver: {code:?} {message}")]
    RemoteError { code: ErrorCode, message: String },

    #[error("transfer has already ended")]
    TransferEnded,

    #[error("sender was already started")]
    AlreadyStarted,

    #[error("nack for chunk {index} that was never sent")]
    NackForUnsentChunk { index: usize },

    #[error("source file changed during transfer")]
    SourceChanged,
}

impl CoreError {
    /// Welchen `ErrorCode` schickt man der Gegenseite, wenn dieser Fehler durch
    /// eine ungültige Nachricht von ihr entstanden ist?
    pub fn error_code(&self) -> ErrorCode {
        match self {
            CoreError::FileTooLarge { .. } | CoreError::OfferTooLarge { .. } => ErrorCode::TooLarge,
            CoreError::HashMismatch => ErrorCode::HashMismatch,
            CoreError::InvalidChunkSize(_)
            | CoreError::ChunkCountMissmatch { .. }
            | CoreError::ManifestHashMissmatch
            | CoreError::InvalidFileName { .. }
            | CoreError::InvalidBitmap { .. }
            | CoreError::ChunkIndexOutOfRange { .. }
            | CoreError::UnexpectedMessage { .. }
            | CoreError::TransferEnded
            | CoreError::NackForUnsentChunk { .. } => ErrorCode::InvalidMessage,
            CoreError::Open { .. }
            | CoreError::Read(_)
            | CoreError::Create { .. }
            | CoreError::Write { .. }
            | CoreError::Rename { .. }
            | CoreError::TransferNotComplete
            | CoreError::AlreadyExists { .. }
            | CoreError::Protocol(_)
            | CoreError::TooManyRetries { .. }
            | CoreError::Rejected(_)
            | CoreError::RemoteError { .. }
            | CoreError::AlreadyStarted
            | CoreError::SourceChanged => ErrorCode::Internal,
        }
    }
}

pub type Result<T> = std::result::Result<T, CoreError>;
