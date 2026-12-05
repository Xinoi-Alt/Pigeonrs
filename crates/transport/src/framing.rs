use pigeonrs_protocol::{ErrorCode, MAX_MESSAGE_LEN, Message};
use std::io::{Read, Write};

use crate::{Result, TransportError};

//Verpackt eine Nachricht: 4 Byte Länge davor, dahinter die Nachricht
//impl Write: Ziel kann alles sein, in das man schreiben kann
pub fn write_message(writer: &mut impl Write, message: &Message) -> Result<()> {
    let payload = message.to_bytes()?;
    let len = payload.len();

    if len > MAX_MESSAGE_LEN as usize {
        return Err(TransportError::MessageTooLarge { len });
    }

    let header = (len as u32).to_be_bytes();

    let mut frame = Vec::new();
    frame.extend_from_slice(&header);
    frame.extend_from_slice(&payload);

    //Alles auf einmal schreiben, flush schickt wartendes sofort ab
    writer.write_all(&frame)?;
    writer.flush()?;
    Ok(())
}

// Schickt Error and Gegenseitea
// Geht mit &str und String
pub fn send_error(writer: &mut impl Write, code: ErrorCode, message: impl Into<String>) {
    let _ = write_message(
        writer,
        &Message::Error {
            code,
            message: message.into(),
        },
    );
}

//Packt eine Nachricht aus: zuerst 4 Byte Länge lesen, dann genauso viele Bytes
pub fn read_message(reader: &mut impl Read) -> Result<Message> {
    let mut header = [0u8; 4];
    reader.read_exact(&mut header)?;
    let len = u32::from_be_bytes(header) as usize;

    if len == 0 {
        return Err(TransportError::EmptyMessage);
    }

    if len > MAX_MESSAGE_LEN as usize {
        return Err(TransportError::MessageTooLarge { len });
    }

    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload)?;

    let message = Message::from_bytes(&payload)?;
    Ok(message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    //Verpacken und wieder auspacken ergibt dieselbe Nachricht
    #[test]
    fn write_then_read_gives_same_message() {
        let mut buffer = Vec::new();
        write_message(&mut buffer, &Message::Ping).unwrap();

        let back = read_message(&mut Cursor::new(buffer)).unwrap();
        assert_eq!(back, Message::Ping);
    }

    //Länge 0 oder über 4 MiB wird abgelehnt
    #[test]
    fn invalid_length_is_rejected() {
        let too_large = [255u8; 4];
        let result = read_message(&mut Cursor::new(too_large));
        assert!(matches!(
            result,
            Err(TransportError::MessageTooLarge { .. })
        ));

        let empty = [0u8; 4];
        let result = read_message(&mut Cursor::new(empty));
        assert!(matches!(result, Err(TransportError::EmptyMessage)));
    }
}
