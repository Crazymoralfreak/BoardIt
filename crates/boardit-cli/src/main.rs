//! `boardit` — command-line front end to the same crates the desktop app uses.
//! Every feature gets a subcommand here first, so it can be debugged and tested without the UI.

use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "boardit",
    version,
    about = "Find and control Raspberry Pi boards on your network"
)]
struct Cli {
    /// Log at debug level (overridden by RUST_LOG).
    #[arg(short, long, global = true)]
    verbose: bool,

    /// Machine-readable JSON output.
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Show version and where BoardIt keeps its data and logs.
    Info,
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    let level = if cli.verbose { "debug" } else { "warn" };
    let _log = boardit_core::logging::init("boardit-cli", None, level);

    match cli.command {
        Command::Info => info(cli.json),
    }
}

fn info(json: bool) -> Result<()> {
    let version = env!("CARGO_PKG_VERSION");
    let data = boardit_core::paths::data_dir();
    let logs = boardit_core::paths::log_dir();
    if json {
        let v = serde_json::json!({ "version": version, "data_dir": data, "log_dir": logs });
        println!("{}", serde_json::to_string_pretty(&v)?);
    } else {
        let show = |p: Option<std::path::PathBuf>| {
            p.map(|p| p.display().to_string())
                .unwrap_or_else(|| "<unknown>".into())
        };
        println!("boardit {version}");
        println!("data: {}", show(data));
        println!("logs: {}", show(logs));
    }
    Ok(())
}
