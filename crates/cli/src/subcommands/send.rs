use std::io::Write;
use std::net::SocketAddr;

use crate::SendArgs;
use anyhow::bail;

use pigeonrs_transfer::{Command, EngineConfig, Event, device_name, start};

/// `pigeonrs send <datei> --ip <ip>`: verbindet sich mit dem empfänger und schickt die datei rüber
pub fn send(args: &SendArgs) -> anyhow::Result<()> {
    let Some(ip) = args.target.ip else {
        bail!("Senden an einen Gerätenamen geht noch nicht, bitte --ip <IP> angeben");
    };
    let addr = SocketAddr::new(ip, args.port);

    // Engine starten und den Auftrag zum Senden schicken.
    let (commands, events) = start(EngineConfig::new(device_name()));
    commands.send(Command::Send {
        path: args.file.clone(),
        addr,
    })?;

    // Events ausgeben, bis die Übertragung fertig, abgelehnt oder fehlgeschlagen ist.
    for event in events {
        match event {
            Event::Connected { peer, .. } => println!("Verbunden mit {peer}!"),
            Event::Progress {
                done_chunks,
                total_chunks,
                ..
            } => {
                // Cursor an den Zeilenanfang, alten Stand überschreiben.
                print!("\r{done_chunks}/{total_chunks} Chunks");
                // Puffer sofort ausgeben, Fehler dabei ignorieren.
                let _ = std::io::stdout().flush();
            }
            Event::Finished { throughput, .. } => {
                println!("\nFertig übertragen: {throughput}");
                return Ok(());
            }
            Event::Rejected { reason, .. } => {
                println!("\nAbgelehnt: {reason:?}");
                return Ok(());
            }
            Event::Failed { error, .. } => {
                eprintln!();
                bail!("{error}");
            }
            _ => {}
        }
    }
    bail!("engine stopped unexpectedly")
}
