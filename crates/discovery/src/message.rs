//! Aufbau des Discovery-Pakets: "PGRS" (Magic) gefolgt vom mit postcard kodierten Announce.
use crate::{DiscoveryError, Result};
use serde::{Deserialize, Serialize};

pub const MAGIC: [u8; 4] = *b"PGRS";
pub const MAX_PACKET_LEN: usize = 512;
pub const MAX_NAME_LEN: usize = pigeonrs_protocol::MAX_DEVICE_NAME_LEN;
pub const VERSION: u16 = pigeonrs_protocol::PROTOCOL_VERSION;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
/// Discovery-Nachricht, die ein Gerät regelmäßig per Broadcast ins LAN schickt.
pub struct Announce {
    pub version: u16,
    pub device_name: String,
    pub tcp_port: u16,
    pub fingerprint: Option<[u8; 32]>,
}

impl Announce {
    /// Erstellt ein Announce mit der aktuellen Protokollversion.
    pub fn new(device_name: String, tcp_port: u16, fingerprint: Option<[u8; 32]>) -> Announce {
        Announce {
            version: VERSION,
            device_name,
            tcp_port,
            fingerprint,
        }
    }
    /// Gibt einen Fehler zurück, wenn der Gerätename leer oder zu lang ist.
    /// Baut die Bytes für ein Discovery Paket (übernommen aus lib.rs, davor fn encode)
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let name_len = self.device_name.len();
        if name_len == 0 || name_len > MAX_NAME_LEN {
            return Err(DiscoveryError::InvalidDeviceName { length: name_len });
        }
        let body = postcard::to_allocvec(self).map_err(|e| DiscoveryError::Encode { source: e })?;
        let mut packet = Vec::with_capacity(MAGIC.len() + body.len());
        packet.extend_from_slice(&MAGIC);
        packet.extend_from_slice(&body);
        Ok(packet)
    }

    /// Liest ein empfangenes Paket und prüft Länge, Magic, Version und Gerätename.
    /// lässt postcard::from_bytes das packet wieder in bytes umwandeln 
    pub fn from_bytes(bytes: &[u8]) -> Result<Announce> {
        if bytes.len() < MAGIC.len() || bytes.len() > MAX_PACKET_LEN {
            return Err(DiscoveryError::InvalidPacketLength {
                length: bytes.len(),
            });
        }

        if bytes[0..4] != MAGIC {
            return Err(DiscoveryError::WrongMagic);
        }

        let announce: Announce = postcard::from_bytes(&bytes[MAGIC.len()..])
            .map_err(|e| DiscoveryError::Decode { source: e })?;

        if announce.version != VERSION {
            return Err(DiscoveryError::UnsupportedVersion {
                expected: VERSION,
                found: announce.version,
            });
        }

        let name_len = announce.device_name.len();
        if name_len == 0 || name_len > MAX_NAME_LEN {
            return Err(DiscoveryError::InvalidDeviceName { length: name_len });
        }

        Ok(announce)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Announce {
        Announce::new("Laptop".to_string(), 52530, Some([7; 32]))
    }

    #[test]
    fn roundtrip() {
        let packet = sample().to_bytes().unwrap();
        assert_eq!(Announce::from_bytes(&packet).unwrap(), sample());
    }
    #[test]
    fn rejects_wrong_magic() {
        let mut packet = sample().to_bytes().unwrap();
        packet[0] = b'X';
        assert!(matches!(
            Announce::from_bytes(&packet),
            Err(DiscoveryError::WrongMagic)
        ));
    }
    #[test]
    fn rejects_to_short() {
        let packet = vec![1, 2, 3];
        assert!(matches!(
            Announce::from_bytes(&packet),
            Err(DiscoveryError::InvalidPacketLength { .. })
        ));
    }
    #[test]
    fn rejects_to_long_name() {
        let announce = Announce::new("a".repeat(65), 52530, None);
        assert!(matches!(
            announce.to_bytes(),
            Err(DiscoveryError::InvalidDeviceName { .. })
        ));
    }
    #[test]
    fn rejects_garbage() {
        let mut packet = MAGIC.to_vec();
        packet.extend_from_slice(&[255, 255, 255]);
        assert!(matches!(
            Announce::from_bytes(&packet),
            Err(DiscoveryError::Decode { .. })
        ));
    }

    #[test]
    fn rejects_wrong_version() {
        let mut announce = sample();
        announce.version = 99;
        let packet = announce.to_bytes().unwrap();
        assert!(matches!(
            Announce::from_bytes(&packet),
            Err(DiscoveryError::UnsupportedVersion { .. })
        ));
    }
}
