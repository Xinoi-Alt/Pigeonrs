use pigeonrs_core::CoreError;
use pigeonrs_transport::TransportError;
use std::error::Error as StdError;
use std::io;
use std::net::SocketAddr;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TransferError {
    #[error("failed to connect to {addr}")]
    Connect {
        addr: SocketAddr,
        #[source]
        source: io::Error,
    },

    // transparent -> Ursache wird von innerem Fehler (Transport) übernommen
    #[error(transparent)]
    Core(#[from] CoreError),

    #[error(transparent)]
    Transport(#[from] TransportError),

    #[error("IO error")]
    Io(#[from] io::Error),

    #[error("invalid filename")]
    InvalidFilename,

    #[error("invalid offer: {0}")]
    InvalidOffer(CoreError),

    #[error("error when receiving: {0}")]
    Receive(CoreError),

    #[error("Error -> {peer}: {error}")]
    Send { peer: String, error: CoreError },

    #[error("transfer failed to {peer}")]
    Failed { peer: String },

    #[error("interner Fehler: {0}")]
    Internal(&'static str),
}

pub type Result<T> = std::result::Result<T, TransferError>;

/// Fehler mit Ursachen zurückgeben in einer Zeile
pub(crate) fn error_chain(error: &dyn StdError) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text.push_str(&format!(": {cause}"));
        source = cause.source();
    }
    text
}
