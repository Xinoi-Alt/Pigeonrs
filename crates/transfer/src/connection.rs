use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};

use anyhow::Context;
use pigeonrs_transport::{Event as ConnectionEvent, FrameStream, serve};

use crate::{Event, TransferId, receive_file, send_file};

/// verbindet sich mit dem Empfänger und schickt die Datei
pub fn send_to(
    addr: SocketAddr,
    path: &Path,
    device_name: &str,
    id: TransferId,
    events: &Sender<Event>,
) -> anyhow::Result<()> {
    let stream =
        TcpStream::connect(addr).with_context(|| format!("failed to connect to {addr}"))?;
    let mut stream = FrameStream::new(stream);
    send_file(&mut stream, path, device_name, id, events)
}

/// lauscht dauerhaft auf `port` und empfängt jede Verbindung in einem eigenen Thread
pub fn listen(
    port: u16,
    target_dir: PathBuf,
    device_name: String,
    transfer_events: Sender<Event>,
    connection_events: Sender<ConnectionEvent>,
) -> anyhow::Result<()> {
    serve(
        (Ipv4Addr::UNSPECIFIED, port),
        move |id, stream, _events| {
            let mut stream = FrameStream::new(stream);
            // Noch kann kein Nutzer antworten, darum selbst "JA" in den Kanal legen.
            let (decide, decision) = mpsc::channel();
            let _ = decide.send(true);
            receive_file(
                &mut stream,
                &target_dir,
                &device_name,
                id,
                &transfer_events,
                &decision,
            )
            .map_err(|e| io::Error::other(format!("{e:#}")))?;
            Ok(())
        },
        connection_events,
    )?;
    Ok(())
}
