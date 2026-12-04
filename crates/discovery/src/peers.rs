//!Liste für alle Geräte die gefunden wurden und bereit sind zu interagieren 

use std::net::IpAddr;
use std::net::SocketAddr;
use std::time::Instant;
use std::collections::HashMap;
use crate::Announce;


///ein Gerät das später als Teil der Liste angezeigt wird
#[derive(Debug, Clone)]
pub struct Peer {
    pub ip_addr: IpAddr,
    pub last_seen: Instant,
    pub announce: Announce, 
}

///Liste die alle verfügbaren Geräte anzeigt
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
    pub fn update(&mut self, announce: Announce, sender: SocketAddr, now: Instant) {
        let ip_addr = sender.ip();
        let key = (ip_addr, announce.tcp_port);
        self.peers.insert(
            key, 
            Peer {
                ip_addr,
                last_seen:now,
                announce,
            },
        );
    }
}

/// Standardwert: leere PeerList, macht dasselbe wie new()
impl Default for PeerList {
    fn default() -> Self {
        Self::new()
    }
}
