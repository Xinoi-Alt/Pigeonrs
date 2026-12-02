use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};

use anyhow::bail;
use pigeonrs_core::file_writer::{create_file, verify_file, write_block};
use pigeonrs_core::hashing::hash_chunk;
use pigeonrs_protocol::{
    ErrorCode, MAX_CHUNK_SIZE, MAX_FILE_NAME_LEN, MAX_FILE_SIZE, MIN_CHUNK_SIZE, Message,
    RejectReason,
};
use pigeonrs_transport::{hello_as_receiver, read_message, write_message};

use super::device_name;
use crate::ReceiveArgs;

/// `pigeonrs receive`: wartet auf eine verbindung und speichert die datei, die reinkommt
pub fn receive(args: &ReceiveArgs) -> anyhow::Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, args.port))?;
    println!(
        "Warte auf Port {} … Dateien landen in {}",
        args.port,
        args.dir.display()
    );

    let (mut stream, addr) = listener.accept()?;
    println!("Verbindung von {addr}");

    let path = receive_file(&mut stream, &args.dir, &device_name())?;
    println!("Fertig: {} empfangen", path.display());
    Ok(())
}

/// ablauf beim empfänger: hello → offer checken → accept oder reject → chunks checken und schreiben → done
pub fn receive_file(
    stream: &mut (impl Read + Write),
    target_dir: &Path,
    device_name: &str,
) -> anyhow::Result<PathBuf> {
    let peer = hello_as_receiver(stream, device_name)?;
    println!("Verbunden mit {peer}");

    let (file_name, file_size, chunk_size, chunk_hashes, manifest_hash) =
        match read_message(stream)? {
            Message::Offer {
                file_name,
                file_size,
                chunk_size,
                chunk_hashes,
                manifest_hash,
            } => (
                file_name,
                file_size,
                chunk_size,
                chunk_hashes,
                manifest_hash,
            ),
            other => {
                send_error(stream, ErrorCode::InvalidMessage, "expected Offer");
                bail!("unerwartete Nachricht statt Offer: {other:?}");
            }
        };

    // offer erst checken, bevor irgendwas auf die platte geschrieben wird
    if !is_safe_file_name(&file_name) {
        send_error(stream, ErrorCode::InvalidMessage, "invalid file name");
        bail!("ungültiger Dateiname im Offer: {file_name:?}");
    }
    if file_size > MAX_FILE_SIZE {
        send_error(stream, ErrorCode::TooLarge, "file too large");
        bail!("Datei zu groß: {file_size} Byte");
    }
    if !(MIN_CHUNK_SIZE..=MAX_CHUNK_SIZE).contains(&chunk_size)
        || chunk_hashes.len() as u64 != file_size.div_ceil(chunk_size as u64)
    {
        send_error(stream, ErrorCode::InvalidMessage, "invalid chunk layout");
        bail!("Chunk-Größe oder Anzahl der Chunk-Hashes passt nicht");
    }

    let path = target_dir.join(&file_name);
    if path.exists() {
        write_message(
            stream,
            &Message::Reject {
                reason: RejectReason::FileExists,
            },
        )?;
        bail!("{} gibt es schon, Übertragung abgelehnt", path.display());
    }

    // resume gibt's noch nicht, also bitmap komplett 0 = wir wollen alle chunks
    let have = vec![0u8; chunk_hashes.len().div_ceil(8)];
    write_message(stream, &Message::Accept { have })?;

    let mut file = create_file(target_dir, &file_name)?;
    for (expected, chunk_hash) in chunk_hashes.iter().enumerate() {
        let (index, data) = match read_message(stream)? {
            Message::Chunk { index, data } => (index, data),
            other => {
                send_error(stream, ErrorCode::InvalidMessage, "expected Chunk");
                bail!("unerwartete Nachricht statt Chunk: {other:?}");
            }
        };
        // falscher chunk → erstmal abbrechen, nochmal anfordern (nack) kommt später
        if index as usize != expected || hash_chunk(&data) != *chunk_hash {
            send_error(stream, ErrorCode::HashMismatch, "chunk invalid");
            bail!("Chunk {index} ist fehlerhaft");
        }
        write_block(&mut file, &data)?;
    }
    drop(file);

    if verify_file(target_dir, &file_name, manifest_hash).is_err() {
        send_error(stream, ErrorCode::HashMismatch, "file hash does not match");
        bail!("Datei-Hash stimmt nicht");
    }
    write_message(stream, &Message::Done { manifest_hash })?;

    Ok(path)
}

/// nur ein normaler dateiname ist erlaubt: keine ordner, kein `..`, nicht leer, max 255 byte.
/// sonst könnte der sender irgendwo außerhalb vom zielordner was hinschreiben
fn is_safe_file_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_FILE_NAME_LEN
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\'])
}

/// schickt ein error an die gegenseite, wenn das nicht klappt ist die verbindung eh schon weg
fn send_error(stream: &mut impl Write, code: ErrorCode, message: &str) {
    let _ = write_message(
        stream,
        &Message::Error {
            code,
            message: message.to_string(),
        },
    );
}
