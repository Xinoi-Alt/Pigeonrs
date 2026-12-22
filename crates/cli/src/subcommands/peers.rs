use anyhow::Context;
use pigeonrs_discovery::{DISCOVERY_PORT, Peer, PeerList, bind_listener, collect_peers};
use std::time::Duration;

const SCAN_DURATION: Duration = Duration::from_secs(3);

pub fn list() -> anyhow::Result<()> {
    let socket = bind_listener(DISCOVERY_PORT).context("konnte discovery port nicht öffnen")?;

    println!("suche Geräte");
    let mut list = PeerList::new();

    collect_peers(&socket, &mut list, SCAN_DURATION).context("suche nach Geräte gescheitert")?;

    let mut peers = list.peers();

    if peers.is_empty() {
        println!("keine Geräte gefunden");
        return Ok(());
    }
    peers.sort_by(|a, b| a.announce.device_name.cmp(&b.announce.device_name));

    let width = peers
        .iter()
        .map(|p| p.announce.device_name.len())
        .max()
        .unwrap_or(0)
        .max("Name".len());
    println!("{:<width$}  Adresse", "Name");
    for peer in peers {
        println!("{}", format_peer(peer, width));
    }

    Ok(())
}

fn format_peer(peer: &Peer, width: usize) -> String {
    format!(
        "{:<width$}  {}:{}",
        peer.announce.device_name, peer.ip_addr, peer.announce.tcp_port
    )
}
// testing
#[cfg(test)]
mod tests {
    use super::*;

    use pigeonrs_discovery::Announce;
    use std::time::Instant;

    #[test]
    fn format_peer_shows_name_ip_and_port() {
        let peer = Peer {
            ip_addr: "192.168.0.5".parse().unwrap(),
            last_seen: Instant::now(),
            announce: Announce::new("Laptop".to_string(), 52530, None),
        };

        let line = format_peer(&peer, 20);

        assert!(line.contains("Laptop"));
        assert!(line.contains("192.168.0.5"));
        assert!(line.contains("52530"));
    }
}
