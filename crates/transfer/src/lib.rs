mod connection;
mod receive;
mod send;
pub use connection::{listen, send_to};
pub use receive::receive_file;
pub use send::send_file;
use std::time::Duration;

use pigeonrs_protocol::MAX_DEVICE_NAME_LEN;

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
pub const IO_TIMEOUT: Duration = Duration::from_secs(30);
pub const SENDER_READ_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, PartialEq)]
pub enum TransferEvent {
    /// Hello ausgetauscht, `peer` ist der gerätename der gegenseite
    Connected { peer: String },
    /// ein chunk wurde gesendet oder empfangen
    Progress {
        done_chunks: usize,
        total_chunks: usize,
    },
    /// datei vollständig übertragen und geprüft
    Finished,
}

// Name des Geräts für Hello
// Env-Var geht nicht, da Shell Variable nicht an Programme weitergegeben wird.
pub fn device_name() -> String {
    let name = gethostname::gethostname().to_string_lossy().into_owned();

    if name.is_empty() || name.len() > MAX_DEVICE_NAME_LEN {
        "pigeonrs".to_string()
    } else {
        name
    }
}

#[cfg(test)]
mod tests;
