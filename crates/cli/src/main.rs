mod subcommands;

use clap::{Args, Parser, Subcommand};
use pigeonrs_protocol::TCP_PORT;
use std::net::IpAddr;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "pigeonrs", version = "0.1", about = "Send files locally", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Send(SendArgs),
    Receive(ReceiveArgs),
    Peers,
    Doctor,
}

#[derive(Args, Debug, PartialEq)]
// Without this it shows Peer first in the Usage help
#[command(override_usage = "pigeonrs send <FILE> <PEER|--ip <IP>> [OPTIONS]")]
struct SendArgs {
    file: PathBuf,

    // flatten, so target is treated as a "Container of Arguments"
    #[command(flatten)]
    target: Target,

    #[arg(short, long, default_value_t = TCP_PORT)]
    port: u16,
}

#[derive(Args, Debug, PartialEq)]
struct ReceiveArgs {
    /// Ordner, in den empfangene Dateien geschrieben werden
    #[arg(short, long, default_value = ".")]
    dir: PathBuf,

    #[arg(short, long, default_value_t = TCP_PORT)]
    port: u16,
}
// If peer name is not found, an ip adress can be provided with --ip
#[derive(Args, Clone, Debug, PartialEq)]
#[group(required = true, multiple = false)]
struct Target {
    peer: Option<String>,

    #[arg(long)]
    ip: Option<IpAddr>,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    match &cli.command {
        Commands::Send(args) => subcommands::send::send(args),
        Commands::Receive(args) => subcommands::receive::receive(args),
        Commands::Peers => subcommands::peers::list(),
        Commands::Doctor => subcommands::doctor::run(),
    }
}

// Testing
#[cfg(test)]
mod test_cli;

#[cfg(test)]
mod test_transfer;
