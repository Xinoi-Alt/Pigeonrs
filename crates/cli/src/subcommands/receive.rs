use crate::ReceiveArgs;
use anyhow::bail;
use pigeonrs_transfer::{Command, EngineConfig, Event, device_name, start};
use std::io::Write;

/// `pigeonrs receive`: lauscht dauerhaft und nimmt jede verbindung in einem eigenen thread an
pub fn receive(args: &ReceiveArgs) -> anyhow::Result<()> {
    // Engine starten und den Auftrag zum Empfang schicken.
    let (commands, events) = start(EngineConfig::new(device_name()));
    commands.send(Command::Listen {
        port: args.port,
        target_dir: args.dir.clone(),
    })?;

    // Auf Events reagieren und jedes Event ausgeben.
    for event in events {
        match event {
            Event::Listening { port } => println!(
                "Warte auf Port {port} ... Dateien landen in {}",
                args.dir.display()
            ),
            Event::ListenFailed { error } => {
                bail!("failed to listen on port {}: {error}", args.port)
            }
            // CLI fragt noch nicht nach, darum jede eingehende Datei annehmen.
            Event::Incoming { id, .. } => commands.send(Command::Accept { id })?,
            _ => {}
        }
        print_transfer_event(event);
    }
    Ok(())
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
        Event::Finished { id, throughput } => {
            println!("\n[{id}] Fertig: {throughput}!")
        }
        Event::Rejected { id, reason } => {
            println!("\n[{id}] Abgelehnt: {reason:?}")
        }
        Event::Failed { id, error } => eprintln!("\n[{id}] Fehlgeschlagen: {error}"),
        Event::AcceptFailed { error } => eprintln!("Verbindung annehmen fehlgeschlagen: {error}"),
        _ => {}
    }
}
