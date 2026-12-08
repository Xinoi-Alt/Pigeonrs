//! Eigenschaftsbasierte Tests für das Framing mit proptest.

use pigeonrs_protocol::{ErrorCode, MAX_MESSAGE_LEN, Message};
use proptest::prelude::*;
use std::io::Cursor;

use crate::{TransportError, read_message, write_message};

/// Hilfsfunktion: Verpackt eine Nachricht und packt sie gleich wieder aus.
fn pack_and_unpack(message: &Message) -> Message {
    let mut buffer = Vec::new();
    write_message(&mut buffer, message).unwrap();
    read_message(&mut Cursor::new(buffer)).unwrap()
}

/// Baut einen Frame von Hand mit: 4 Byte Länge und dahinter die Bytes.
/// Damit kann man eine falsche Länge vortäuschen.
fn build_frame(len: u32, payload: &[u8]) -> Vec<u8> {
    let mut frame = Vec::new();
    frame.extend_from_slice(&len.to_be_bytes());
    frame.extend_from_slice(payload);
    frame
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

    /// Länge über 4 MiB wird abgelehnt.
    #[test]
    fn too_large_length_is_rejected(len in (MAX_MESSAGE_LEN + 1)..=u32::MAX) {
        let frame = build_frame(len, &[1,2,3]);
        let result = read_message(&mut Cursor::new(frame));
        let too_large = matches!(result, Err(TransportError::MessageTooLarge { .. }));
        prop_assert!(too_large);
    }

    /// Fehlen Bytes hinter dem Längenfeld, kommt ein Fehler statt einer Panic.
    #[test]
    fn missing_bytes_give_error(payload in any::<Vec<u8>>()) {
        let frame = build_frame(payload.len() as u32 + 1, &payload);
        prop_assert!(read_message(&mut Cursor::new(frame)).is_err());
    }

    /// Zufällige Bytes mit passender Länge führen nie zu einer Panic.
    #[test]
    fn random_bytes_never_panic(payload in any::<Vec<u8>>()) {
        let frame = build_frame(payload.len() as u32, &payload);
        let _ = read_message(&mut Cursor::new(frame));
    }
}
