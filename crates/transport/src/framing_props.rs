//! Eigenschaftsbasierte Tests für das Framing mit proptest.

use pigeonrs_protocol::{ErrorCode, Message};
use proptest::prelude::*;
use std::io::Cursor;

use crate::{read_message, write_message};

/// Hilfsfunktion: Verpackt eine Nachricht und packt sie gleich wieder aus.
fn pack_and_unpack(message: &Message) -> Message {
    let mut buffer = Vec::new();
    write_message(&mut buffer, message).unwrap();
    read_message(&mut Cursor::new(buffer)).unwrap()
}

proptest! {
    /// Hello mit zufälligem Text kommt unverändert an (auch Umlaute/ Emojis).
    #[test]
    fn hello_roundtrip(version in any::<u16>(), device_name in any::<String>()) {
        let message = Message::Hello {version, device_name};
        prop_assert_eq!(pack_and_unpack(&message), message);
    }

    /// Offer mit zufälliger Liste von Chunk-Hashes kommt unverändert an.
    #[test]
    fn offer_roundtrip(
        file_name in any::<String>(), file_size in any::<u64>(),
        chunk_size in any::<u32>(), chunk_hashes in any::<Vec<[u8; 32]>>(),
        manifest_hash in any::<[u8; 32]>(),
    ) {
        let message = Message::Offer { file_name, file_size, chunk_size, chunk_hashes, manifest_hash};
        prop_assert_eq!(pack_and_unpack(&message), message);
    }

    /// Accept mit zufälliger Bitmap kommt unverändert an.
    #[test]
    fn accept_roundtrip(have in any::<Vec<u8>>()) {
        let message = Message::Accept {have};
        prop_assert_eq!(pack_and_unpack(&message), message);
    }

    /// Chunk mit zufälligem Index und zufälligen Bytes kommt unverändert zurück.
    #[test]
    fn chunk_roundtrip(index in any::<u32>(), data in any::<Vec<u8>>()) {
        let message = Message::Chunk {index, data};
        prop_assert_eq!(pack_and_unpack(&message), message);
    }

    /// Error mit zufälligem Text kommt unverändert an.
    #[test]
    fn error_roundtrip(message_text in any::<String>()) {
        let message = Message::Error {code: ErrorCode::Internal, message: message_text};
        prop_assert_eq!(pack_and_unpack(&message), message);
    }
}
