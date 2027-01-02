use crate::{Event, Result, Throughput, TransferError, TransferId};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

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
    id: TransferId,
    events: &Sender<Event>,
    decision: &Receiver<bool>,
) -> Result<()> {
    let peer = hello_as_receiver(stream, device_name)?;
    let _ = events.send(Event::Connected { id, peer });

    // Maschine prüft Offer komplett, bevor irgendwas auf die platte geschrieben wird:
    // Dateiname, Dateigröße, Chunk-Größe, Anzahl der Hashes und Manifest-Hash
    let mut machine = ReceiverMachine::new();
    let first = read_message(stream)?;
    if let Err(e) = machine.handle(first) {
        send_error(stream, e.error_code(), e.to_string());
        return Err(TransferError::InvalidOffer(e));
    }

    let offer = machine
        .offer()
        .ok_or(TransferError::Internal("kein Offer gespeichert"))?
        .clone();
    let Offer {
        file_name,
        manifest,
    } = offer.clone();

    // Datei gibt es schon: nicht erst fragen, sondern direkt ablehnen.
    if target_dir.join(&file_name).exists() {
        if let Some(reject_msg) = machine.reject(RejectReason::FileExists) {
            write_message(stream, &reject_msg)?;
        }
        let _ = events.send(Event::Rejected {
            id,
            reason: RejectReason::FileExists,
        });
        return Ok(());
    }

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
    let file = match open_part_file(target_dir, &file_name, manifest.file_size) {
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

    let accept_msg = machine
        .accept(have)
        .ok_or(TransferError::Internal("Accept nicht möglich"))?;

    // Uhr ab dem Accept, gemessen wird bis Done geschrieben ist.
    let started = Instant::now();

    // ab hier gehört file diesen thread: bei Fehler löschen
    // store result from Thread
    write_message(stream, &accept_msg)?;
    let received_bytes = receive_chunks(
        stream,
        &mut machine,
        file,
        &manifest,
        id,
        events,
        have_chunk_count,
    )?;

    // Transfer fertig
    let (_, done_msg) = match complete_transfer(&mut machine, target_dir) {
        Ok(ok) => ok,
        Err(e) => {
            send_error(stream, e.error_code(), e.to_string());
            return Err(e.into());
        }
    };

    write_message(stream, &done_msg)?;
    let throughput = Throughput {
        bytes: received_bytes,
        elapsed: started.elapsed(),
    };
    let _ = events.send(Event::Finished { id, throughput });
    Ok(())
}

/// empfängt alle chunks in beliebiger Reihenfolge
/// Maschine prüft alle Hashes: falsch -> Nack, richtig -> In Datei schreiben
/// Am Ende gesamt Hash prüfen
/// Gibt zurück, wie viele Chunk-Bytes geschrieben wurden (für den Durchsatz).
fn receive_chunks(
    stream: &mut (impl Read + Write),
    machine: &mut ReceiverMachine,
    mut file: File,
    manifest: &Manifest,
    id: TransferId,
    events: &Sender<Event>,
    mut done_chunks: usize,
) -> Result<u64> {
    let mut bytes: u64 = 0;
    while machine.state() == ReceiverState::Receiving {
        let message = read_message(stream)?;
        match machine.handle(message) {
            Ok(ReceiverAction::Write { index, data }) => {
                write_chunk(&mut file, index, manifest.chunk_size, &data)?;
                bytes += data.len() as u64;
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
                return Err(TransferError::Receive(e));
            }
        }
    }
    Ok(bytes)
}
