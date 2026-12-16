use std::io::{self, Write};
use std::net::Ipv4Addr;
use std::sync::mpsc;
use std::thread;

use pigeonrs_transport::{Event, FrameStream, serve};

use crate::ReceiveArgs;
use pigeonrs_transfer::{TransferEvent, device_name, receive_file};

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

    // serve läuft für immer und ruft für jede verbindung den handler in einem neuen thread auf
    serve(
        (Ipv4Addr::UNSPECIFIED, args.port),
        move |id, stream, _events| {
            // Ab hier läuft alles über Frames.
            let mut stream = FrameStream::new(stream);
            let path = receive_file(&mut stream, &dir, &name, &transfer_tx)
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

fn print_transfer_event(event: TransferEvent) {
    match event {
        TransferEvent::Connected { peer } => println!("Verbunden mit {peer}"),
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
