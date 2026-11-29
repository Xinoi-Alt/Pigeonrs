mod error;
pub use error::{ProtocolError, Result};

use serde::{Deserialize, Serialize};

/// Aktuelle Protokollversion, wird im Hello mitgeschickt.
pub const PROTOCOL_VERSION: u16 = 1;
/// TCP-Port für die Übertragung.
pub const TCP_PORT: u16 = 52530;
/// UDP-Port für die Discovery (Broadcast).
pub const UDP_PORT: u16 = 52531;
/// Maximale Größe einer Nachricht ohne Längenfeld (4 MiB).
pub const MAX_MESSAGE_LEN: u32 = 4 * 1024 * 1024;
/// Maximale Dateigröße (64 GiB).
pub const MAX_FILE_SIZE: u64 = 64 * 1024 * 1024 * 1024;
/// Chunk-Größe, die v0-Sender verwenden (1 MiB).
pub const CHUNK_SIZE: u32 = 1024 * 1024;
/// Kleinste erlaubte Chunk-Größe (4 KiB).
pub const MIN_CHUNK_SIZE: u32 = 4 * 1024;
/// Größte erlaubte Chunk-Größe (1 MiB).
pub const MAX_CHUNK_SIZE: u32 = 1024 * 1024;
/// Maximale Länge des Dateinamens in Byte (UTF-8).
pub const MAX_FILE_NAME_LEN: usize = 255;
/// Maximale Länge des Gerätenamens in Byte (UTF-8).
pub const MAX_DEVICE_NAME_LEN: usize = 64;
/// Wie oft ein Chunk höchstens neu angefordert wird.
pub const MAX_CHUNK_RETRIES: u8 = 3;

/// Alle Nachrichten, die zwei Pigeonrs-Instanzen über TCP austauschen.
/// Die Reihenfolge bestimmt die Kodierung in postcard: neue Varianten nur ans Ende!
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Message {
    /// Erste Nachricht nach dem Verbindungsaufbau, beide Seiten senden sie.
    Hello { version: u16, device_name: String },
    /// Sender bietet eine Datei an (Manifest).
    Offer {
        file_name: String,
        file_size: u64,
        chunk_size: u32,
        chunk_hashes: Vec<[u8; 32]>,
        manifest_hash: [u8; 32],
    },
    /// Empfänger nimmt an; `have` ist die Bitmap der schon vorhandenen Chunks.
    Accept {
        #[serde(with = "serde_bytes")]
        have: Vec<u8>,
    },
    /// Empfänger lehnt bewusst ab (kein Verbindungsfehler, also kein Reconnect).
    Reject { reason: RejectReason },
    /// Ein Stück der Datei mit seiner Position.
    Chunk {
        index: u32,
        #[serde(with = "serde_bytes")]
        data: Vec<u8>,
    },
    /// Chunk-Hash falsch, Chunk soll neu gesendet werden.
    Nack { index: u32 },
    /// Datei vollständig empfangen und geprüft.
    Done { manifest_hash: [u8; 32] },
    /// Lebenszeichen-Anfrage.
    Ping,
    /// Antwort auf Ping.
    Pong,
    /// Abbruch mit Grund, danach wird die Verbindung geschlossen.
    Error { code: ErrorCode, message: String },
}

/// Grund, warum der Empfänger ein Offer ablehnt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RejectReason {
    /// Nutzer hat abgelehnt.
    Declined,
    /// Zu wenig Speicherplatz.
    NotEnoughSpace,
    /// Datei mit diesem Namen existiert bereits.
    FileExists,
}

/// Fehlercode in einer Error-Nachricht.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorCode {
    /// Protokollversionen passen nicht.
    VersionMismatch,
    /// Nachricht oder Datei über der Grenze.
    TooLarge,
    /// Nachricht nicht lesbar oder im falschen Zustand.
    InvalidMessage,
    /// Datei nach dem Empfang nicht korrekt.
    HashMismatch,
    /// Sonstiger Fehler, Details im Text.
    Internal,
}

impl Message {
    /// Wandelt die Nachricht mit postcard in Bytes um.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        postcard::to_allocvec(self).map_err(|e| ProtocolError::InvalidMessage(e.to_string()))
    }

    /// Liest eine Nachricht aus Bytes. Kaputte Bytes ergeben einen Fehler statt einer Panic.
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
            device_name: "Bens Laptop".to_string(),
        });
        roundtrip(Message::Offer {
            file_name: "urlaub.jpg".to_string(),
            file_size: 5_000_000_000,
            chunk_size: CHUNK_SIZE,
            chunk_hashes: vec![[1; 32], [2; 32]],
            manifest_hash: [3; 32],
        });
        roundtrip(Message::Accept {
            have: vec![0b0000_0011, 0b0000_0010],
        });
        roundtrip(Message::Reject {
            reason: RejectReason::NotEnoughSpace,
        });
        roundtrip(Message::Chunk {
            index: 2,
            data: vec![0, 1, 2, 255],
        });
        roundtrip(Message::Nack { index: 2 });
        roundtrip(Message::Done {
            manifest_hash: [7; 32],
        });
        roundtrip(Message::Ping);
        roundtrip(Message::Pong);
        roundtrip(Message::Error {
            code: ErrorCode::TooLarge,
            message: "Nachricht über 4 MiB".to_string(),
        });
    }

    #[test]
    fn invalid_bytes_give_error() {
        let result = Message::from_bytes(&[255, 255, 255]);
        assert!(result.is_err());
    }
}
