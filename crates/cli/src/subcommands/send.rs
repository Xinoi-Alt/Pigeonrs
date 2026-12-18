use std::io::Write;
use std::net::SocketAddr;

use crate::SendArgs;
use anyhow::bail;

use pigeonrs_transfer::{Event, device_name, send_to};

/// `pigeonrs send <datei> --ip <ip>`: verbindet sich mit dem empfänger und schickt die datei rüber
pub fn send(args: &SendArgs) -> anyhow::Result<()> {
    let Some(ip) = args.target.ip else {
        bail!("Senden an einen Gerätenamen geht noch nicht, bitte --ip <IP> angeben");
    };
    let addr = SocketAddr::new(ip, args.port);

    let (tx, rx) = std::sync::mpsc::channel();
    let printer = std::thread::spawn(move || {
        for event in rx {
            match event {
                Event::Connected { peer, .. } => println!("Verbunden mit {peer}!"),
                Event::Progress {
                    done_chunks,
                    total_chunks,
                    ..
                } => {
                    print!("\r{done_chunks}/{total_chunks} Chunks");
                    let _ = std::io::stdout().flush();
                }
                Event::Finished { .. } => println!("\nFertig Übertragen"),
                Event::Rejected { reason, .. } => println!("\nAbgelehnt: {reason:?}"),
                _ => {}
            }
        }
    });
    let result = send_to(addr, &args.file, &device_name(), 0, &tx);
    drop(tx);
    let _ = printer.join();
    if result.is_err() {
        eprintln!();
    }
    result?;

    Ok(())
}
