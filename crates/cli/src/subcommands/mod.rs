pub mod doctor;
pub mod peers;
pub mod receive;
pub mod send;

use pigeonrs_protocol::MAX_DEVICE_NAME_LEN;

/// Name dieses Geräts für das Hello: Rechnername aus der Umgebung
/// (Windows: COMPUTERNAME, Linux/macOS: HOSTNAME), sonst ein Platzhalter.
pub fn device_name() -> String {
    let name = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_default();

    if name.is_empty() || name.len() > MAX_DEVICE_NAME_LEN {
        "pigeonrs".to_string()
    } else {
        name
    }
}
