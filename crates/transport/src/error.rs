use pigeonrs_protocol::ProtocolError;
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
}

pub type Result<T> = std::result::Result<T, TransportError>;
