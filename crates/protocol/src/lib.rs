mod error;
pub use error::{ProtocolError, Result};

use serde::{Deserialize, Serialize};

/// Aktuelle Protokollversion, wird im Hello mitgeschickt
pub const PROTOCOL_VERSION: u16 = 1;
/// TCP-Port für die Übertragung
pub const TCP_PORT: u16 = 52530;
/// UDP-Port für die Discovery (Broadcast)
pub const UDP_PORT: u16 = 52531;
/// Maximale Größe einer Nachricht ohne Längenfeld 
pub const MAX_MESSAGE_LEN: u32 = 4 * 1024 * 1024;
/// Maximale Dateigröße (64 GiB)
pub const MAX_FILE_SIZE: u64 = 64 * 1024 * 1024 * 1024;
/// Chunk-Größe, die v0-Sender verwenden 
pub const CHUNK_SIZE: u32 = 1024 * 1024;
/// Kleinste erlaubte Chunk-Größe (4 KiB)
pub const MIN_CHUNK_SIZE: u32 = 4 * 1024;
/// Größte erlaubte Chunk-Größe (1 MiB)
pub const MAX_CHUNK_SIZE: u32 = 1024 * 1024;
/// Maximale Länge des Dateinamens in Byte
pub const MAX_FILE_NAME_LEN: usize = 255;
/// Maximale Länge des Gerätenamens in Byte 
pub const MAX_DEVICE_NAME_LEN: usize = 64;
/// Wie oft ein Chunk höchstens neu angefordert wird
pub const MAX_CHUNK_RETRIES: u8 = 3;


#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Message {
    ///Erste Nachricht nach dem Verbindungsaufbau, beide Seiten senden sie
    Hello { version: u16 },
    ///Sender bietet Datei an
    Offer { file_name: String, file_size: u64 },
    ///Empfänger nimmt Angebot an
    Accept,
    ///Empfänger lehnt bewusst ab
    Reject { reason: String },
    ///Ein Stück der Datei mit seiner Position
    Chunk {
        chunk_number: u32,
        chunk_data: Vec<u8>,
    },
    ///Chunk kam fehlerhaft an und soll neu gesendet werden
    Nack { chunk_number: u32 },
    ///Übertragung ist abgeschlossen
    Done,
    ///Lebenszeichen-Anfrage
    Ping,
    ///Antwort auf Ping
    Pong,
}

/// Grund, warum der Empfänger ein Offer ablehnt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RejectReason {
    /// Nutzer hat abgelehnt
    Declined,
    /// Zu wenig Speicherplatz
    NotEnoughSpace,
    /// Datei mit diesem Namen existiert bereits
    FileExists,
}

/// Fehlercode in einer Error-Nachricht.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorCode {
    /// Protokollversionen passen nicht
    VersionMismatch,
    /// Nachricht oder Datei über der Grenze
    TooLarge,
    /// Nachricht nicht lesbar oder im falschen Zustand
    InvalidMessage,
    /// Datei nach dem Emfang nicht korrekt
    HashMismatch,
    /// Sonstige Fehler -> Details im Text
    Internal,
}

impl Message {
    ///Wandelt die Nachricht mit postcard in Bytes um
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        postcard::to_allocvec(self).map_err(|e| ProtocolError::InvalidMessage(e.to_string()))
    }
    ///Liest eine Nachricht aus Bytes ; Kaputte Byzes ergeben Fehler statt einer panic
    pub fn from_bytes(bytes: &[u8]) -> Result<Message> {
        postcard::from_bytes(bytes).map_err(|e| ProtocolError::InvalidMessage(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(msg: Message) {
        let bytes = msg.to_bytes().unwrap();
        let back = Message::from_bytes(&bytes).unwrap();
        assert_eq!(msg, back);
    }

    #[test]
    fn roundtrip_all_messages() {
        roundtrip(Message::Hello {
            version: PROTOCOL_VERSION,
        });
        roundtrip(Message::Offer {
            file_name: "urlaub.jpg".to_string(),
            file_size: 5_000_000_000,
        });
        roundtrip(Message::Accept);
        roundtrip(Message::Reject {
            reason: "Nicht genug Speicherplatz".to_string(),
        });
        roundtrip(Message::Chunk {
            chunk_number: 2,
            chunk_data: vec![0, 1, 2, 255],
        });
        roundtrip(Message::Nack { chunk_number: 2 });
        roundtrip(Message::Done);
        roundtrip(Message::Ping);
        roundtrip(Message::Pong);
    }
    #[test]
    fn invalid_bytes_give_error() {
        let result = Message::from_bytes(&[255, 255, 255]);
        assert!(result.is_err());
    }
}
