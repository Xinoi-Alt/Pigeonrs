//! Zerlegt Nachrichten in kleine Frames und setzt sie wieder zusammen.
use std::io::{self, Read, Write};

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

/// Hülle (Adapter) um eine Verbindung: Was hineingeschrieben wird, geht als Frames raus.
/// Beim Lesen merkt sie sich das aktuelle Stück und wie weit schon gelesen ist.
pub struct FrameStream<S> {
    inner: S,
    piece: Vec<u8>,
    pos: usize,
}

impl<S> FrameStream<S> {
    /// Packt eine Verbindung ein, z. B. einen TcpStream.
    pub fn new(inner: S) -> FrameStream<S> {
        FrameStream {
            inner,
            piece: Vec::new(),
            pos: 0,
        }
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
fn read_frame(reader: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut header = [0u8; 2];
    reader.read_exact(&mut header)?;

    let len = u16::from_be_bytes(header) as usize;

    if len == 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid frame"));
    }

    let mut piece = vec![0u8; len];
    reader.read_exact(&mut piece)?;
    Ok(piece)
}

impl<S: Read> Read for FrameStream<S> {
    /// Gibt Bytes aus dem aktuellen Stück heraus. Ist es aufgebraucht, wird das nächste Frame gelesen.
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        if self.pos == self.piece.len() {
            self.piece = read_frame(&mut self.inner)?;
            self.pos = 0;
        }

        let rest = &self.piece[self.pos..];
        let n = rest.len().min(buf.len());
        buf[..n].copy_from_slice(&rest[..n]);
        self.pos += n;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{read_message, write_message};
    use pigeonrs_protocol::Message;
    use std::io::Cursor;

    /// Großer Chunk wird in mehrere Frames zerlegt und kommt unverändert wieder an.
    #[test]
    fn big_chunk_survives_frames() {
        let message = Message::Chunk {
            index: 0,
            data: vec![7u8; 200000],
        };

        let mut sender = FrameStream::new(Vec::new());
        write_message(&mut sender, &message).unwrap();
        let buffer = sender.inner;

        // Erstes Frame ist voll: Frame-Länge ist 65.519.
        let first_len = u16::from_be_bytes([buffer[0], buffer[1]]) as usize;
        assert_eq!(first_len, MAX_FRAME_LEN);

        let mut receiver = FrameStream::new(Cursor::new(buffer));
        let back = read_message(&mut receiver).unwrap();
        assert_eq!(back, message);
    }

    /// Frame mit Länge 0 wird abgelehnt.
    #[test]
    fn empty_frame_is_rejected() {
        let mut receiver = FrameStream::new(Cursor::new([0u8; 2]));
        let mut buf = [0u8; 4];
        let result = receiver.read(&mut buf);
        assert!(result.is_err());
    }
}
