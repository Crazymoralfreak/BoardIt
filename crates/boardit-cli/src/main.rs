//! `boardit` — command-line front end to the same crates the desktop app uses.
//! Every feature gets a subcommand here first, so it can be debugged and tested without the UI.

mod commands;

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
    /// Serve MCP on stdin/stdout for AI agents (permissions: BoardIt → Settings → Agents).
    Mcp,
    /// Find boards on the local network.
    Scan {
        /// How long to listen.
        #[arg(short, long, default_value_t = 6)]
        seconds: u64,
        /// Show every SSH-capable host, not only Raspberry Pi.
        #[arg(long)]
        all: bool,
        /// Skip the TCP sweep of the subnet (mDNS + ARP table only).
        #[arg(long)]
        no_sweep: bool,
    },
    /// Resolve a `.local` name with BoardIt's own mDNS client.
    Resolve { name: String },
    /// Diagnose why a board is not reachable ("I can't see my board").
    Diag {
        target: String,
        /// Mask IP and MAC addresses in the report.
        #[arg(long)]
        hide_addresses: bool,
    },
    /// New-board preparation (cold start): images, cards, first-boot config.
    #[command(subcommand)]
    Provision(commands::ProvisionCmd),
    /// Saved profiles.
    #[command(subcommand)]
    Profiles(commands::ProfilesCmd),
    /// Run a command on a board: `boardit exec garden-pi -- uname -a`.
    Exec {
        /// Profile name, ssh alias or [user@]host[:port].
        target: String,
        #[arg(trailing_var_arg = true, required = true)]
        command: Vec<String>,
    },
    /// Run a board action (recipe) by id: `boardit recipe garden-pi services.list`.
    /// Actions that change the board need `--yes`; streaming ones stop after `--seconds`.
    Recipe {
        target: String,
        /// Recipe id; `list` shows them all.
        id: String,
        /// Parameters as JSON: `{"unit":"ssh"}`.
        #[arg(long, default_value = "{}")]
        params: String,
        #[arg(long)]
        yes: bool,
        #[arg(long, default_value_t = 5)]
        seconds: u64,
        /// Print the script with the parameters filled in instead of running it.
        #[arg(long)]
        print: bool,
    },
    /// Live telemetry of a board (temperature, throttling, CPU, memory, disk, Wi-Fi).
    Telemetry { target: String },
    /// Files over SFTP.
    #[command(subcommand)]
    Files(commands::FilesCmd),
    /// Check remote desktop: start wayvnc on the board, read the RFB greeting, stop.
    DesktopCheck { target: String },
    /// Open a PTY shell, type `input`, print what the board answers (smoke test for the terminal).
    ShellCheck {
        target: String,
        #[arg(default_value = "echo boardit-pty-ok; tty; exit")]
        input: String,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let level = if cli.verbose { "debug" } else { "warn" };
    let _log = boardit_core::logging::init("boardit-cli", None, level);
    let ctx = commands::Ctx::load()?;

    if let Command::Mcp = cli.command {
        return boardit_mcp::serve_stdio(ctx.data_dir.clone())
            .await
            .map_err(|e| anyhow::anyhow!("{e}"));
    }
    match cli.command {
        Command::Mcp => unreachable!("handled above"),
        Command::Info => commands::info(&ctx, cli.json),
        Command::Scan {
            seconds,
            all,
            no_sweep,
        } => commands::scan(seconds, all, no_sweep, cli.json).await,
        Command::Resolve { name } => commands::resolve(&name).await,
        Command::Diag {
            target,
            hide_addresses,
        } => commands::diag(&ctx, &target, hide_addresses, cli.json).await,
        Command::Provision(cmd) => commands::provision(&ctx, cmd, cli.json).await,
        Command::Profiles(cmd) => commands::profiles(ctx, cmd, cli.json),
        Command::Exec { target, command } => {
            commands::exec(&ctx, &target, &command.join(" ")).await
        }
        Command::Recipe {
            target,
            id,
            params,
            yes,
            seconds,
            print,
        } => {
            if print {
                commands::recipe_print(&id, &params)
            } else {
                commands::recipe(&ctx, &target, &id, &params, yes, seconds).await
            }
        }
        Command::Telemetry { target } => commands::telemetry(&ctx, &target, cli.json).await,
        Command::Files(cmd) => commands::files(&ctx, cmd, cli.json).await,
        Command::DesktopCheck { target } => commands::desktop_check(&ctx, &target).await,
        Command::ShellCheck { target, input } => commands::shell_check(&ctx, &target, &input).await,
    }
}
