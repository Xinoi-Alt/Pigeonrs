//! Zerlegt Nachrichten in kleine Frames und setzt sie wieder zusammen.
use pigeonrs_protocol::{MAX_MESSAGE_LEN, Message};
use std::io::{self, Read, Write};

use crate::{Result, TransportError, write_message};

/// Platz für den 16-Byte-Tag der Verschlüsselung.
const TAG_LEN: usize = 16;

/// (65.519 Byte) Max. Daten pro Frame, damit es mit Tag noch in u16 passt.
pub const MAX_FRAME_LEN: usize = u16::MAX as usize - TAG_LEN;

/// Schreibt ein Frame: 2 Byte Länge, dahinter das Stück.
/// Stück ist max. 65.519 Byte (begrenzt in write), darum passt die Länge in u16.
fn write_frame(writer: &mut impl Write, piece: &[u8]) -> io::Result<()> {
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

/// Hülle (Adapter) um eine Verbindung: Was hineingeschrieben wird, geht als Frames raus.
pub struct FrameStream<S> {
    inner: S,
}

impl<S> FrameStream<S> {
    /// Packt eine Verbindung ein, z. B. einen TcpStream.
    pub fn new(inner: S) -> FrameStream<S> {
        FrameStream { inner }
    }
}

impl<S: Write> Write for FrameStream<S> {
    /// Schreibt höchstens ein Frame und meldet, wie viele Bytes davon raus sind.
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if data.is_empty() {
            return Ok(0);
        }
        let len = data.len().min(MAX_FRAME_LEN);
        write_frame(&mut self.inner, &data[..len])?;
        Ok(len)
    }

    /// Schickt Wartendes in inner sofort ab.
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// Liest ein Frame: erst 2 Byte Länge, dann genau so viele Bytes.
/// Länge 0 ist ungültig, ein leeres Frame wird nie verschickt.
fn read_frame(reader: &mut impl Read) -> Result<Vec<u8>> {
    let mut header = [0u8; 2];
    reader.read_exact(&mut header)?;

    let len = u16::from_be_bytes(header) as usize;

    if len == 0 {
        return Err(TransportError::InvalidFrame);
    }

    let mut piece = vec![0u8; len];
    reader.read_exact(&mut piece)?;
    Ok(piece)
}

/// Liest Stücke, bis das Paket aus write_message wieder vollständig ist.
/// Die ersten 4 Byte von Stück 1 sind die Nachrichtenlänge.
pub fn read_message_in_frames(reader: &mut impl Read) -> Result<Message> {
    let mut packet = read_frame(reader)?;

    if packet.len() < 4 {
        return Err(TransportError::InvalidFrame);
    }

    let message_len = u32::from_be_bytes([packet[0], packet[1], packet[2], packet[3]]) as usize;

    // Gleiche Prüfung wie in read_message bevor weitergelesen wird.
    if message_len == 0 {
        return Err(TransportError::EmptyMessage);
    }
    if message_len > MAX_MESSAGE_LEN as usize {
        return Err(TransportError::MessageTooLarge { len: message_len });
    }

    // Weitere Stücke anhängen, bis das Paket vollständig ist.
    let packet_len = 4 + message_len;
    while packet.len() < packet_len {
        let piece = read_frame(reader)?;
        packet.extend_from_slice(&piece);
    }

    if packet.len() != packet_len {
        return Err(TransportError::InvalidFrame);
    }

    let message = Message::from_bytes(&packet[4..])?;
    Ok(message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// Großer Chunk wird in mehrere Frames zerlegt und kommt unverändert wieder an.
    #[test]
    fn big_chunk_survives_frames() {
        let message = Message::Chunk {
            index: 0,
            data: vec![7u8; 200000],
        };

        let mut buffer = Vec::new();
        write_message_in_frames(&mut buffer, &message).unwrap();

        // Erstes Frame ist voll: Frame-Länge ist 65.519.
        let first_len = u16::from_be_bytes([buffer[0], buffer[1]]) as usize;
        assert_eq!(first_len, MAX_FRAME_LEN);

        let back = read_message_in_frames(&mut Cursor::new(buffer)).unwrap();
        assert_eq!(back, message);
    }

    /// Frame mit Länge 0 wird abgelehnt.
    #[test]
    fn empty_frame_is_rejected() {
        let result = read_message_in_frames(&mut Cursor::new([0u8; 2]));
        assert!(matches!(result, Err(TransportError::InvalidFrame)));
    }
}
