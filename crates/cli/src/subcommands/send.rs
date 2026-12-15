use crate::subcommands::TransferEvent;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::sync::mpsc::Sender;

use super::device_name;
use crate::SendArgs;
use anyhow::{Context, bail};
use pigeonrs_core::hashing::hash_file;
use pigeonrs_core::{CoreError, Offer, SenderMachine, SenderState};
use pigeonrs_protocol::Message;
use pigeonrs_transport::{FrameStream, hello_as_sender, read_message, send_error, write_message};

/// `pigeonrs send <datei> --ip <ip>`: verbindet sich mit dem empfänger und schickt die datei rüber
pub fn send(args: &SendArgs) -> anyhow::Result<()> {
    let Some(ip) = args.target.ip else {
        bail!("Senden an einen Gerätenamen geht noch nicht, bitte --ip <IP> angeben");
    };
    let addr = SocketAddr::new(ip, args.port);

    let stream =
        TcpStream::connect(addr).with_context(|| format!("Verbindung zu {addr} fehlgeschlagen"))?;
    // Ab hier läuft alles über Frames.
    let mut stream = FrameStream::new(stream);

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
    // erstmal alle hashes ausrechnen, dafür wird die datei einmal komplett gelesen
    let manifest = hash_file(path)?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .context("ungültiger Dateiname")?
        .to_string();

    // prüft Dateiname und Größe, bevor wir uns überhaupt verbinden
    let offer = Offer::new(file_name, manifest)?;
    // clone da die SenderMachine offer "übernimmt"
    let manifest = offer.manifest.clone();
    let mut machine = SenderMachine::new(offer);

    let peer = hello_as_sender(stream, device_name)?;
    let _ = events.send(TransferEvent::Connected { peer: peer.clone() });

    write_message(stream, &machine.start()?)?;

    let mut file = File::open(path)?;
    let total_chunks = manifest.chunk_count();
    let mut sent = 0;

    // Sendermaschine die in jedem Zustand sagt was als nächstes passiert
    loop {
        match machine.state() {
            SenderState::Finished => {
                let _ = events.send(TransferEvent::Finished);
                return Ok(());
            }
            SenderState::Failed => bail!("Übertragung zu {peer} fehlgeschlagen"),
            SenderState::Sending => {
                let Some(index) = machine.next_chunk() else {
                    bail!("Zustand Sending aber kein Chunk");
                };
                let len = manifest
                    .chunk_len(index)
                    .context("Länge des Chunks nicht bekannt")?;
                // Setzt Leseposition an index * chunk_size also den bestimmten Chunk der bei Nack
                // neugesendet werden soll
                file.seek(SeekFrom::Start(
                    index as u64 * u64::from(manifest.chunk_size),
                ))?;
                let mut data = vec![0u8; len];
                file.read_exact(&mut data)?;

                write_message(
                    stream,
                    &Message::Chunk {
                        index: index as u32,
                        data,
                    },
                )?;

                sent += 1;

                let _ = events.send(TransferEvent::Progress {
                    done_chunks: sent.min(total_chunks),
                    total_chunks,
                });
            }
            _ => {
                let message = read_message(stream)?;
                if let Err(e) = machine.handle(message) {
                    match e {
                        CoreError::Rejected(_) | CoreError::RemoteError { .. } => {
                            bail!("Error -> {peer}: {e}")
                        }
                        _ => {
                            send_error(stream, e.error_code(), e.to_string());
                            bail!("Error -> {peer}: {e}")
                        }
                    }
                }
            }
        }
    }
}
