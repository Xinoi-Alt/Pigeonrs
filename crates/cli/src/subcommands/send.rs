use crate::subcommands::TransferEvent;
use std::fs::File;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::sync::mpsc::Sender;

use anyhow::{Context, bail};
use pigeonrs_core::hashing::hash_file;
use pigeonrs_protocol::Message;
use pigeonrs_transport::{hello_as_sender, read_message, write_message};

use super::device_name;
use crate::SendArgs;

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
                TransferEvent::Connected { peer } => println!("DEBUG: Verbunden mit {peer}!"),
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
    // erstmal alle hashes ausrechnen, dafür wird die datei einmal komplett gelesen
    let digest = hash_file(path)?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .context("ungültiger Dateiname")?
        .to_string();

    let peer = hello_as_sender(stream, device_name)?;
    let _ = events.send(TransferEvent::Connected { peer: peer.clone() });

    write_message(
        stream,
        &Message::Offer {
            file_name,
            file_size: digest.file_size,
            chunk_size: digest.chunk_size,
            chunk_hashes: digest.chunk_hashes.clone(),
            manifest_hash: digest.manifest_hash,
        },
    )?;

    let have = match read_message(stream)? {
        Message::Accept { have } => have,
        Message::Reject { reason } => bail!("{peer} hat abgelehnt: {reason:?}"),
        Message::Error { code, message } => bail!("Fehler von {peer}: {code:?} {message}"),
        other => bail!("unerwartete Nachricht statt Accept: {other:?}"),
    };

    // alle chunks der reihe nach schicken, die der empfänger noch nicht hat
    let mut file = File::open(path)?;
    let chunk_size = digest.chunk_size as u64;
    for index in 0..digest.chunk_hashes.len() {
        let offset = index as u64 * chunk_size;
        let len = chunk_size.min(digest.file_size - offset) as usize;
        let mut data = vec![0u8; len];
        file.read_exact(&mut data)?;

        if !has_chunk(&have, index) {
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
            total_chunks: digest.chunk_hashes.len(),
        });
    }

    match read_message(stream)? {
        Message::Done { manifest_hash } if manifest_hash == digest.manifest_hash => {
            let _ = events.send(TransferEvent::Finished);
            Ok(())
        }
        Message::Done { .. } => bail!("Empfänger meldet einen anderen Datei-Hash"),
        Message::Error { code, message } => bail!("Fehler von {peer}: {code:?} {message}"),
        other => bail!("unerwartete Nachricht statt Done: {other:?}"),
    }
}

/// schaut in der bitmap vom accept nach, ob der empfänger chunk `index` schon hat
/// (chunk i steckt in byte i / 8, bit i % 8)
fn has_chunk(have: &[u8], index: usize) -> bool {
    have.get(index / 8)
        .is_some_and(|byte| byte & (1 << (index % 8)) != 0)
}
