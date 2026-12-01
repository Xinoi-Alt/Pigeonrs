use pigeonrs_discovery::{
    Announce, DISCOVERY_PORT, announce_loop, bind_listener, receive_announce,
};
use std::env;

const TCP_PORT: u16 = pigeonrs_protocol::TCP_PORT;
fn main() -> pigeonrs_discovery::Result<()> {
    let args: Vec<String> = env::args().collect();

    if args.len() == 2 && args[1] == "listen" {
        let socket = bind_listener(DISCOVERY_PORT)?;
        println!("listen to port {DISCOVERY_PORT} ...");
        loop {
            let (announce, sender) = receive_announce(&socket)?;
            println!(
                "Gefunden: {} auf {}:{}",
                announce.device_name,
                sender.ip(),
                announce.tcp_port
            );
        }
    } else if args.len() == 3 && args[1] == "announce" {
        let announce = Announce {
            device_name: args[2].clone(),
            tcp_port: TCP_PORT,
        };
        println!("Rufe alle 2 Sekunden als \"{}\"", announce.device_name);
        announce_loop(&announce, DISCOVERY_PORT)
    } else {
        println!("Benutzung:");
        println!("  cargo run -p pigeonrs-discovery --example broadcast -- listen");
        println!("  cargo run -p pigeonrs-discovery --example broadcast -- announce <gerätename>");
        Ok(())
    }
}
