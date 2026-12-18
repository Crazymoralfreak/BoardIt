use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use boardit_core::profiles::ProfileStore;
use boardit_ssh::{Auth, HostKeyPolicy, Session, ShellEvent, Target};
use clap::Subcommand;

/// What every command needs: data dir, saved profiles, host-key policy, BoardIt's own key.
pub struct Ctx {
    pub data_dir: PathBuf,
    pub store: ProfileStore,
    pub policy: HostKeyPolicy,
    pub own_key: PathBuf,
}

impl Ctx {
    pub fn load() -> Result<Self> {
        let data_dir = boardit_core::paths::data_dir().context("no home directory")?;
        let store = ProfileStore::load(&data_dir)?;
        let policy = HostKeyPolicy::standard(&data_dir, true);
        let own_key = boardit_ssh::keygen::key_path(&data_dir);
        Ok(Self {
            data_dir,
            store,
            policy,
            own_key,
        })
    }

    pub fn target(&self, input: &str) -> Target {
        boardit_ssh::profiles::target_for_input(&self.store, input)
    }

    pub async fn connect(&self, input: &str) -> Result<Session> {
        let mut t = self.target(input);
        if t.addrs.is_empty() && t.host.ends_with(".local") {
            let started = std::time::Instant::now();
            t.addrs = boardit_discovery::resolve_local_once(&t.host, Duration::from_secs(3)).await;
            tracing::debug!(addrs = ?t.addrs, took = ?started.elapsed(), "mdns resolve");
        }
        tracing::debug!(?t, "connecting");
        let s = Session::connect(
            &t,
            Auth::Keys,
            &self.policy,
            std::slice::from_ref(&self.own_key),
        )
        .await
        .with_context(|| format!("{}@{}:{}", t.user, t.host, t.port))?;
        Ok(s)
    }
}

pub fn info(ctx: &Ctx, json: bool) -> Result<()> {
    let version = env!("CARGO_PKG_VERSION");
    let logs = boardit_core::paths::log_dir();
    if json {
        let v =
            serde_json::json!({ "version": version, "data_dir": ctx.data_dir, "log_dir": logs });
        println!("{}", serde_json::to_string_pretty(&v)?);
    } else {
        println!("boardit {version}");
        println!("data: {}", ctx.data_dir.display());
        if let Some(l) = logs {
            println!("logs: {}", l.display());
        }
    }
    Ok(())
}

#[derive(Subcommand)]
pub enum ProfilesCmd {
    /// List saved profiles.
    List,
    /// Add Host aliases from ~/.ssh/config as profiles.
    Import,
}

pub fn profiles(mut ctx: Ctx, cmd: ProfilesCmd, json: bool) -> Result<()> {
    match cmd {
        ProfilesCmd::Import => {
            let n = boardit_ssh::profiles::import_ssh_config(&mut ctx.store);
            ctx.store.save()?;
            println!("imported {n} profile(s) from ~/.ssh/config");
        }
        ProfilesCmd::List => {
            if json {
                println!("{}", serde_json::to_string_pretty(&ctx.store.profiles)?);
            } else {
                for p in &ctx.store.profiles {
                    println!(
                        "{:<20} {}@{}:{}  ({:?})",
                        p.name, p.user, p.host, p.port, p.source
                    );
                }
            }
        }
    }
    Ok(())
}

pub async fn exec(ctx: &Ctx, target: &str, command: &str) -> Result<()> {
    let s = ctx.connect(target).await?;
    let out = s.exec(command).await?;
    print!("{}", out.stdout);
    eprint!("{}", out.stderr);
    s.close().await;
    match out.exit_status {
        Some(0) => Ok(()),
        Some(code) => std::process::exit(code as i32),
        None => bail!("command ended without exit status"),
    }
}

/// The script of a recipe with its parameters filled in (for checking it by hand).
pub fn recipe_print(id: &str, params: &str) -> Result<()> {
    let r = find_recipe(id)?;
    let params: serde_json::Map<String, serde_json::Value> = serde_json::from_str(params)?;
    let script = boardit_recipes::render(r, &params).map_err(|e| anyhow::anyhow!(e))?;
    println!("{script}");
    Ok(())
}

pub async fn recipe(
    ctx: &Ctx,
    target: &str,
    id: &str,
    params: &str,
    yes: bool,
    seconds: u64,
) -> Result<()> {
    use boardit_recipes::{RECIPES, Risk};
    if id == "list" {
        for r in RECIPES {
            let params: Vec<_> = r.params.iter().map(|p| p.name).collect();
            println!(
                "{:<22} {:<7?} sudo={:<5} stream={:<5} {}",
                r.id,
                r.risk,
                r.sudo,
                r.stream,
                params.join(",")
            );
        }
        return Ok(());
    }
    let r = find_recipe(id)?;
    if r.risk != Risk::Read && !yes {
        bail!("{id} changes the board ({:?}); add --yes", r.risk);
    }
    let params: serde_json::Map<String, serde_json::Value> = serde_json::from_str(params)?;
    let s = ctx.connect(target).await?;
    if r.stream {
        let (mut reader, writer) = boardit_recipes::start_stream(&s, r, &params, None)
            .await
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let until = tokio::time::Instant::now() + Duration::from_secs(seconds);
        let mut bytes = 0usize;
        loop {
            match tokio::time::timeout_at(until, reader.next()).await {
                Ok(boardit_ssh::StreamEvent::Stdout(b)) => {
                    bytes += b.len();
                    if r.id != "camera.mjpeg" && !r.id.starts_with("backup.") {
                        print!("{}", String::from_utf8_lossy(&b));
                    }
                }
                Ok(boardit_ssh::StreamEvent::Stderr(b)) => {
                    eprint!("{}", String::from_utf8_lossy(&b))
                }
                Ok(boardit_ssh::StreamEvent::Exit(code)) => {
                    eprintln!("--- exited: {code:?}");
                    break;
                }
                Err(_) => {
                    eprintln!("--- stopped after {seconds} s");
                    break;
                }
            }
        }
        writer.close().await;
        eprintln!("--- {bytes} bytes");
    } else {
        let started = std::time::Instant::now();
        let out = boardit_recipes::run_once(&s, r, &params, None).await;
        match out {
            Ok(o) => {
                println!("{}", serde_json::to_string_pretty(&o.value)?);
                eprintln!("--- ok in {} ms", started.elapsed().as_millis());
            }
            Err(e) => {
                s.close().await;
                bail!("{e}");
            }
        }
    }
    s.close().await;
    Ok(())
}

pub async fn shell_check(ctx: &Ctx, target: &str, input: &str) -> Result<()> {
    let s = ctx.connect(target).await?;
    let (mut reader, writer) = s.open_shell(100, 30, None).await?.split();
    writer.write(format!("{input}\n").as_bytes()).await?;
    let mut out = Vec::new();
    let status = loop {
        match tokio::time::timeout(Duration::from_secs(10), reader.next()).await {
            Ok(ShellEvent::Output(b)) => out.extend(b),
            Ok(ShellEvent::Exit(code)) => break code,
            Err(_) => bail!("shell did not exit in 10 s"),
        }
    };
    println!("{}", String::from_utf8_lossy(&out));
    println!("--- shell exited: {status:?}");
    s.close().await;
    Ok(())
}

pub async fn scan(seconds: u64, all: bool, no_sweep: bool, json: bool) -> Result<()> {
    use boardit_discovery::{Discovery, Event};
    let started = std::time::Instant::now();
    let config = boardit_discovery::Config {
        sweep: !no_sweep,
        boards_only: !all,
        ..Default::default()
    };
    let (discovery, mut rx) = Discovery::start(config);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(seconds);
    let mut devices: Vec<(boardit_core::Device, Duration)> = Vec::new();
    let mut scan_done = None;
    while let Ok(Some(ev)) = tokio::time::timeout_at(deadline, rx.recv()).await {
        match ev {
            Event::Upsert(d) => match devices.iter_mut().find(|(x, _)| x.id == d.id) {
                Some((slot, _)) => *slot = d,
                None => devices.push((d, started.elapsed())),
            },
            Event::Lost(id) => devices.retain(|(x, _)| x.id != id),
            Event::ScanDone => {
                scan_done.get_or_insert(started.elapsed());
            }
        }
    }
    drop(discovery);
    if json {
        let list: Vec<_> = devices.iter().map(|(d, _)| d).collect();
        println!("{}", serde_json::to_string_pretty(&list)?);
        return Ok(());
    }
    if devices.is_empty() {
        println!("no boards found in {seconds} s (try `boardit diag`)");
    }
    for (d, first) in &devices {
        println!(
            "{:<18} {:<16} {:<18} ssh={:<10} first seen {:>5} ms via {:?}{}",
            d.display_name(),
            d.addresses
                .first()
                .map(|a| a.to_string())
                .unwrap_or_default(),
            d.mac.map(|m| m.to_string()).unwrap_or_default(),
            format!("{:?}", d.ssh),
            first.as_millis(),
            d.sources,
            d.ssh_banner
                .as_deref()
                .map(|b| format!("  [{b}]"))
                .unwrap_or_default(),
        );
    }
    if let Some(t) = scan_done {
        println!("first full pass finished in {} ms", t.as_millis());
    }
    Ok(())
}

pub async fn resolve(name: &str) -> Result<()> {
    let started = std::time::Instant::now();
    let ips = boardit_discovery::resolve_local_once(name, Duration::from_secs(3)).await;
    println!("{name}: {ips:?} in {} ms", started.elapsed().as_millis());
    Ok(())
}

pub async fn telemetry(ctx: &Ctx, target: &str, json: bool) -> Result<()> {
    let s = ctx.connect(target).await?;
    let started = std::time::Instant::now();
    let out = s.exec(boardit_telemetry::SCRIPT).await?;
    let t = boardit_telemetry::parse(&out.stdout);
    let took = started.elapsed();
    s.close().await;
    if json {
        println!("{}", serde_json::to_string_pretty(&t)?);
        return Ok(());
    }
    let opt = |v: Option<String>| v.unwrap_or_else(|| "?".into());
    println!("model     {}", opt(t.model));
    println!("os        {} ({})", opt(t.os), opt(t.kernel));
    println!(
        "uptime    {}",
        opt(t.uptime_s.map(|u| format!("{:.1} h", u / 3600.0)))
    );
    println!("temp      {}", opt(t.temp_c.map(|c| format!("{c:.1} °C"))));
    println!(
        "throttled {}",
        opt(t.throttled.map(|th| format!(
            "0x{:x}{}",
            th.raw,
            if th.has_problem() { " (problem!)" } else { "" }
        )))
    );
    println!(
        "cpu       {} @ {} MHz, {} cores",
        opt(t.cpu_usage_pct.map(|p| format!("{p:.0}%"))),
        opt(t.cpu_freq_mhz.map(|f| f.to_string())),
        opt(t.cpu_count.map(|n| n.to_string()))
    );
    println!(
        "memory    {} / {} MB free",
        opt(t.mem_available_kb.map(|k| (k / 1024).to_string())),
        opt(t.mem_total_kb.map(|k| (k / 1024).to_string()))
    );
    println!(
        "disk /    {} / {} GB used",
        opt(t
            .disk_used_kb
            .map(|k| format!("{:.1}", k as f64 / 1048576.0))),
        opt(t
            .disk_total_kb
            .map(|k| format!("{:.1}", k as f64 / 1048576.0)))
    );
    println!(
        "wifi      {} dBm on {}",
        opt(t.wifi_signal_dbm.map(|d| d.to_string())),
        opt(t.wifi_connection)
    );
    println!("fan       {} rpm", opt(t.fan_rpm.map(|f| f.to_string())));
    println!("(collected in {} ms)", took.as_millis());
    Ok(())
}

#[derive(Subcommand)]
pub enum FilesCmd {
    /// List a remote directory (default: home).
    Ls {
        target: String,
        path: Option<String>,
    },
    /// Download a remote file.
    Get {
        target: String,
        remote: String,
        local: PathBuf,
    },
    /// Upload a local file.
    Put {
        target: String,
        local: PathBuf,
        remote: String,
    },
    /// Remove a remote file or empty directory.
    Rm { target: String, remote: String },
}

pub async fn files(ctx: &Ctx, cmd: FilesCmd, json: bool) -> Result<()> {
    use boardit_ssh::files;
    let target = match &cmd {
        FilesCmd::Ls { target, .. }
        | FilesCmd::Get { target, .. }
        | FilesCmd::Put { target, .. }
        | FilesCmd::Rm { target, .. } => target.clone(),
    };
    let s = ctx.connect(&target).await?;
    let sftp = s.sftp().await?;
    let started = std::time::Instant::now();
    match cmd {
        FilesCmd::Ls { path, .. } => {
            let dir = match path {
                Some(p) => p,
                None => files::home(&sftp).await?,
            };
            let list = files::list(&sftp, &dir).await?;
            if json {
                println!("{}", serde_json::to_string_pretty(&list)?);
            } else {
                println!("{dir}:");
                for e in list {
                    println!(
                        "{} {:>10} {}{}",
                        if e.is_dir { "d" } else { "-" },
                        e.size,
                        e.name,
                        if e.is_dir { "/" } else { "" }
                    );
                }
            }
        }
        FilesCmd::Get { remote, local, .. } => {
            let n = files::download(&sftp, &remote, &local, |_, _| {}).await?;
            println!(
                "downloaded {n} bytes in {} ms",
                started.elapsed().as_millis()
            );
        }
        FilesCmd::Put { local, remote, .. } => {
            let n = files::upload(&sftp, &local, &remote, |_, _| {}).await?;
            println!("uploaded {n} bytes in {} ms", started.elapsed().as_millis());
        }
        FilesCmd::Rm { remote, .. } => {
            files::remove(&sftp, &remote).await?;
            println!("removed {remote}");
        }
    }
    s.close().await;
    Ok(())
}

pub async fn diag(ctx: &Ctx, target: &str, hide_addresses: bool, json: bool) -> Result<()> {
    let started = std::time::Instant::now();
    let opts = boardit_diag::GatherOptions {
        target: ctx.target(target),
        policy: ctx.policy.clone(),
        extra_keys: vec![ctx.own_key.clone()],
        try_auth: true,
    };
    let report = boardit_diag::run(target, opts).await;
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        print!("{}", boardit_diag::render_text(&report, hide_addresses));
        println!("({} ms)", started.elapsed().as_millis());
    }
    Ok(())
}

#[derive(Subcommand)]
pub enum ProvisionCmd {
    /// Raspberry Pi OS images for a board (from the Imager catalog).
    Images {
        #[arg(long, default_value = "pi5-64bit")]
        device: String,
    },
    /// Removable disks and whether BoardIt would write to them. Read-only.
    Disks,
    /// Mounted Raspberry Pi boot partitions.
    Bootfs,
    /// Print the first-boot files for the given settings (secrets are hashed).
    Render {
        #[arg(long, value_enum, default_value = "cloud-init")]
        format: RenderFormat,
        #[arg(long)]
        hostname: String,
        #[arg(long)]
        user: String,
        #[arg(long)]
        ssid: Option<String>,
        /// Wi-Fi passphrase; read from BOARDIT_WIFI_PASSWORD to keep it out of shell history.
        #[arg(long, env = "BOARDIT_WIFI_PASSWORD", hide_env_values = true)]
        wifi_password: Option<String>,
        #[arg(long, default_value = "RU")]
        country: String,
        /// Write into this boot partition instead of printing.
        #[arg(long)]
        write_to: Option<PathBuf>,
    },
}

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum RenderFormat {
    CloudInit,
    CustomToml,
}

pub async fn provision(ctx: &Ctx, cmd: ProvisionCmd, json: bool) -> Result<()> {
    use boardit_provision::{bootfs, disks, firstboot, images};
    match cmd {
        ProvisionCmd::Images { device } => {
            let list = images::fetch_catalog().await?;
            let mine = images::for_device(&list, &device);
            if json {
                println!("{}", serde_json::to_string_pretty(&mine)?);
            } else {
                for i in mine {
                    println!(
                        "{:<45} {}  {:>5} MB  {:?}",
                        i.name,
                        i.release_date,
                        i.download_size >> 20,
                        i.format.unwrap_or(boardit_provision::Format::CloudInit)
                    );
                }
            }
        }
        ProvisionCmd::Disks => {
            let list = disks::list().await?;
            if json {
                println!("{}", serde_json::to_string_pretty(&list)?);
            } else {
                for d in list {
                    let verdict = d
                        .refusal()
                        .map(|r| format!("no: {r}"))
                        .unwrap_or_else(|| "yes".into());
                    println!(
                        "{:<22} {:<28} {:>7.1} GB  {:<5} {:?}  writable: {verdict}",
                        d.device,
                        d.name,
                        d.size as f64 / 1e9,
                        d.bus,
                        d.mounts
                    );
                }
            }
        }
        ProvisionCmd::Bootfs => {
            for b in bootfs::find_mounted() {
                println!(
                    "{}  {:?}  configured: {}",
                    b.path.display(),
                    b.format,
                    b.configured
                );
            }
        }
        ProvisionCmd::Render {
            format,
            hostname,
            user,
            ssid,
            wifi_password,
            country,
            write_to,
        } => {
            let key = boardit_ssh::keygen::ensure_key(&ctx.data_dir, "boardit")?;
            let settings = boardit_provision::BoardSettings {
                hostname,
                username: user,
                password: None,
                ssh_keys: vec![key],
                ssh_password_auth: false,
                wifi: ssid.map(|ssid| boardit_provision::Wifi {
                    ssid,
                    password: wifi_password.unwrap_or_default(),
                    hidden: false,
                    country,
                }),
                timezone: None,
                keymap: None,
                usb_gadget: false,
            };
            if let Some(dir) = write_to {
                let fs = boardit_provision::configure_bootfs(&dir, &settings)?;
                println!("wrote {:?} config to {}", fs.format, dir.display());
                return Ok(());
            }
            settings.validate()?;
            let f = match format {
                RenderFormat::CloudInit => boardit_provision::Format::CloudInit,
                RenderFormat::CustomToml => boardit_provision::Format::CustomToml,
            };
            for file in firstboot::render(f, &settings) {
                println!("===== {}\n{}", file.name, file.contents);
            }
        }
    }
    Ok(())
}

pub async fn desktop_check(ctx: &Ctx, target: &str) -> Result<()> {
    use boardit_ssh::desktop::{DesktopOptions, StartError};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let s = ctx.connect(target).await?;
    let started = std::time::Instant::now();
    let desk = match s.start_desktop(&DesktopOptions::default()).await {
        Ok(d) => d,
        Err(StartError::Ssh(e)) => return Err(e.into()),
        Err(StartError::Desktop(e)) => anyhow::bail!("{}", e.message()),
    };
    println!(
        "wayvnc ready at {} in {} ms",
        desk.socket,
        started.elapsed().as_millis()
    );
    let mut stream = s.open_streamlocal(&desk.socket).await?;
    let mut greeting = [0u8; 12];
    stream.read_exact(&mut greeting).await?;
    println!("server says: {:?}", String::from_utf8_lossy(&greeting));
    stream.write_all(b"RFB 003.008\n").await?;
    let mut n = [0u8; 1];
    stream.read_exact(&mut n).await?;
    let mut types = vec![0u8; n[0] as usize];
    stream.read_exact(&mut types).await?;
    println!("security types: {types:?} (1 = none)");
    drop(stream);
    let socket = desk.socket.clone();
    desk.stop().await;
    tokio::time::sleep(Duration::from_millis(2000)).await;
    let out = s
        .exec(&format!(
            "test -e '{socket}' && echo socket-left || echo socket-removed; \
             pgrep -fc '[w]ayvnc -C /dev/null' || true"
        ))
        .await?;
    println!(
        "after stop: {}",
        out.stdout.split_whitespace().collect::<Vec<_>>().join(" ")
    );
    s.close().await;
    Ok(())
}

/// A built-in recipe, or one of the user's plugins (`plugin:<name>`).
fn find_recipe(id: &str) -> Result<&'static boardit_recipes::Recipe> {
    if let Some(r) = boardit_recipes::find(id) {
        return Ok(r);
    }
    let dir = boardit_core::paths::data_dir().context("no home directory")?;
    boardit_recipes::plugins::find(&dir, id).ok_or_else(|| anyhow::anyhow!("no recipe {id}"))
}
