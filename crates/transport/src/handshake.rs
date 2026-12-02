use std::io::{Read, Write};

use pigeonrs_protocol::{ErrorCode, Message, PROTOCOL_VERSION};

use crate::{Result, TransportError, read_message, write_message};

///Hello aus sicht des senders -> schickt zuerst das eigene hello und wartet dann
/// auf das Hello des Empfängers. gibt gerätenamen der gegenseite zurück
pub fn hello_as_sender(stream: &mut (impl Read + Write), device_name: &str) -> Result<String> {
    send_hello(stream, device_name)?;
    receive_hello(stream)
}
///gleich wie hello_as_sender
pub fn hello_as_receiver(stream: &mut (impl Read + Write), device_name: &str) -> Result<String> {
    let peer_name = receive_hello(stream)?;
    send_hello(stream, device_name)?;
    Ok(peer_name)
}

///schickt ein hello mit eigenen protokollversion und dem eigenen gerätenamen.
fn send_hello(stream: &mut impl Write, device_name: &str) -> Result<()> {
    let hello = Message::Hello {
        version: PROTOCOL_VERSION,
        device_name: device_name.to_string(),
    };
    write_message(stream, &hello)
}

///liest hello und prüft version
///bei falscher version oder unerwarteter Nachricht wird ein Error an die
/// gegenseite geschickt und ein Fehler zurückgegeben
fn receive_hello(stream: &mut (impl Read + Write)) -> Result<String> {
    match read_message(stream)? {
        Message::Hello {
            version,
            device_name,
        } => {
            if version != PROTOCOL_VERSION {
                send_error(
                    stream,
                    ErrorCode::VersionMismatch,
                    format!("expected version {PROTOCOL_VERSION}, found {version}"),
                );
                return Err(TransportError::VersionMismatch {
                    expected: PROTOCOL_VERSION,
                    found: version,
                });
            }
            Ok(device_name)
        }
        Message::Error { code, message } => Err(TransportError::PeerError { code, message }),
        _ => {
            send_error(
                stream,
                ErrorCode::InvalidMessage,
                "expected Hello".to_string(),
            );
            Err(TransportError::UnexpectedMessage)
        }
    }
}

///schickt error nachricht. selbst wenn es nicht klappt die verbindung ist sowieso kaputt, fehler wird an aufrufer zurückgegeben
fn send_error(stream: &mut impl Write, code: ErrorCode, message: String) {
    let _ = write_message(stream, &Message::Error { code, message });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{TcpListener, TcpStream};
    use std::thread;

    fn connect_with<F, T>(receiver: F) -> (TcpStream, thread::JoinHandle<T>)
    where
        F: FnOnce(TcpStream) -> T + Send + 'static,
        T: Send + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            receiver(stream)
        });
        (TcpStream::connect(addr).unwrap(), handle)
    }

    #[test]
    fn hello_with_same_version_exchanges_names() {
        let (mut stream, receiver) =
            connect_with(|mut stream| hello_as_receiver(&mut stream, "Empfänger PC").unwrap());

        let peer = hello_as_sender(&mut stream, "Senderr PC").unwrap();

        assert_eq!(peer, "Empfänger PC");
        assert_eq!(receiver.join().unwrap(), "Senderr PC");
    }

    #[test]
    fn wrong_version_is_rejected_with_error_message() {
        let (mut stream, receiver) =
            connect_with(|mut stream| hello_as_receiver(&mut stream, "Empfänger PC"));

        // sender mit einer zu neuen Version
        let hello = Message::Hello {
            version: PROTOCOL_VERSION + 1,
            device_name: "Senderr PC".to_string(),
        };
        write_message(&mut stream, &hello).unwrap();

        // empfänger antwortet mit Error
        let answer = read_message(&mut stream).unwrap();
        assert!(matches!(
            answer,
            Message::Error {
                code: ErrorCode::VersionMismatch,
                ..
            }
        ));
        //  meldet dann   den Fehler an seinen Aufrufer
        assert!(matches!(
            receiver.join().unwrap(),
            Err(TransportError::VersionMismatch { .. })
        ));
    }

    #[test]
    fn other_message_instead_of_hello_is_rejected() {
        let (mut stream, receiver) =
            connect_with(|mut stream| hello_as_receiver(&mut stream, "Empfänger PC"));

        write_message(&mut stream, &Message::Ping).unwrap();

        let answer = read_message(&mut stream).unwrap();
        assert!(matches!(
            answer,
            Message::Error {
                code: ErrorCode::InvalidMessage,
                ..
            }
        ));
        assert!(matches!(
            receiver.join().unwrap(),
            Err(TransportError::UnexpectedMessage)
        ));
    }
}
