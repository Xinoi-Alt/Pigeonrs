use crate::{Command, EngineConfig, Event, receive_file, send_file, start};
use pigeonrs_core::hashing::{compute_manifest_hash, hash_chunk, hash_reader};
use pigeonrs_core::manifest_cache::save_manifest_cache;
use pigeonrs_core::{Bitmap, Offer};
use pigeonrs_protocol::{CHUNK_SIZE, ErrorCode, MIN_CHUNK_SIZE, Message};
use pigeonrs_transport::test_proxy::TestProxy;
use pigeonrs_transport::{
    FrameStream, hello_as_receiver, hello_as_sender, read_message, write_message,
};
use std::fs;
use std::net::SocketAddr;
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::thread::JoinHandle;
use std::time::Duration;

mod resume;

const TIMEOUT: Duration = Duration::from_secs(10);

/// jeder test kriegt seinen eigenen leeren ordner im temp-verzeichnis
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pigeonrs_test_{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

// Antwort, die schon auf "annehmen" steht.
fn accept_all() -> mpsc::Receiver<bool> {
    let (decide, decision) = mpsc::channel();
    decide.send(true).unwrap();
    decision
}

fn spawn_receiver(dir: PathBuf) -> (SocketAddr, JoinHandle<anyhow::Result<()>>) {
    // port 0: das betriebssystem sucht einen freien port, so stören sich parallele tests nicht
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();

    let handle = thread::spawn(move || {
        let (events, _rx) = mpsc::channel();
        let (stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(TIMEOUT)).unwrap();
        let mut stream = FrameStream::new(stream);
        receive_file(&mut stream, &dir, "Empfänger PC", 0, &events, &accept_all())
    });
    (addr, handle)
}

fn spawn_sender(addr: SocketAddr, source: PathBuf) -> JoinHandle<anyhow::Result<()>> {
    spawn_sender_with_events(addr, source).0
}

/// wie spawn_sender, gibt aber auch die events vom sender zurück
fn spawn_sender_with_events(
    addr: SocketAddr,
    source: PathBuf,
) -> (JoinHandle<anyhow::Result<()>>, mpsc::Receiver<Event>) {
    let (events, rx) = mpsc::channel();
    let handle = thread::spawn(move || {
        let stream = TcpStream::connect(addr).unwrap();
        stream.set_read_timeout(Some(TIMEOUT)).unwrap();
        let mut stream = FrameStream::new(stream);
        send_file(&mut stream, &source, "Sender PC", 0, &events)
    });
    (handle, rx)
}

/// schickt `data` als datei `file_name` über localhost
/// und gibt zurück, was sender und empfänger dazu sagen
fn transfer(
    name: &str,
    file_name: &str,
    data: &[u8],
) -> (anyhow::Result<()>, anyhow::Result<()>, PathBuf) {
    let send_dir = temp_dir(&format!("{name}_send"));
    let recv_dir = temp_dir(&format!("{name}_recv"));
    let source = send_dir.join(file_name);
    fs::write(&source, data).unwrap();

    let (addr, receiver) = spawn_receiver(recv_dir.clone());
    let sender = spawn_sender(addr, source);

    let sent = sender.join().unwrap();
    let received = receiver.join().unwrap();
    (sent, received, recv_dir)
}

#[test]
fn file_with_several_chunks_arrives_unchanged() {
    // 2,5 mib → 3 chunks bei 1 mib pro chunk
    let data: Vec<u8> = (0..2_621_440u32).map(|i| (i % 251) as u8).collect();
    let (sent, received, dir) = transfer("chunks", "daten.bin", &data);

    sent.unwrap();
    received.unwrap();
    assert_eq!(fs::read(dir.join("daten.bin")).unwrap(), data);
}

#[test]
fn empty_file_arrives() {
    let (sent, received, dir) = transfer("empty", "leer.txt", b"");

    sent.unwrap();
    received.unwrap();
    assert_eq!(fs::read(dir.join("leer.txt")).unwrap(), b"");
}

#[test]
fn existing_file_is_rejected() {
    let recv_dir = temp_dir("exists_recv");
    fs::write(recv_dir.join("da.txt"), b"alt").unwrap();

    let send_dir = temp_dir("exists_send");
    let source = send_dir.join("da.txt");
    fs::write(&source, b"neu").unwrap();

    // sender und empfänger laufen jeweils in einem eigenen thread, mit timeout
    let (addr, receiver) = spawn_receiver(recv_dir.clone());
    let sender = spawn_sender(addr, source);

    let sent = sender.join().unwrap();
    let received = receiver.join().unwrap();

    // Abgelehnt ist kein Fehler, beide Seiten enden normal.
    sent.unwrap();
    received.unwrap();
    // die alte datei muss unverändert bleiben
    assert_eq!(fs::read(recv_dir.join("da.txt")).unwrap(), b"alt");
}

fn fake_sender(recv_dir: &Path) -> (FrameStream<TcpStream>, JoinHandle<anyhow::Result<()>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let target = recv_dir.to_path_buf();
    let receiver = thread::spawn(move || {
        let (events, _rx) = mpsc::channel();
        let (stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(TIMEOUT)).unwrap();
        let mut stream = FrameStream::new(stream);
        receive_file(
            &mut stream,
            &target,
            "Empfänger PC",
            0,
            &events,
            &accept_all(),
        )
    });

    let stream = TcpStream::connect(addr).unwrap();
    stream.set_read_timeout(Some(TIMEOUT)).unwrap();
    let mut stream = FrameStream::new(stream);
    hello_as_sender(&mut stream, "Sender PC").unwrap();
    (stream, receiver)
}

/// offer für `data`, wobei jeder chunk `chunk_size` groß ist
fn offer_for(file_name: &str, data: &[u8], chunk_size: u32) -> (Message, Vec<Vec<u8>>) {
    let manifest = hash_reader(data, chunk_size).unwrap();
    let offer = Offer::new(file_name.to_string(), manifest).unwrap();
    let chunks = data
        .chunks(chunk_size as usize)
        .map(<[u8]>::to_vec)
        .collect();
    (offer.to_message(), chunks)
}

#[test]
fn broken_chunk_is_requested_three_times_then_transfer_fails() {
    let recv_dir = temp_dir("broken_recv");
    let (mut stream, receiver) = fake_sender(&recv_dir);

    // falscher sender: kündigt "richtig" an, schickt aber immer "falsch!"
    let offer = Message::Offer {
        file_name: "kaputt.txt".to_string(),
        file_size: 7,
        chunk_size: CHUNK_SIZE,
        chunk_hashes: vec![hash_chunk(b"richtig")],
        manifest_hash: compute_manifest_hash(&[hash_chunk(b"richtig")]),
    };
    write_message(&mut stream, &offer).unwrap();
    assert!(matches!(
        read_message(&mut stream).unwrap(),
        Message::Accept { .. }
    ));
    let chunk = Message::Chunk {
        index: 0,
        data: b"falsch!".to_vec(),
    };

    // die ersten 3 falschen versuche werden neu angefordert ...
    for _ in 0..3 {
        write_message(&mut stream, &chunk).unwrap();
        assert_eq!(
            read_message(&mut stream).unwrap(),
            Message::Nack { index: 0 }
        );
    }
    // ... beim vierten ist schluss
    write_message(&mut stream, &chunk).unwrap();
    assert!(matches!(
        read_message(&mut stream).unwrap(),
        Message::Error {
            code: ErrorCode::HashMismatch,
            ..
        }
    ));

    // die halbe datei ist wieder weg
    assert!(receiver.join().unwrap().is_err());
    assert!(!recv_dir.join("kaputt.txt").exists());
    assert!(recv_dir.join("kaputt.txt.part").exists());
}

/// 2. empfänger: erst kaputter chunk → nack, dann der richtige → datei kommt an
#[test]
fn receiver_accepts_chunk_after_nack() {
    let recv_dir = temp_dir("nack_ok_recv");
    let (mut stream, receiver) = fake_sender(&recv_dir);

    let (offer, chunks) = offer_for("nack.txt", b"richtig", CHUNK_SIZE);
    write_message(&mut stream, &offer).unwrap();
    assert!(matches!(
        read_message(&mut stream).unwrap(),
        Message::Accept { .. }
    ));

    // erst kaputt → nack, dann der richtige chunk → done
    let kaputt = Message::Chunk {
        index: 0,
        data: b"falsch!".to_vec(),
    };
    write_message(&mut stream, &kaputt).unwrap();
    assert_eq!(
        read_message(&mut stream).unwrap(),
        Message::Nack { index: 0 }
    );
    let richtig = Message::Chunk {
        index: 0,
        data: chunks[0].clone(),
    };
    write_message(&mut stream, &richtig).unwrap();
    assert!(matches!(
        read_message(&mut stream).unwrap(),
        Message::Done { .. }
    ));

    receiver.join().unwrap().unwrap();
    assert_eq!(fs::read(recv_dir.join("nack.txt")).unwrap(), b"richtig");
}

/// 3. sender: bekommt ein nack → schickt denselben chunk nochmal
#[test]
fn sender_sends_chunk_again_after_nack() {
    let send_dir = temp_dir("nack_send");
    let source = send_dir.join("nack.txt");
    fs::write(&source, b"hallo welt").unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let sender = spawn_sender(addr, source);

    // falscher empfänger: nimmt an, fordert den ersten chunk einmal neu an
    let (stream, _) = listener.accept().unwrap();
    stream.set_read_timeout(Some(TIMEOUT)).unwrap();
    let mut stream = FrameStream::new(stream);
    hello_as_receiver(&mut stream, "Empfänger PC").unwrap();
    let offer = Offer::from_message(read_message(&mut stream).unwrap()).unwrap();
    let accept = Bitmap::new(offer.manifest.chunk_count()).to_accept();
    write_message(&mut stream, &accept).unwrap();

    let first = read_message(&mut stream).unwrap();
    assert!(matches!(first, Message::Chunk { index: 0, .. }));
    write_message(&mut stream, &Message::Nack { index: 0 }).unwrap();
    let second = read_message(&mut stream).unwrap();
    assert_eq!(first, second);

    let done = Message::Done {
        manifest_hash: offer.manifest.manifest_hash,
    };
    write_message(&mut stream, &done).unwrap();
    sender.join().unwrap().unwrap();
}

#[test]
fn transfer_through_proxy_without_limits() {
    let data: Vec<u8> = (0..2_621_440u32).map(|i| (i % 251) as u8).collect();
    let send_dir = temp_dir("proxy_send");
    let rec_dir = temp_dir("proxy_rec");
    let source = send_dir.join("daten.bin");
    fs::write(&source, &data).unwrap();

    let (rec_addr, rec) = spawn_receiver(rec_dir.clone());
    let proxy = TestProxy::start(rec_addr, vec![None]).unwrap();
    let sender = spawn_sender(proxy.addr, source);

    sender.join().unwrap().unwrap();
    rec.join().unwrap().unwrap();
    assert_eq!(fs::read(rec_dir.join("daten.bin")).unwrap(), data);
}

#[test]
fn proxy_cut_connection_makes_both_sides_fail() {
    let data: Vec<u8> = (0..2_621_440u32).map(|i| (i % 251) as u8).collect();
    let send_dir = temp_dir("proxy_fail_send");
    let rec_dir = temp_dir("proxy_fail_rec");
    let source = send_dir.join("daten.bin");
    fs::write(&source, &data).unwrap();

    let (rec_addr, rec) = spawn_receiver(rec_dir.clone());
    let proxy = TestProxy::start(rec_addr, vec![Some(1_500_000)]).unwrap();
    let sender = spawn_sender(proxy.addr, source);

    let sent = sender.join().unwrap();
    let received = rec.join().unwrap();

    assert!(sent.is_err());
    assert!(received.is_err());
    assert!(!rec_dir.join("daten.bin").exists());
    assert!(rec_dir.join("daten.bin.part").exists()); // bleibt für Resume
    assert!(rec_dir.join("daten.bin.pigeonrs").exists());
}

/// accept meldet die schon vorhandenen chunks, der sender schickt nur den rest
#[test]
fn resume_accept_lists_valid_chunks_and_only_missing_ones_are_sent() {
    let recv_dir = temp_dir("resume_accept_recv");
    let data: Vec<u8> = (0..10_000u32).map(|i| (i % 251) as u8).collect(); // 3 chunks
    let size = MIN_CHUNK_SIZE as usize;

    // .part von einem abgebrochenen versuch: nur chunk 0 ist da, der rest sind nullen
    let mut part = vec![0u8; data.len()];
    part[..size].copy_from_slice(&data[..size]);
    fs::write(recv_dir.join("resume.bin.part"), &part).unwrap();

    let (mut stream, receiver) = fake_sender(&recv_dir);
    let (offer, chunks) = offer_for("resume.bin", &data, MIN_CHUNK_SIZE);
    let cached = Offer::from_message(offer.clone()).unwrap();
    save_manifest_cache(&recv_dir, &cached).unwrap();
    write_message(&mut stream, &offer).unwrap();

    let Message::Accept { have } = read_message(&mut stream).unwrap() else {
        panic!("Accept erwartet");
    };
    let have = Bitmap::from_bytes(have, chunks.len()).unwrap();
    assert!(have.get(0));
    assert!(!have.get(1));
    assert!(!have.get(2));

    for index in have.missing() {
        let chunk = Message::Chunk {
            index: index as u32,
            data: chunks[index].clone(),
        };
        write_message(&mut stream, &chunk).unwrap();
    }
    assert!(matches!(
        read_message(&mut stream).unwrap(),
        Message::Done { .. }
    ));

    receiver.join().unwrap().unwrap();
    assert_eq!(fs::read(recv_dir.join("resume.bin")).unwrap(), data);
    assert!(!recv_dir.join("resume.bin.part").exists());
}

/// .part ist schon komplett (nur das umbenennen fehlte): accept ohne lücken, sofort done
#[test]
fn complete_part_file_is_finished_without_any_chunks() {
    let recv_dir = temp_dir("resume_complete_recv");
    let data: Vec<u8> = (0..10_000u32).map(|i| (i % 251) as u8).collect(); // 3 chunks
    fs::write(recv_dir.join("fertig.bin.part"), &data).unwrap();

    let (mut stream, receiver) = fake_sender(&recv_dir);
    let (offer, chunks) = offer_for("fertig.bin", &data, MIN_CHUNK_SIZE);
    let cached = Offer::from_message(offer.clone()).unwrap();
    save_manifest_cache(&recv_dir, &cached).unwrap();
    write_message(&mut stream, &offer).unwrap();

    let Message::Accept { have } = read_message(&mut stream).unwrap() else {
        panic!("Accept erwartet");
    };
    assert!(
        Bitmap::from_bytes(have, chunks.len())
            .unwrap()
            .is_complete()
    );

    // der sender muss keinen chunk schicken, done kommt direkt
    assert!(matches!(
        read_message(&mut stream).unwrap(),
        Message::Done { .. }
    ));

    receiver.join().unwrap().unwrap();
    assert_eq!(fs::read(recv_dir.join("fertig.bin")).unwrap(), data);
    assert!(!recv_dir.join("fertig.bin.part").exists());
}

#[test]
fn changed_source_file_gives_clear_error() {
    let send_dir = temp_dir("changed_send");
    let source = send_dir.join("aendert_sich.txt");
    fs::write(&source, b"alter inhalt").unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let sender = spawn_sender(addr, source.clone());

    // falscher empfänger: nimmt das offer an
    let (stream, _) = listener.accept().unwrap();
    stream.set_read_timeout(Some(TIMEOUT)).unwrap();
    let mut stream = FrameStream::new(stream);
    hello_as_receiver(&mut stream, "Empfänger PC").unwrap();
    let offer = Offer::from_message(read_message(&mut stream).unwrap()).unwrap();

    // nach dem hashen wird die datei geändert
    fs::write(&source, b"neuer inhalt").unwrap();

    let accept = Bitmap::new(offer.manifest.chunk_count()).to_accept();
    write_message(&mut stream, &accept).unwrap();

    // statt falscher daten kommt ein error
    assert!(matches!(
        read_message(&mut stream).unwrap(),
        Message::Error {
            code: ErrorCode::Internal,
            ..
        }
    ));
    let err = sender.join().unwrap().unwrap_err();
    assert!(err.to_string().contains("source file changed"));
}

/// Engine: empfangen starten, datei senden, annehmen → beide seiten melden finished.
#[test]
fn engine_sends_and_receives_file() {
    let send_dir = temp_dir("engine_send");
    let recv_dir = temp_dir("engine_recv");
    let source = send_dir.join("engine.txt");
    fs::write(&source, b"hallo engine").unwrap();

    let (commands, events) = start(EngineConfig::new("Test PC".to_string()));
    commands
        .send(Command::Listen {
            port: 0,
            target_dir: recv_dir.clone(),
        })
        .unwrap();

    // Port 0: das betriebssystem vergibt einen freien port, die engine meldet ihn.
    let port = match events.recv_timeout(TIMEOUT).unwrap() {
        Event::Listening { port } => port,
        other => panic!("erwartet Listening, bekommen {other:?}"),
    };
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    commands.send(Command::Send { path: source, addr }).unwrap();

    // Eingehende datei annehmen, bis sender und empfänger finished melden.
    let mut finished = 0;
    while finished < 2 {
        match events.recv_timeout(TIMEOUT).unwrap() {
            Event::Incoming { id, .. } => commands.send(Command::Accept { id }).unwrap(),
            Event::Finished { .. } => finished += 1,
            Event::Failed { error, .. } => panic!("fehlgeschlagen: {error}"),
            _ => {}
        }
    }
    assert_eq!(
        fs::read(recv_dir.join("engine.txt")).unwrap(),
        b"hallo engine"
    );
}
