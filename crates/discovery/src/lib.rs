//! Discovery per UDP Broadcast
//! Format "PGRS" | version (u16 BE) | tcp_port (u16 BE) | device_name (UTF-8)
use std::net::SocketAddr;
use std::net::UdpSocket;
use std::thread;
use std::time::Duration;

mod error;
mod message;
pub use error::{DiscoveryError, Result};
pub use message::{Announce, MAGIC, MAX_NAME_LEN, MAX_PACKET_LEN, VERSION};

pub const DISCOVERY_PORT: u16 = pigeonrs_protocol::UDP_PORT;

//Schickt ein einzelnes Discovery-Paket an die Adresse 'target'
pub fn send_announce(socket: &UdpSocket, announce: &Announce, target: &str) -> Result<()> {
    let packet = announce.to_bytes()?;
    socket
        .send_to(&packet, target)
        .map_err(|e| DiscoveryError::Send {
            target: target.to_string(),
            source: e,
        })?;
    Ok(())
}

//Schickt alle 2 Sekunden ein Discovery-Paket per Broadcast (läuft endlos)
pub fn announce_loop(announce: &Announce, port: u16) -> Result<()> {
    announce.to_bytes()?;

    let address = "0.0.0.0:0";
    let socket = UdpSocket::bind(address).map_err(|e| DiscoveryError::Bind {
        address: address.to_string(),
        source: e,
    })?;

    socket
        .set_broadcast(true)
        .map_err(|e| DiscoveryError::EnableBroadcast { source: e })?;
    let target = format!("255.255.255.255:{port}");
    loop {
        send_announce(&socket, announce, &target)?;
        thread::sleep(Duration::from_secs(2));
    }
}

//Wartet auf ein gültiges Discovery Paket. Ungültige Pakete werden übersprungen.
//Gibt das Announce und die Adresse des Absenders zurück.
pub fn receive_announce(socket: &UdpSocket) -> Result<(Announce, SocketAddr)> {
    let mut buffer = [0u8; 65536];
    loop {
        let (length, sender) = socket
            .recv_from(&mut buffer)
            .map_err(|e| DiscoveryError::Receive { source: e })?;
        let received = &buffer[0..length];
        if let Ok(announce) = Announce::from_bytes(received) {
            return Ok((announce, sender));
        }
    }
}

pub fn bind_listener(port: u16) -> Result<UdpSocket> {
    let address = format!("0.0.0.0:{port}");
    let socket = UdpSocket::bind(&address).map_err(|e| DiscoveryError::Bind {
        address: address.clone(),
        source: e,
    })?;
    Ok(socket)
}
#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Announce {
        Announce {
            device_name: "Laptop".to_string(),
            tcp_port: 52530,
        }
    }

    #[test]
    fn send_announce_arrives() {
        let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
        receiver
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let target = receiver.local_addr().unwrap().to_string();

        let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
        send_announce(&sender, &sample(), &target).unwrap();

        let mut buffer = [0; 1024];
        let (length, _) = receiver.recv_from(&mut buffer).unwrap();
        let received = &buffer[0..length];
        assert_eq!(Announce::from_bytes(received).unwrap(), sample());
    }

    #[test]
    fn receive_announce_skips_invalid_packets() {
        let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
        receiver
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let target = receiver.local_addr().unwrap().to_string();

        let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
        sender.send_to(&[1, 2, 3], &target).unwrap();
        send_announce(&sender, &sample(), &target).unwrap();

        let (announce, _) = receive_announce(&receiver).unwrap();
        assert_eq!(announce, sample());
    }
}
