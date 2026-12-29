use crate::{Event, Throughput, Result, TransferError, TransferId};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::mpsc::Sender;
use std::time::Instant;

use pigeonrs_core::hashing::hash_file;
use pigeonrs_core::source::read_source_chunk;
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
) -> Result<()> {
    // erstmal alle hashes ausrechnen, dafür wird die datei einmal komplett gelesen
    let manifest = hash_file(path)?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(TransferError::InvalidFilename)?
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
    // Uhr und Zähler für den Durchsatz, die Uhr wird beim Accept neu gestellt.
    let mut started = Instant::now();
    let mut sent_bytes: u64 = 0;

    // Sendermaschine die in jedem Zustand sagt was als nächstes passiert
    loop {
        match machine.state() {
            SenderState::Finished => {
                let throughput = Throughput {
                    bytes: sent_bytes,
                    elapsed: started.elapsed(),
                };
                let _ = events.send(Event::Finished { id, throughput });
                return Ok(());
            }
            SenderState::Failed => return Err(TransferError::Failed { peer }),
            SenderState::Sending => {
                let Some(index) = machine.next_chunk() else {
                    return Err(TransferError::Internal("Zustand Sending aber kein Chunk"));
                };
                // liest den chunk und prüft dabei, ob sich die datei seit dem hashen geändert hat
                let data = match read_source_chunk(&mut file, &manifest, index) {
                    Ok(data) => data,
                    Err(e) => {
                        send_error(stream, e.error_code(), e.to_string());
                        return Err(TransferError::Send { peer, error: e });
                    }
                };

                sent_bytes += data.len() as u64;

                write_message(
                    stream,
                    &Message::Chunk {
                        index: index as u32,
                        data,
                    },
                )?;

                let _ = events.send(Event::Progress {
                    id,
                    done_chunks: total_chunks.saturating_sub(machine.pending_chunks()),
                    total_chunks,
                });
            }
            _ => {
                let message = read_message(stream)?;

                // Stoppuhr erst beim Accept starten (Bedenkzeit des Empfängers zählt nicht mit)
                if machine.state() == SenderState::WaitingForAccept {
                    started = Instant::now();
                }

                if let Err(e) = machine.handle(message) {
                    match e {
                        // Abgelehnt ist kein Fehler: melden und normal beenden.
                        CoreError::Rejected(reason) => {
                            let _ = events.send(Event::Rejected { id, reason });
                            return Ok(());
                        }
                        CoreError::RemoteError { .. } => {
                            return Err(TransferError::Send { peer, error: e });
                        }

                        _ => {
                            send_error(stream, e.error_code(), e.to_string());
                            return Err(TransferError::Send { peer, error: e });
                        }
                    }
                }
            }
        }
    }
}
