use crate::{Event, TransferId};
use std::fs;
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use anyhow::{Context, bail};
use pigeonrs_core::file_writer::{create_part_file, part_path, verify_manifest, write_chunk};
use pigeonrs_core::{
    Bitmap, CoreError, Manifest, Offer, ReceiverAction, ReceiverMachine, ReceiverState,
};
use pigeonrs_protocol::{ErrorCode, RejectReason};
use pigeonrs_transport::{hello_as_receiver, read_message, send_error, write_message};

/// ablauf beim empfänger: hello → offer checken → accept oder reject → chunks checken und schreiben → done
pub fn receive_file(
    stream: &mut (impl Read + Write),
    target_dir: &Path,
    device_name: &str,
    id: TransferId,
    events: &Sender<Event>,
    decision: &Receiver<bool>,
) -> anyhow::Result<()> {
    let peer = hello_as_receiver(stream, device_name)?;
    let _ = events.send(Event::Connected { id, peer });

    // Maschine prüft Offer komplett, bevor irgendwas auf die platte geschrieben wird:
    // Dateiname, Dateigröße, Chunk-Größe, Anzahl der Hashes und Manifest-Hash
    let mut machine = ReceiverMachine::new();
    let first = read_message(stream)?;
    if let Err(e) = machine.handle(first) {
        send_error(stream, e.error_code(), e.to_string());
        bail!("ungültiges Offer: {e}");
    }
    let Offer {
        file_name,
        manifest,
    } = machine.offer().context("kein Offer gespeichert")?.clone();

    // Oberfläche fragen und höchstens 30s auf Antwort warten, keine Antwort == Ablehnung.
    let _ = events.send(Event::Incoming {
        id,
        file_name: file_name.clone(),
        file_size: manifest.file_size,
    });
    let accepted = decision
        .recv_timeout(Duration::from_secs(30))
        .unwrap_or(false);
    if !accepted {
        if let Some(reject_msg) = machine.reject(RejectReason::Declined) {
            write_message(stream, &reject_msg)?;
        }
        let _ = events.send(Event::Rejected {
            id,
            reason: RejectReason::Declined,
        });
        return Ok(());
    }

    // Datei wird vor dem Accept angelegt und nicht erst beim ersten chunk
    // Bei Datei mit gleichem Namen -> direkt ein Reject
    let path = target_dir.join(&file_name);
    let part = part_path(target_dir, &file_name);
    let file = match create_part_file(target_dir, &file_name, manifest.file_size) {
        Ok(file) => file,
        Err(CoreError::AlreadyExists { .. }) => {
            if let Some(reject_msg) = machine.reject(RejectReason::FileExists) {
                write_message(stream, &reject_msg)?;
            }
            // Ablehnung melden und normal beenden.
            let _ = events.send(Event::Rejected {
                id,
                reason: RejectReason::FileExists,
            });
            return Ok(());
        }
        Err(e) => return Err(e.into()),
    };

    // resume gibt's noch nicht, also bitmap komplett 0 = wir wollen alle chunks
    let accept_msg = machine
        .accept(Bitmap::new(manifest.chunk_count()))
        .context("Accept nicht möglich")?;

    // ab hier gehört file diesen thread: bei Fehler löschen
    // store result from Thread
    let result = write_message(stream, &accept_msg)
        .map_err(anyhow::Error::from)
        .and_then(|()| {
            // wenn write_message Ok dann:
            receive_chunks(
                stream,
                &mut machine,
                file,
                target_dir,
                &file_name,
                &manifest,
                id,
                events,
            )
        });

    // check if Thread terminated with error
    if let Err(e) = result {
        let _ = fs::remove_file(&part);
        return Err(e);
    }

    // alles da und geprüft -> .part bekommt den richtigen Namen
    fs::rename(&part, &path)?;

    let done_msg = machine.finish().context("Done nicht möglich")?;
    write_message(stream, &done_msg)?;
    let _ = events.send(Event::Finished { id });
    Ok(())
}

/// empfängt alle chunks in beliebiger Reihenfolge
/// Maschine prüft alle Hashes: falsch -> Nack, richtig -> In Datei schreiben
/// Am Ende gesamt Hash prüfen
// Ausnahme: 8 Paramter erlaubt, damit receive_chunks nicht umgebaut werden muss.
#[allow(clippy::too_many_arguments)]
fn receive_chunks(
    stream: &mut (impl Read + Write),
    machine: &mut ReceiverMachine,
    mut file: File,
    target_dir: &Path,
    file_name: &str,
    manifest: &Manifest,
    id: TransferId,
    events: &Sender<Event>,
) -> anyhow::Result<()> {
    let mut done_chunks = 0;

    while machine.state() == ReceiverState::Receiving {
        let message = read_message(stream)?;
        match machine.handle(message) {
            Ok(ReceiverAction::Write { index, data }) => {
                write_chunk(&mut file, index, manifest.chunk_size, &data)?;
                done_chunks += 1;
                let _ = events.send(Event::Progress {
                    id,
                    done_chunks,
                    total_chunks: manifest.chunk_count(),
                });
            }
            Ok(ReceiverAction::Send(nack)) => write_message(stream, &nack)?,
            // Decide kommt nur direkt nach Offer -> oben schon behandelt
            Ok(ReceiverAction::Decide) => {}
            Err(e) => {
                send_error(stream, e.error_code(), e.to_string());
                bail!("Fehler beim Empfangen: {e}");
            }
        }
    }
    drop(file);

    if verify_manifest(target_dir, file_name, manifest).is_err() {
        send_error(stream, ErrorCode::HashMismatch, "file hash is incorrect");
        bail!("File Hash falsch");
    }
    Ok(())
}
