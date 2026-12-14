use crate::subcommands::TransferEvent;
use std::fs::File;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::sync::mpsc::Sender;

use super::device_name;
use crate::SendArgs;
use anyhow::{Context, bail};
use pigeonrs_core::hashing::hash_file;
use pigeonrs_core::{Bitmap, Offer};
use pigeonrs_protocol::Message;
use pigeonrs_transport::{FrameStream, hello_as_sender, read_message, send_error, write_message};

/// `pigeonrs send <datei> --ip <ip>`: verbindet sich mit dem empfänger und schickt die datei rüber
pub fn send(args: &SendArgs) -> anyhow::Result<()> {
    let Some(ip) = args.target.ip else {
        bail!("Senden an einen Gerätenamen geht noch nicht, bitte --ip <IP> angeben");
    };
    let addr = SocketAddr::new(ip, args.port);

    let mut stream =
        TcpStream::connect(addr).with_context(|| format!("Verbindung zu {addr} fehlgeschlagen"))?;

    let (tx, rx) = std::sync::mpsc::channel();
    let printer = std::thread::spawn(move || {
        for event in rx {
            match event {
                TransferEvent::Connected { peer } => println!("Verbunden mit {peer}!"),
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
    });
    let result = send_file(&mut stream, &args.file, &device_name(), &tx);
    drop(tx);
    let _ = printer.join();
    if result.is_err() {
        eprintln!();
    }
    result?;

    println!("Fertig: {} wurde übertragen", args.file.display());
    Ok(())
}

/// ablauf beim sender: hello → offer → auf accept warten → chunks schicken → done checken
pub fn send_file(
    stream: &mut (impl Read + Write),
    path: &Path,
    device_name: &str,
    events: &Sender<TransferEvent>,
) -> anyhow::Result<()> {
    // Ab hier läuft alles über Frames. (Shadowing)
    let mut framed = FrameStream::new(stream);
    let stream = &mut framed;

    // erstmal alle hashes ausrechnen, dafür wird die datei einmal komplett gelesen
    let manifest = hash_file(path)?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .context("ungültiger Dateiname")?
        .to_string();

    // prüft Dateiname und Größe, bevor wir uns überhaupt verbinden
    let offer = Offer::new(file_name, manifest)?;
    let manifest = &offer.manifest;

    let peer = hello_as_sender(stream, device_name)?;
    let _ = events.send(TransferEvent::Connected { peer: peer.clone() });

    write_message(stream, &offer.to_message())?;

    let have = match read_message(stream)? {
        Message::Accept { have } => have,
        Message::Reject { reason } => bail!("{peer} hat abgelehnt: {reason:?}"),
        Message::Error { code, message } => bail!("Fehler von {peer}: {code:?} {message}"),
        other => bail!("unerwartete Nachricht statt Accept: {other:?}"),
    };

    // die bitmap muss genau zu den chunks passen, sonst ist der empfänger kaputt
    let have = match Bitmap::from_bytes(have, manifest.chunk_count()) {
        Ok(have) => have,
        Err(e) => {
            send_error(stream, e.error_code(), e.to_string());
            bail!("ungültiges Accept von {peer}: {e}");
        }
    };

    // alle chunks der reihe nach schicken, die der empfänger noch nicht hat
    let mut file = File::open(path)?;
    for index in 0..manifest.chunk_count() {
        let len = manifest
            .chunk_len(index)
            .context("Länge des Chunks nicht bekannt")?;
        let mut data = vec![0u8; len];
        file.read_exact(&mut data)?;

        if !have.get(index) {
            write_message(
                stream,
                &Message::Chunk {
                    index: index as u32,
                    data,
                },
            )?;
        }
        // fortschritt melden, auch für schon vorhandene Chunks
        let _ = events.send(TransferEvent::Progress {
            done_chunks: index + 1,
            total_chunks: manifest.chunk_count(),
        });
    }

    match read_message(stream)? {
        Message::Done { manifest_hash } if manifest_hash == manifest.manifest_hash => {
            let _ = events.send(TransferEvent::Finished);
            Ok(())
        }
        Message::Done { .. } => bail!("Empfänger meldet einen anderen Datei-Hash"),
        Message::Error { code, message } => bail!("Fehler von {peer}: {code:?} {message}"),
        other => bail!("unerwartete Nachricht statt Done: {other:?}"),
    }
}
