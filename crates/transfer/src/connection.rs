use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::{io, thread};

use anyhow::Context;
use pigeonrs_discovery::{Announce, DISCOVERY_PORT, announce_loop};
use pigeonrs_transport::{Event, FrameStream, serve};

use crate::{
    CONNECT_TIMEOUT, IO_TIMEOUT, SENDER_READ_TIMEOUT, TransferEvent, receive_file, send_file,
};

/// verbindet sich mit dem Empfänger und schickt die Datei
pub fn send_to(
    addr: SocketAddr,
    path: &Path,
    device_name: &str,
    events: &Sender<TransferEvent>,
) -> anyhow::Result<()> {
    let stream = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)
        .with_context(|| format!("failed to connect to {addr}"))?;
    stream.set_read_timeout(Some(SENDER_READ_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    let mut stream = FrameStream::new(stream);
    send_file(&mut stream, path, device_name, events)
}

/// lauscht dauerhaft auf `port` und empfängt jede Verbindung in einem eigenen Thread
pub fn listen(
    port: u16,
    target_dir: PathBuf,
    device_name: String,
    transfer_events: Sender<TransferEvent>,
    connection_events: Sender<Event>,
) -> anyhow::Result<()> {
    let announce = Announce::new(device_name.clone(), port, None);
    thread::spawn(move || {
        if let Err(e) = announce_loop(&announce, DISCOVERY_PORT) {
            eprint!("Announce fehlgeschlafen {e}");
        }
    });

    serve(
        (Ipv4Addr::UNSPECIFIED, port),
        move |_id, stream, _events| {
            stream.set_read_timeout(Some(IO_TIMEOUT))?;
            stream.set_write_timeout(Some(IO_TIMEOUT))?;
            let mut stream = FrameStream::new(stream);
            receive_file(&mut stream, &target_dir, &device_name, &transfer_events)
                .map_err(|e| io::Error::other(format!("{e:#}")))?;
            Ok(())
        },
        connection_events,
    )?;
    Ok(())
}
