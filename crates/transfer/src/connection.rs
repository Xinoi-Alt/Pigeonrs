use std::{net::{SocketAddr, TcpStream}, path::Path, sync::mpsc::Sender};
use anyhow::Context;
use pigeonrs_transport::FrameStream;
use crate::{TransferEvent, send_file};

/// verbindet sich mit dem Empfänger und schickt die Datei
pub fn send_to(
    addr: SocketAddr,
    path: &Path,
    device_name: &str,
    events: &Sender<TransferEvent>,
) -> anyhow::Result<()> {

    let stream = TcpStream::connect(addr).with_context(|| format!("failed to connect to {addr}"))?;
    let mut stream = FrameStream::new(stream);

    send_file(&mut stream, path, device_name, events)

}