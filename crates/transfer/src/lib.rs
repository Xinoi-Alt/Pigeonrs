mod connection;
mod engine;
mod receive;
mod send;
pub use connection::{listen, send_to};
pub use engine::{Command, EngineConfig, Event, TransferId, start};
pub use receive::receive_file;
pub use send::send_file;

use pigeonrs_protocol::MAX_DEVICE_NAME_LEN;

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
