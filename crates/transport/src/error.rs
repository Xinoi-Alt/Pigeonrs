use pigeonrs_protocol::{ErrorCode, ProtocolError};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TransportError {
    #[error("failed to bind to {address}")]
    Bind {
        address: String,
        source: std::io::Error,
    },

    #[error("connection failed")]
    Accept { source: std::io::Error },

    #[error("peer {address} unreachable")]
    Connect {
        address: String,
        source: std::io::Error,
    },

    #[error("reading or writing error")]
    Io {
        #[from]
        source: std::io::Error,
    },

    //Fehler beim Framing: Nachricht zu groß, leer oder nicht lesbar
    #[error("message too large: {len} bytes")]
    MessageTooLarge { len: usize },

    #[error("empty message")]
    EmptyMessage,

    #[error("invalid message")]
    InvalidMessage {
        #[from]
        source: ProtocolError,
    },
    //Fehler beim Zusammensetzen der Frames
    #[error("invalid frame")]
    InvalidFrame,

    //Fehler beim Handshake (Hello)
    #[error("protocol version mismatch: expected {expected}, found {found}")]
    VersionMismatch { expected: u16, found: u16 },

    #[error("unexpected message during handshake")]
    UnexpectedMessage,

    #[error("peer sent error {code:?}: {message}")]
    PeerError { code: ErrorCode, message: String },
}

pub type Result<T> = std::result::Result<T, TransportError>;
