//! Verbindung zwischen Oberfläche und Übertragung.
//! CLI und App schicken Aufträge, die Engine meldet, was passiert.
use pigeonrs_protocol::RejectReason;
use std::net::SocketAddr;
use std::path::PathBuf;

// Nummer einer Übertragung.
pub type TransferId = u64;

/// Befehl von der Oberfläche an die Engine.
#[derive(Debug, Clone)]
pub enum Command {
    Send { path: PathBuf, addr: SocketAddr },
    Listen { port: u16, target_dir: PathBuf },
    Accept { id: TransferId },
    Reject { id: TransferId },
}

/// Meldung von der Engine an die Oberfläche.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Listening {
        port: u16,
    },
    ListenFailed {
        error: String,
    },
    Connected {
        id: TransferId,
        peer: String,
    },
    Incoming {
        id: TransferId,
        file_name: String,
        file_size: u64,
    },
    Progress {
        id: TransferId,
        done_chunks: usize,
        total_chunks: usize,
    },
    Finished {
        id: TransferId,
    },
    Rejected {
        id: TransferId,
        reason: RejectReason,
    },
    Failed {
        id: TransferId,
        error: String,
    },
}
