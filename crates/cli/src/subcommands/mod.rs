pub mod doctor;
pub mod peers;
pub mod receive;
pub mod send;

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
