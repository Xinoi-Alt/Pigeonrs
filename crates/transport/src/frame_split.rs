//! Zerlegt Nachrichten in kleine Frames und setzt sie wieder zusammen.
use pigeonrs_protocol::Message;
use std::io::Write;

use crate::{Result, write_message};

/// Platz für den 16-Byte-Tag der Verschlüsselung.
const TAG_LEN: usize = 16;

/// (65.519 Byte) Max. Daten pro Frame, damit es mit Tag noch in u16 passt.
pub const MAX_FRAME_LEN: usize = u16::MAX as usize - TAG_LEN;

/// Schreibt ein Frame: 2 Byte Länge, dahinter das Stück.
/// Stück ist max. 65.519 Byte (kommt aus chunks), darum passt die Länge in u16.
fn write_frame(writer: &mut impl Write, piece: &[u8]) -> Result<()> {
    let header = (piece.len() as u16).to_be_bytes();
    writer.write_all(&header)?;
    writer.write_all(piece)?;
    Ok(())
}

/// Verpackt die Nachricht wie gewohnt und schneidet sie in Frames bis 65.519 Byte.
pub fn write_message_in_frames(writer: &mut impl Write, message: &Message) -> Result<()> {
    let mut buffer = Vec::new();
    write_message(&mut buffer, message)?;

    for piece in buffer.chunks(MAX_FRAME_LEN) {
        write_frame(writer, piece)?;
    }

    writer.flush()?;
    Ok(())
}
