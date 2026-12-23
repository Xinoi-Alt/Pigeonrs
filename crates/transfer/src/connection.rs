use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::sync::mpsc::Sender;

use anyhow::Context;
use pigeonrs_transport::FrameStream;

use crate::{CONNECT_TIMEOUT, Event, IO_TIMEOUT, SENDER_READ_TIMEOUT, TransferId, send_file};

/// verbindet sich mit dem Empfänger und schickt die Datei
pub fn send_to(
    addr: SocketAddr,
    path: &Path,
    device_name: &str,
    id: TransferId,
    events: &Sender<Event>,
) -> anyhow::Result<()> {
    let stream = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)
        .with_context(|| format!("failed to connect to {addr}"))?;
    stream.set_read_timeout(Some(SENDER_READ_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    let mut stream = FrameStream::new(stream);
    send_file(&mut stream, path, device_name, id, events)
}
