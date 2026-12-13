use std::io;
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::thread;

pub struct TestProxy {
    pub addr: SocketAddr,
}

/// Verbinded sich zum Sender und Empfänger und leitet Nachrichten weiter.
/// Nach n Bytes beendet er die Verbindung
/// Kann später genutzt werden, um Resume zu .part zu testen
impl TestProxy {
    // starte die Proxy für den Test
    pub fn start(rec_addr: SocketAddr, cut_after: Vec<Option<u64>>) -> io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?;

        thread::spawn(move || -> io::Result<()> {
            for limit in cut_after {
                let (sender, _) = listener.accept()?;
                handle_connection(sender, rec_addr, limit)?;
            }
            Ok(())
        });
        Ok(Self { addr })
    }
}

fn handle_connection(
    sender: TcpStream,
    rec_addr: SocketAddr,
    limit: Option<u64>,
) -> io::Result<()> {
    let receiver = TcpStream::connect(rec_addr)?;

    let mut sender_read = sender;
    let mut sender_write = sender_read.try_clone()?;

    let mut receiver_write = receiver;
    let mut receiver_read = receiver_write.try_clone()?;

    // Thread für Verbindung: Empfänger -> Sender (kein Limit)
    let rts = thread::spawn(move || {
        // kopiert alles Messages vom Empfänger zum Sender
        let _ = io::copy(&mut receiver_read, &mut sender_write);
    });

    // Thread für Verbindung (aktueller): Sender -> Empfänger (hat Limit und bricht daher nach 'limit' ab)
    let _ = copy_limited(&mut sender_read, &mut receiver_write, limit);

    // Cleanup
    let _ = sender_read.shutdown(Shutdown::Both);
    let _ = receiver_write.shutdown(Shutdown::Both);
    // warten bis Thread B fertig
    let _ = rts.join();
    Ok(())
}

fn copy_limited(
    reader: &mut impl Read,
    writer: &mut impl Write,
    limit: Option<u64>,
) -> io::Result<u64> {
    match limit {
        // take gibt eine Instanz von Read zurück die nach n EOF hat
        Some(n) => io::copy(&mut reader.take(n), writer),
        None => io::copy(reader, writer),
    }
}

#[test]
fn proxy_limit_test() {
    let rec = TcpListener::bind("127.0.0.1:0").unwrap();
    let rec_addr = rec.local_addr().unwrap();
    let t = thread::spawn(move || {
        let (mut s, _) = rec.accept().unwrap();
        let mut got = Vec::new();
        s.read_to_end(&mut got).unwrap(); // endet, wenn der Proxy kappt
        got
    });

    let proxy = TestProxy::start(rec_addr, vec![Some(300)]).unwrap();

    // Sender schickt 1000 Bytes, Fehler beim Schreiben sind egal
    let mut sender = TcpStream::connect(proxy.addr).unwrap();
    let _ = sender.write_all(&[7u8; 1000]);

    let got = t.join().unwrap();
    assert_eq!(got.len(), 300);
}
