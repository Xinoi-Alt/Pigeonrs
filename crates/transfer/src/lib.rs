mod connection;
mod engine;
mod error;
mod receive;
mod send;
mod throughput;
pub use connection::send_to;
pub use engine::{Command, EngineConfig, Event, TransferId, start};
pub use error::{Result, TransferError};
pub use receive::receive_file;
pub use send::send_file;
use std::time::Duration;
pub use throughput::Throughput;

use pigeonrs_protocol::MAX_DEVICE_NAME_LEN;

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
pub const IO_TIMEOUT: Duration = Duration::from_secs(30);
pub const SENDER_READ_TIMEOUT: Duration = Duration::from_secs(300);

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
