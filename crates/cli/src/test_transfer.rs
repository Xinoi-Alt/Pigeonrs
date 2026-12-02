use crate::subcommands::receive::receive_file;
use crate::subcommands::send::send_file;
use std::fs;
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::thread;

/// jeder test kriegt seinen eigenen leeren ordner im temp-verzeichnis
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pigeonrs_test_{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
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

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let target = recv_dir.clone();
    let receiver = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        receive_file(&mut stream, &target, "Empfänger PC")
    });

    let mut stream = TcpStream::connect(addr).unwrap();
    let sent = send_file(&mut stream, &source, "Sender PC");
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
        let (mut stream, _) = listener.accept().unwrap();
        receive_file(&mut stream, &target, "Empfänger PC")
    });

    let mut stream = TcpStream::connect(addr).unwrap();
    let sent = send_file(&mut stream, &source, "Sender PC");

    assert!(sent.unwrap_err().to_string().contains("FileExists"));
    assert!(receiver.join().unwrap().is_err());
    // die alte datei muss unverändert bleiben
    assert_eq!(fs::read(recv_dir.join("da.txt")).unwrap(), b"alt");
}
