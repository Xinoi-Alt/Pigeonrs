use crate::TransferEvent;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

use anyhow::{Context, bail};
use pigeonrs_core::file_writer::*;
use pigeonrs_core::finish::complete_transfer;
use pigeonrs_core::manifest_cache::{resume_bitmap, save_manifest_cache};
use pigeonrs_core::{CoreError, Manifest, Offer, ReceiverAction, ReceiverMachine, ReceiverState};
use pigeonrs_protocol::RejectReason;
use pigeonrs_transport::{hello_as_receiver, read_message, send_error, write_message};

/// ablauf beim empfänger: hello → offer checken → accept oder reject → chunks checken und schreiben → done
pub fn receive_file(
    stream: &mut (impl Read + Write),
    target_dir: &Path,
    device_name: &str,
    events: &Sender<TransferEvent>,
) -> anyhow::Result<PathBuf> {
    let peer = hello_as_receiver(stream, device_name)?;
    let _ = events.send(TransferEvent::Connected { peer });

    // Maschine prüft Offer komplett, bevor irgendwas auf die platte geschrieben wird:
    // Dateiname, Dateigröße, Chunk-Größe, Anzahl der Hashes und Manifest-Hash
    let mut machine = ReceiverMachine::new();
    let first = read_message(stream)?;
    if let Err(e) = machine.handle(first) {
        send_error(stream, e.error_code(), e.to_string());
        bail!("ungültiges Offer: {e}");
    }
    let offer = machine.offer().context("kein Offer gespeichert")?.clone();
    let Offer {
        file_name,
        manifest,
    } = offer.clone();

    // Datei wird vor dem Accept angelegt und nicht erst beim ersten chunk
    // Bei Datei mit gleichem Namen -> direkt ein Reject
    let file = match open_part_file(target_dir, &file_name, manifest.file_size) {
        Ok(file) => file,
        Err(CoreError::AlreadyExists { path }) => {
            if let Some(reject_msg) = machine.reject(RejectReason::FileExists) {
                write_message(stream, &reject_msg)?;
            }
            bail!("{} ist schon vorhanden!", path.display());
        }
        Err(e) => return Err(e.into()),
    };

    // Get Bitmap
    let have = match resume_bitmap(target_dir, &offer) {
        Ok(bitmap) => bitmap,
        Err(e) => {
            send_error(stream, e.error_code(), e.to_string());
            return Err(e.into());
        }
    };
    let _ = save_manifest_cache(target_dir, &offer);
    let have_chunk_count = have.count_have();

    let accept_msg = machine.accept(have).context("Accept nicht möglich")?;

    // ab hier gehört file diesen thread: bei Fehler löschen
    // store result from Thread
    write_message(stream, &accept_msg)?;
    receive_chunks(
        stream,
        &mut machine,
        file,
        &manifest,
        events,
        have_chunk_count,
    )?;

    // Transfer fertig
    let (path, done_msg) = match complete_transfer(&mut machine, target_dir) {
        Ok(ok) => ok,
        Err(e) => {
            send_error(stream, e.error_code(), e.to_string());
            return Err(e.into());
        }
    };

    write_message(stream, &done_msg)?;
    let _ = events.send(TransferEvent::Finished);

    Ok(path)
}

/// empfängt alle chunks in beliebiger Reihenfolge
/// Maschine prüft alle Hashes: falsch -> Nack, richtig -> In Datei schreiben
/// Am Ende gesamt Hash prüfen
fn receive_chunks(
    stream: &mut (impl Read + Write),
    machine: &mut ReceiverMachine,
    mut file: File,
    manifest: &Manifest,
    events: &Sender<TransferEvent>,
    mut done_chunks: usize,
) -> anyhow::Result<()> {
    while machine.state() == ReceiverState::Receiving {
        let message = read_message(stream)?;
        match machine.handle(message) {
            Ok(ReceiverAction::Write { index, data }) => {
                write_chunk(&mut file, index, manifest.chunk_size, &data)?;
                done_chunks += 1;
                let _ = events.send(TransferEvent::Progress {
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
    Ok(())
}
