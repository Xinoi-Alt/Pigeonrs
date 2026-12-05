//! Liste für alle Geräte die gefunden wurden und bereit sind zu interagieren

use crate::Announce;
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::time::{Duration, Instant};

/// 10sekunden statt 2 damit nicht direkt abgebrochen wird wenn nur wenige UDP Pakete verloren gehen
pub const PEER_TIMEOUT: Duration = Duration::from_secs(10);

/// ein Gerät das später als Teil der Liste angezeigt wird
#[derive(Debug, Clone)]
pub struct Peer {
    pub ip_addr: IpAddr,
    pub last_seen: Instant,
    pub announce: Announce,
}

/// Liste aller gefundenen Geräte
#[derive(Debug)]
pub struct PeerList {
    peers: HashMap<(IpAddr, u16), Peer>,
}

impl PeerList {
    pub fn new() -> PeerList {
        PeerList {
            peers: HashMap::new(),
        }
    }

    /// nimmt neue geräte auf und updated bekannte geräte
    pub fn update(&mut self, announce: Announce, sender: SocketAddr, now: Instant) {
        let ip_addr = sender.ip();
        let key = (ip_addr, announce.tcp_port);
        self.peers.insert(
            key,
            Peer {
                ip_addr,
                last_seen: now,
                announce,
            },
        );
    }

    /// entfernt alle Geräte die länger als PEER_TIMEOUT nicht gesendet haben
    pub fn remove_expired(&mut self, now: Instant) {
        self.peers
            .retain(|_key, peer| now.duration_since(peer.last_seen) < PEER_TIMEOUT);
    }

    /// gibt Peer liste zurück
    pub fn peers(&self) -> Vec<&Peer> {
        self.peers.values().collect()
    }
}

/// Standardwert: leere PeerList, macht dasselbe wie new()
impl Default for PeerList {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Announce {
        Announce::new("Laptop".to_string(), 52530, None)
    }

    #[test]
    fn same_device_is_only_listed_once() {
        let mut list = PeerList::new();
        let sender: SocketAddr = "192.168.0.5:40000".parse().unwrap();
        let now = Instant::now();

        list.update(sample(), sender, now);
        list.update(sample(), sender, now);
        assert_eq!(list.peers().len(), 1);
    }

    #[test]
    fn expired_peers_are_removed() {
        let mut list = PeerList::new();
        let sender: SocketAddr = "192.168.0.5:40000".parse().unwrap();
        let start = Instant::now();
        let later = start + PEER_TIMEOUT + Duration::from_secs(1);

        list.update(sample(), sender, start);
        list.remove_expired(later);

        assert!(list.peers().is_empty())
    }
}
