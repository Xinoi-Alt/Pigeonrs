use crate::subcommands::receive::receive_file;
use crate::subcommands::send::send_file;
use std::fs;
use std::net::SocketAddr;
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;
use std::thread::JoinHandle;
use std::time::Duration;

use pigeonrs_core::hashing::hash_chunk;
use pigeonrs_protocol::{CHUNK_SIZE, ErrorCode, Message};
use pigeonrs_transport::{hello_as_sender, read_message, write_message};

const TIMEOUT: Duration = Duration::from_secs(10);

/// jeder test kriegt seinen eigenen leeren ordner im temp-verzeichnis
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pigeonrs_test_{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn spawn_receiver(dir: PathBuf) -> (SocketAddr, JoinHandle<anyhow::Result<PathBuf>>) {
    // port 0: das betriebssystem sucht einen freien port, so stören sich parallele tests nicht
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();

    let handle = thread::spawn(move || {
        let (events, _rx) = mpsc::channel();
        let (mut stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(TIMEOUT)).unwrap();
        receive_file(&mut stream, &dir, "Empfänger PC", &events)
    });
    (addr, handle)
}

fn spawn_sender(addr: SocketAddr, source: PathBuf) -> JoinHandle<anyhow::Result<()>> {
    thread::spawn(move || {
        let (events, _rx) = mpsc::channel();
        let mut stream = TcpStream::connect(addr).unwrap();
        stream.set_read_timeout(Some(TIMEOUT)).unwrap();
        send_file(&mut stream, &source, "Sender PC", &events)
    })
}

/// schickt `data` als datei `file_name` über localhost
/// und gibt zurück, was sender und empfänger dazu sagen
fn transfer(
    name: &str,
    file_name: &str,
    data: &[u8],
) -> (anyhow::Result<()>, anyhow::Result<PathBuf>, PathBuf) {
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
    assert_eq!(received.unwrap(), dir.join("daten.bin"));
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

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let target = recv_dir.clone();
    let receiver = thread::spawn(move || {
        let (events, _rx) = mpsc::channel();
        let (mut stream, _) = listener.accept().unwrap();
        receive_file(&mut stream, &target, "Empfänger PC", &events)
    });

    let mut stream = TcpStream::connect(addr).unwrap();
    let sent = send_file(&mut stream, &source, "Sender PC", &mpsc::channel().0);

    assert!(sent.unwrap_err().to_string().contains("FileExists"));
    assert!(receiver.join().unwrap().is_err());
    // die alte datei muss unverändert bleiben
    assert_eq!(fs::read(recv_dir.join("da.txt")).unwrap(), b"alt");
}

#[test]
fn broken_chunk_leaves_no_file_behind() {
    let recv_dir = temp_dir("broken_recv");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let target = recv_dir.clone();
    let receiver = thread::spawn(move || {
        let (events, _rx) = mpsc::channel();
        let (mut stream, _) = listener.accept().unwrap();
        receive_file(&mut stream, &target, "Empfänger PC", &events)
    });

    // falscher sender: kündigt "richtig" an, schickt aber "falsch!"
    let mut stream = TcpStream::connect(addr).unwrap();
    hello_as_sender(&mut stream, "Sender PC").unwrap();
    let offer = Message::Offer {
        file_name: "kaputt.txt".to_string(),
        file_size: 7,
        chunk_size: CHUNK_SIZE,
        chunk_hashes: vec![hash_chunk(b"richtig")],
        manifest_hash: [0; 32],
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
    write_message(&mut stream, &chunk).unwrap();

    // empfänger meldet den fehler und die halbe datei ist wieder weg
    assert!(matches!(
        read_message(&mut stream).unwrap(),
        Message::Error {
            code: ErrorCode::HashMismatch,
            ..
        }
    ));
    assert!(receiver.join().unwrap().is_err());
    assert!(!recv_dir.join("kaputt.txt").exists());
}
