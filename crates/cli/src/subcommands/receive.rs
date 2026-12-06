use std::fs;
use std::io::{self, Read, Write};
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;

use anyhow::bail;
use pigeonrs_core::file_writer::{create_file, verify_manifest, write_block};
use pigeonrs_core::hashing::hash_chunk;
use pigeonrs_core::{CoreError, Manifest};
use pigeonrs_protocol::{ErrorCode, MAX_FILE_NAME_LEN, Message, RejectReason};
use pigeonrs_transport::{Event, hello_as_receiver, read_message, serve, write_message};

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

    // serve läuft für immer und ruft für jede verbindung den handler in einem neuen thread auf
    serve(
        (Ipv4Addr::UNSPECIFIED, args.port),
        move |id, mut stream, _events| {
            let path = receive_file(&mut stream, &dir, &name)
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

    // Dateigröße, Chunk-Größe, Anzahl der Hashes und Manifest-Hash prüft das Manifest selbst
    let manifest = match Manifest::from_parts(file_size, chunk_size, chunk_hashes, manifest_hash) {
        Ok(manifest) => manifest,
        Err(e) => {
            let code = match e {
                CoreError::FileTooLarge { .. } => ErrorCode::TooLarge,
                _ => ErrorCode::InvalidMessage,
            };
            send_error(stream, code, &e.to_string());
            bail!("ungültiges Manifest im Offer: {e}");
        }
    };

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
    let have = vec![[0u8; manifest::chunk_count().div_ceil(8)]];
    write_message(stream, &Message::Accept { have })?;

    //ab hier liegt datei im Speicher
    // bei Fehler -> löschen
    if let Err(e) = receive_chunks(stream, target_dir, &file_name, &manifest) {
        let _ = fs::remove_file(&path);
        return Err(e);
    }
    write_message(
        stream,
        &Message::Done {
            manifest_hash: manifest.manifest_hash,
        },
    )?;

    Ok(path)
}

/// legt die datei an, empfängt alle chunks, prüft sie und checkt am ende den hash der ganzen datei
fn receive_chunks(
    stream: &mut (impl Read + Write),
    target_dir: &Path,
    file_name: &str,
    manifest: &Manifest,
) -> anyhow::Result<()> {
    let mut file = create_file(target_dir, file_name)?;
    for (expected, chunk_hash) in manifest.chunk_hashes.iter().enumerate() {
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

    if verify_manifest(target_dir, file_name, manifest_hash).is_err() {
        send_error(stream, ErrorCode::HashMismatch, "file hash does not match");
        bail!("Datei-Hash stimmt nicht");
    }
    Ok(())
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
