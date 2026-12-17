use std::io::Write;
use std::net::SocketAddr;

use crate::SendArgs;
use anyhow::bail;

use pigeonrs_transfer::{TransferEvent, device_name, send_to};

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
                TransferEvent::Connected { peer } => println!("Verbunden mit {peer}!"),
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
    });
    let result = send_to(addr, &args.file, &device_name(), &tx);
    drop(tx);
    let _ = printer.join();
    if result.is_err() {
        eprintln!();
    }
    result?;

    println!("Fertig: {} wurde übertragen", args.file.display());
    Ok(())
}
