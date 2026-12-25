mod agy;
mod cc;
mod gui;
mod json_api;
mod pb;
mod platform;
mod sync;

use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(
    name = "session-slim",
    version,
    about = "Clean, prune, and rescue Claude Code (.jsonl) and Antigravity (.db) sessions"
)]
struct Cli {
    #[command(subcommand)]
    command: TopCmd,
}

#[derive(Subcommand, Debug)]
enum TopCmd {
    /// Launch the native desktop GUI (no WebView)
    Gui,
    /// Internal JSON RPC bridge used by the native macOS SwiftUI frontend
    Json {
        /// Action name (e.g. cc-sessions, agy-sessions)
        action: String,
    },
    /// Watch linked CC <-> AGY session pairs and live-sync new clean messages
    Watch {
        /// Poll interval in milliseconds
        #[arg(long, default_value_t = 1500)]
        interval_ms: u64,
    },
    /// Manage and clean Claude Code (.jsonl) sessions
    Cc {
        #[command(subcommand)]
        cmd: cc::CcCmd,
    },
    /// Inspect, rollback, and prune Antigravity (.db) sessions
    Agy {
        #[command(subcommand)]
        cmd: agy::AgyCmd,
    },
}

#[derive(Parser, Debug)]
#[command(name = "cc-slim", version, about = "Claude Code session cleaner")]
struct CcOnlyCli {
    #[command(subcommand)]
    cmd: cc::CcCmd,
}

#[derive(Parser, Debug)]
#[command(name = "agy-slim", version, about = "Antigravity session cleaner")]
struct AgyOnlyCli {
    #[command(subcommand)]
    cmd: agy::AgyCmd,
}

fn main() -> Result<()> {
    let bin_name = std::env::args()
        .next()
        .and_then(|s| {
            std::path::Path::new(&s)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
        })
        .unwrap_or_default();

    if bin_name == "cc-slim" {
        let cli = CcOnlyCli::parse();
        return cc::run(cli.cmd);
    }
    if bin_name == "agy-slim" {
        let cli = AgyOnlyCli::parse();
        return agy::run(cli.cmd);
    }

    let cli = Cli::parse();
    match cli.command {
        TopCmd::Gui => gui::launch(),
        TopCmd::Json { action } => json_api::run(&action),
        TopCmd::Watch { interval_ms } => sync::watch_links(interval_ms),
        TopCmd::Cc { cmd } => cc::run(cmd),
        TopCmd::Agy { cmd } => agy::run(cmd),
    }
}
