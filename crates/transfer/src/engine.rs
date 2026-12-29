//! Verbindung zwischen Oberfläche und Übertragung.
//! CLI und App schicken Aufträge, die Engine meldet, was passiert.
use crate::error::error_chain;
use crate::{IO_TIMEOUT, receive_file, send_to};
use crate::{IO_TIMEOUT, Throughput, receive_file, send_to};
use pigeonrs_discovery::{Announce, DISCOVERY_PORT, announce_loop};
use pigeonrs_protocol::RejectReason;
use pigeonrs_transport::{Event as ConnectionEvent, FrameStream, serve_listener};
use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

/// Nummer einer Übertragung.
pub type TransferId = u64;

/// Befehl von der Oberfläche an die Engine.
#[derive(Debug, Clone)]
pub enum Command {
    Send { path: PathBuf, addr: SocketAddr },
    Listen { port: u16, target_dir: PathBuf },
    Accept { id: TransferId },
    Reject { id: TransferId },
}

/// Meldung von der Engine an die Oberfläche.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Listening {
        port: u16,
    },
    ListenFailed {
        error: String,
    },
    AcceptFailed {
        error: String,
    },
    Connected {
        id: TransferId,
        peer: String,
    },
    Incoming {
        id: TransferId,
        file_name: String,
        file_size: u64,
    },
    Progress {
        id: TransferId,
        done_chunks: usize,
        total_chunks: usize,
    },
    Finished {
        id: TransferId,
        throughput: Throughput,
    },
    Rejected {
        id: TransferId,
        reason: RejectReason,
    },
    Failed {
        id: TransferId,
        error: String,
    },
}

/// Einstellungen der Engine.
#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub device_name: String,
}

impl EngineConfig {
    /// EngineConfig mit Gerätenamen anlegen.
    pub fn new(device_name: String) -> Self {
        Self { device_name }
    }
}

/// Kurzname für den Typ: Geteilter Besitz, gegenseitiger Ausschluss, Tabelle Nummer -> Kanal (true/false)
type Pending = Arc<Mutex<HashMap<TransferId, Sender<bool>>>>;

/// Gemeinsamer Nummernzähler, atomic damit mehrere Threads gleichzeitig hochzählen dürfen.
static NEXT_ID: AtomicU64 = AtomicU64::new(0);

/// Nächste freie ID holen.
fn next_id() -> TransferId {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

/// Startet die Engine, gibt der Oberfläche den Sender für Befehle und den Receiver für Events zurück.
pub fn start(config: EngineConfig) -> (Sender<Command>, Receiver<Event>) {
    let (command_tx, command_rx) = mpsc::channel();
    let (event_tx, event_rx) = mpsc::channel();
    let pending: Pending = Arc::new(Mutex::new(HashMap::new()));

    thread::spawn(move || {
        for command in command_rx {
            match command {
                Command::Send { path, addr } => start_send(path, addr, &config, &event_tx),
                Command::Listen { port, target_dir } => {
                    start_listen(port, target_dir, &config, &event_tx, &pending)
                }
                Command::Accept { id } => answer(&pending, id, true),
                Command::Reject { id } => answer(&pending, id, false),
            }
        }
    });
    (command_tx, event_rx)
}

/// Accept/Reject der Oberfläche an den wartenden Empfang weitergeben.
fn answer(pending: &Pending, id: TransferId, accepted: bool) {
    let Ok(mut waiting) = pending.lock() else {
        return;
    };
    if let Some(decide) = waiting.remove(&id) {
        let _ = decide.send(accepted);
    }
}

/// Senden in eigenem Thread, damit die Engine weitere Befehle annehmen kann.
fn start_send(path: PathBuf, addr: SocketAddr, config: &EngineConfig, events: &Sender<Event>) {
    let id = next_id();
    let device_name = config.device_name.clone();
    let events = events.clone();
    thread::spawn(move || {
        if let Err(e) = send_to(addr, &path, &device_name, id, &events) {
            let _ = events.send(Event::Failed {
                id,
                error: error_chain(&e),
            });
        }
    });
}

/// Port öffnen, Listening oder ListenFailed melden und im Hintergrund auf Verbindungen warten.
fn start_listen(
    port: u16,
    target_dir: PathBuf,
    config: &EngineConfig,
    events: &Sender<Event>,
    pending: &Pending,
) {
    // Port öffnen, bei Fehler melden und aufhören.
    let listener = match TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)) {
        Ok(listener) => listener,
        Err(e) => {
            let _ = events.send(Event::ListenFailed {
                error: e.to_string(),
            });
            return;
        }
    };

    // Tatsächlichen Port holen, bei Fehler melden und aufhören.
    let actual_port = match listener.local_addr() {
        Ok(addr) => addr.port(),
        Err(e) => {
            let _ = events.send(Event::ListenFailed {
                error: e.to_string(),
            });
            return;
        }
    };
    let _ = events.send(Event::Listening { port: actual_port });
    let announce = Announce::new(config.device_name.clone(), actual_port, None);
    // Announce in eigenem Thread, weil announce_loop endlos sendet.
    thread::spawn(move || {
        let _ = announce_loop(&announce, DISCOVERY_PORT);
    });

    let device_name = config.device_name.clone();
    let events = events.clone();
    let pending = Arc::clone(pending);

    // Fehler beim Annehmen einer Verbindung von transport als eigenes Event weitergeben.
    let (connection_tx, connection_rx) = mpsc::channel();
    let forward = events.clone();
    thread::spawn(move || {
        for event in connection_rx {
            if let ConnectionEvent::AcceptFailed { error } = event {
                let _ = forward.send(Event::AcceptFailed { error });
            }
        }
    });

    // Im Hintergrund auf Verbindungen warten, jede bekommt einen eigenen Thread mit receive_one.
    thread::spawn(move || {
        let _ = serve_listener(
            listener,
            move |_, stream, _| {
                receive_one(stream, &target_dir, &device_name, &events, &pending);
                Ok(())
            },
            connection_tx,
        );
    });
}

/// Eine Verbindung empfangen: Nummer holen, Antwort-Kanal in die Tabelle legen, Fehler melden.
fn receive_one(
    stream: TcpStream,
    target_dir: &Path,
    device_name: &str,
    events: &Sender<Event>,
    pending: &Pending,
) {
    // Hängende Verbindung nach IO_TIMEOUT abbrechen.
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));

    // Eigene ID holen und den Sender für die Antwort unter dieser ID in die Tabelle legen.
    let id = next_id();
    let (decide, decision) = mpsc::channel();
    if let Ok(mut waiting) = pending.lock() {
        waiting.insert(id, decide);
    }

    // Verbindung in Frames verpacken und Datei empfangen, wartet dabei auf Accept/Reject.
    let mut stream = FrameStream::new(stream);
    let result = receive_file(&mut stream, target_dir, device_name, id, events, &decision);

    // Aufräumen, falls die Übertragung ohne Antwort zu Ende ging.
    if let Ok(mut waiting) = pending.lock() {
        waiting.remove(&id);
    }
    if let Err(e) = result {
        let _ = events.send(Event::Failed {
            id,
            error: error_chain(&e),
        });
    }
}
