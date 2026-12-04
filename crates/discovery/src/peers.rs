//!Liste für alle Geräte die gefunden wurden und bereit sind zu interagieren 

use std::net::IpAddr;
use std::time::Instant;
use crate::Announce;
use std::collections::HashMap;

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
}

impl Default for PeerList {
    fn default() -> Self {
        Self::new()
    }
}
