use crate::{DiscoveryError, Result};

pub const MAGIC: [u8; 4] = *b"PGRS";
pub const MAX_PACKET_LEN: usize = HEADER_LEN + MAX_NAME_LEN;
pub const MAX_NAME_LEN: usize = pigeonrs_protocol::MAX_DEVICE_NAME_LEN;
pub const VERSION: u16 = pigeonrs_protocol::PROTOCOL_VERSION;
pub const HEADER_LEN: usize = 8;
pub const MIN_PACKET_LEN: usize = HEADER_LEN + 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Announce {
    pub device_name: String,
    pub tcp_port: u16,
}

impl Announce {
    //Baut die Bytes für ein Discovery Paket (übernommen aus lib.rs, davor fn encode)
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let name_len = self.device_name.len();
        if name_len == 0 || name_len > MAX_NAME_LEN {
            return Err(DiscoveryError::InvalidDeviceName { length: name_len });
        }

        let mut packet = Vec::with_capacity(HEADER_LEN + name_len);
        packet.extend_from_slice(&MAGIC);
        packet.extend_from_slice(&VERSION.to_be_bytes());
        packet.extend_from_slice(&self.tcp_port.to_be_bytes());
        packet.extend_from_slice(self.device_name.as_bytes());
        Ok(packet)
    }

    //Prüft ein empfangenes Paket (übernommen aus lib.rs, davor fn decode)
    pub fn from_bytes(bytes: &[u8]) -> Result<Announce> {
        if bytes.len() < MIN_PACKET_LEN || bytes.len() > MAX_PACKET_LEN {
            return Err(DiscoveryError::InvalidPacketLength {
                length: bytes.len(),
            });
        }
        if bytes[0..4] != MAGIC {
            return Err(DiscoveryError::WrongMagic);
        }
        let version = u16::from_be_bytes([bytes[4], bytes[5]]);
        if version != VERSION {
            return Err(DiscoveryError::UnsupportedVersion {
                expected: VERSION,
                found: version,
            });
        }

        let tcp_port = u16::from_be_bytes([bytes[6], bytes[7]]);
        let name_bytes = &bytes[HEADER_LEN..];
        let device_name = match String::from_utf8(name_bytes.to_vec()) {
            Ok(name) => name,
            Err(e) => return Err(DiscoveryError::InvalidUtf8 { source: e }),
        };
        Ok(Announce {
            device_name,
            tcp_port,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Announce {
        Announce {
            device_name: "Laptop".to_string(),
            tcp_port: 52530,
        }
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
        let announce = Announce {
            device_name: "a".repeat(65),
            tcp_port: 52530,
        };
        assert!(matches!(
            announce.to_bytes(),
            Err(DiscoveryError::InvalidDeviceName { .. })
        ));
    }
    #[test]
    fn rejects_invalid_text() {
        let mut packet = sample().to_bytes().unwrap();
        packet[8] = 255;
        assert!(matches!(
            Announce::from_bytes(&packet),
            Err(DiscoveryError::InvalidUtf8 { .. })
        ));
    }

    #[test]
    fn rejects_wrong_version() {
        let mut packet = sample().to_bytes().unwrap();
        packet[4] = 99;
        assert!(matches!(
            Announce::from_bytes(&packet),
            Err(DiscoveryError::UnsupportedVersion { .. })
        ));
    }
}
