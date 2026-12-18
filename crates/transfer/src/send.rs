use crate::{Event, TransferId};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::mpsc::Sender;

use anyhow::{Context, bail};
use pigeonrs_core::hashing::hash_file;
use pigeonrs_core::{CoreError, Offer, SenderMachine, SenderState};
use pigeonrs_protocol::Message;
use pigeonrs_transport::{hello_as_sender, read_message, send_error, write_message};

/// ablauf beim sender: hello → offer → auf accept warten → chunks schicken → done checken
pub fn send_file(
    stream: &mut (impl Read + Write),
    path: &Path,
    device_name: &str,
    id: TransferId,
    events: &Sender<Event>,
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
    let _ = events.send(Event::Connected {
        id,
        peer: peer.clone(),
    });

    write_message(stream, &machine.start()?)?;

    let mut file = File::open(path)?;
    let total_chunks = manifest.chunk_count();
    let mut sent = 0;

    // Sendermaschine die in jedem Zustand sagt was als nächstes passiert
    loop {
        match machine.state() {
            SenderState::Finished => {
                let _ = events.send(Event::Finished { id });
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

                let _ = events.send(Event::Progress {
                    id,
                    done_chunks: sent.min(total_chunks),
                    total_chunks,
                });
            }
            _ => {
                let message = read_message(stream)?;
                if let Err(e) = machine.handle(message) {
                    match e {
                        // Abgelehnt ist kein Fehler: melden und normal beenden.
                        CoreError::Rejected(reason) => {
                            let _ = events.send(Event::Rejected { id, reason });
                            return Ok(());
                        }
                        CoreError::RemoteError { .. } => bail!("Error -> {peer}: {e}"),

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
