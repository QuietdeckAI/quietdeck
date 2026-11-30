//! quietdeck-node: the daemon on each machine that runs agent sessions. It connects out to the deck, watches the orchestrator (herdr),
//! delivers messages to sessions, and hands session tokens to the CLI over its local socket.

use clap::{Parser, Subcommand};
use quietdeck_node::config::{self, NodeConfig};
use quietdeck_node::{RunOptions, service};

#[derive(Parser)]
#[command(name = "quietdeck-node", version, about = "Quietdeck's node daemon")]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Run the daemon (the default).
    Run,
    /// Run the node as a service: a launchd agent on macOS, a systemd user service on Linux. Run it again after
    /// moving the binary or changing PATH.
    Install {
        /// Write the service file without starting it.
        #[arg(long)]
        no_start: bool,
    },
    /// Stop the service and remove its file.
    Uninstall,
    /// Run as a Fleetlayer plugin (started by Fleetlayer's node, on stdio): this node's messages then go out through
    /// Fleetlayer as `plugin:<name>@<node>`. Configure it in Fleetlayer's node.yaml with `grants: [message.send]`.
    FleetlayerPlugin,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_ansi(std::io::IsTerminal::is_terminal(&std::io::stderr()))
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,rmcp=warn".into()),
        )
        .init();
    match Cli::parse().command.unwrap_or(Command::Run) {
        Command::Run => quietdeck_node::run(NodeConfig::load(&config::config_path())?, RunOptions::default()).await,
        Command::Install { no_start } => service::install(&config::home(), !no_start),
        Command::Uninstall => service::uninstall(&config::home()),
        Command::FleetlayerPlugin => quietdeck_node::fleetlayer::run_plugin().await,
    }
}
