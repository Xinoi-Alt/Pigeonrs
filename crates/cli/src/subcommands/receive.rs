use std::io::Write;
use std::sync::mpsc;
use std::thread;

use pigeonrs_transport::Event as ConnectionEvent;

use crate::ReceiveArgs;
use pigeonrs_transfer::{Event, device_name, listen};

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

    listen(args.port, dir, name, transfer_tx, events_tx)?;

    Ok(())
}

/// gibt die events von serve aus, die unwichtigen werden ignoriert
fn print_event(event: ConnectionEvent) {
    match event {
        ConnectionEvent::Connected { id, peer } => println!("[{id}] Verbindung von {peer}"),
        ConnectionEvent::Disconnected {
            id,
            error: Some(error),
        } => eprintln!("[{id}] Abgebrochen: {error}"),
        ConnectionEvent::AcceptFailed { error } => {
            eprintln!("Verbindung annehmen fehlgeschlagen: {error}")
        }
        ConnectionEvent::Disconnected { error: None, .. } | ConnectionEvent::Received { .. } => {}
    }
}

fn print_transfer_event(event: Event) {
    match event {
        Event::Connected { id, peer } => println!("[{id}] Verbunden mit {peer}"),
        Event::Progress {
            done_chunks,
            total_chunks,
            ..
        } => {
            print!("\r{done_chunks}/{total_chunks} Chunks");
            let _ = std::io::stdout().flush();
        }
        Event::Incoming {
            id,
            file_name,
            file_size,
        } => {
            println!("[{id}] Datei {file_name} ({file_size} Bytes)")
        }
        Event::Finished { id } => {
            println!("\n[{id}] Fertig!")
        }
        Event::Rejected { id, reason } => {
            println!("\n[{id}] Abgelehnt: {reason:?}")
        }
        _ => {}
    }
}
