use pigeonrs_protocol::{MAX_MESSAGE_LEN, Message};
use std::io::Write;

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
