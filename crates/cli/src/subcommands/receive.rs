use super::TransferEvent;
use std::fs;
use std::fs::File;
use std::io::{self, Read, Write};
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::mpsc::Sender;
use std::thread;

use anyhow::bail;
use pigeonrs_core::CoreError;
use pigeonrs_core::file_writer::{create_file, is_safe_file_name, verify_file, write_block};
use pigeonrs_core::hashing::hash_chunk;
use pigeonrs_protocol::{
    ErrorCode, MAX_CHUNK_SIZE, MAX_FILE_SIZE, MIN_CHUNK_SIZE, Message, RejectReason,
};
use pigeonrs_transport::{
    Event, hello_as_receiver, read_message, send_error, serve, write_message,
};

use super::device_name;
use crate::ReceiveArgs;

/// `pigeonrs receive`: lauscht dauerhaft und nimmt jede verbindung in einem eigenen thread an
pub fn receive(args: &ReceiveArgs) -> anyhow::Result<()> {
    let dir = args.dir.clone();
    let name = device_name();
    println!(
        "Warte auf Port {} … Dateien landen in {}",
        args.port,
        dir.display()
    );

    // serve meldet über den channel was passiert, das geben wir in einem eigenen thread aus
    let (events_tx, events_rx) = mpsc::channel();
    thread::spawn(move || {
        for event in events_rx {
            print_event(event);
        }
    });
    let (transfer_tx, transfer_rx) = mpsc::channel();
    thread::spawn(move || {
        for event in transfer_rx {
            print_transfer_event(event);
        }
    });

    // serve läuft für immer und ruft für jede verbindung den handler in einem neuen thread auf
    serve(
        (Ipv4Addr::UNSPECIFIED, args.port),
        move |id, mut stream, _events| {
            let path = receive_file(&mut stream, &dir, &name, &transfer_tx)
                .map_err(|e| io::Error::other(format!("{e:#}")))?;
            println!("[{id}] Fertig: {} empfangen", path.display());
            Ok(())
        },
        events_tx,
    )?;
    Ok(())
}

/// gibt die events von serve aus, die unwichtigen werden ignoriert
fn print_event(event: Event) {
    match event {
        Event::Connected { id, peer } => println!("[{id}] Verbindung von {peer}"),
        Event::Disconnected {
            id,
            error: Some(error),
        } => eprintln!("[{id}] Abgebrochen: {error}"),
        Event::AcceptFailed { error } => eprintln!("Verbindung annehmen fehlgeschlagen: {error}"),
        Event::Disconnected { error: None, .. } | Event::Received { .. } => {}
    }
}

fn print_transfer_event(event: TransferEvent) {
    match event {
        TransferEvent::Connected { peer } => println!("Verbunden mit {peer}"),
        TransferEvent::Progress {
            done_chunks,
            total_chunks,
        } => {
            print!("\r{done_chunks}/{total_chunks} Chunks");
            let _ = std::io::stdout().flush();
        }
        TransferEvent::Finished => println!(),
    }
}

/// ablauf beim empfänger: hello → offer checken → accept oder reject → chunks checken und schreiben → done
pub fn receive_file(
    stream: &mut (impl Read + Write),
    target_dir: &Path,
    device_name: &str,
    events: &Sender<TransferEvent>,
) -> anyhow::Result<PathBuf> {
    let peer = hello_as_receiver(stream, device_name)?;
    let _ = events.send(TransferEvent::Connected { peer });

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

    // Datei wird vor dem Accept angelegt und nicht erst beim ersten chunk
    // Bei Datei mit gleichem Namen -> direkt ein Reject
    let path = target_dir.join(&file_name);
    let file = match create_file(target_dir, &file_name) {
        Ok(file) => file,
        Err(CoreError::AlreadyExists { path }) => {
            write_message(
                stream,
                &Message::Reject {
                    reason: RejectReason::FileExists,
                },
            )?;
            bail!("{} ist schon vorhanden!", path.display());
        }
        Err(e) => return Err(e.into()),
    };

    // resume gibt's noch nicht, also bitmap komplett 0 = wir wollen alle chunks
    let have = vec![0u8; chunk_hashes.len().div_ceil(8)];

    // ab hier gehört file diesen thread: bei Fehler löschen
    // store result from Thread
    let result = write_message(stream, &Message::Accept { have })
        .map_err(anyhow::Error::from)
        .and_then(|()| {
            receive_chunks(
                stream,
                file,
                target_dir,
                &file_name,
                &chunk_hashes,
                manifest_hash,
                events,
            )
        });
    // check if Thread terminated with error
    if let Err(e) = result {
        let _ = fs::remove_file(&path);
        return Err(e);
    }

    write_message(stream, &Message::Done { manifest_hash })?;
    let _ = events.send(TransferEvent::Finished);

    Ok(path)
}

/// empfängt alle chunks, prüft sie und checkt am ende den hash der ganzen datei
fn receive_chunks(
    stream: &mut (impl Read + Write),
    mut file: File,
    target_dir: &Path,
    file_name: &str,
    chunk_hashes: &[[u8; 32]],
    manifest_hash: [u8; 32],
    events: &Sender<TransferEvent>,
) -> anyhow::Result<()> {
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
        let _ = events.send(TransferEvent::Progress {
            done_chunks: expected + 1,
            total_chunks: chunk_hashes.len(),
        });
    }
    drop(file);

    if verify_file(target_dir, file_name, manifest_hash).is_err() {
        send_error(stream, ErrorCode::HashMismatch, "file hash does not match");
        bail!("Datei-Hash stimmt nicht");
    }
    Ok(())
}
