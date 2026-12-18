//! Background discovery of boards on the local network (FR 3.1).
//!
//! Channels: mDNS browse, `*.local` hostname probes, the OS ARP table filtered by
//! Raspberry Pi MAC prefixes, a polite TCP sweep of the subnet, and an SSH probe that
//! classifies each board as "SSH available / disabled". Results are merged by MAC.

pub mod arp;
pub mod mdns;
pub mod net;
pub mod oui;
pub mod probe;
pub mod registry;
mod util;

pub use util::command;

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use boardit_core::profiles::now_ms;
use boardit_core::{Device, DeviceId, DiscoverySource};
use tokio::sync::mpsc;

use crate::registry::{Change, Observation, Registry};

#[derive(Debug, Clone)]
pub struct Config {
    /// TCP-sweep the local subnet at start and on [`Discovery::rescan`].
    pub sweep: bool,
    /// Parallel connections during a sweep (rate limit, NFR 5.2.2).
    pub sweep_concurrency: usize,
    /// How often known boards are re-probed (presence + SSH status).
    pub probe_interval: Duration,
    /// A board not seen for this long is reported lost.
    pub ttl: Duration,
    /// Names to resolve via mDNS besides the defaults (saved profiles).
    pub hostnames: Vec<String>,
    /// Only single-board computers (Raspberry Pi, Jetson and other boards known by their
    /// MAC vendor or host name); `false` lists every host that answers.
    pub boards_only: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            sweep: true,
            sweep_concurrency: 32,
            probe_interval: Duration::from_secs(10),
            ttl: Duration::from_secs(45),
            hostnames: Vec::new(),
            boards_only: true,
        }
    }
}

pub const DEFAULT_HOSTNAMES: &[&str] = &[
    "raspberrypi",
    "raspberrypi5",
    "raspberrypi4",
    "orangepi5",
    "rock-5b",
    "jetson",
];

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Upsert(Device),
    Lost(DeviceId),
    /// A full scan pass finished (used to stop the "scanning" spinner).
    ScanDone,
}

/// Internal: what workers send to the engine loop.
enum Msg {
    Obs(Observation),
    PassDone,
}

enum Cmd {
    Rescan,
    Hostnames(Vec<String>),
    BoardsOnly(bool),
}

/// Handle to the running discovery engine. Dropping it stops the engine.
pub struct Discovery {
    cmd: mpsc::Sender<Cmd>,
    mdns: Option<Arc<mdns::Mdns>>,
}

impl Discovery {
    /// Start discovery on the current tokio runtime. Events arrive on the returned receiver.
    pub fn start(config: Config) -> (Self, mpsc::Receiver<Event>) {
        let (ev_tx, ev_rx) = mpsc::channel(256);
        let (cmd_tx, cmd_rx) = mpsc::channel(16);
        let (obs_tx, obs_rx) = mpsc::channel(512);

        let mdns = match mdns::Mdns::new() {
            Ok(m) => {
                m.browse(obs_tx.clone());
                Some(Arc::new(m))
            }
            Err(e) => {
                tracing::warn!("mDNS unavailable: {e}");
                None
            }
        };
        tokio::spawn(run(config, mdns.clone(), obs_tx, obs_rx, cmd_rx, ev_tx));
        (Self { cmd: cmd_tx, mdns }, ev_rx)
    }

    pub fn rescan(&self) {
        let _ = self.cmd.try_send(Cmd::Rescan);
    }

    pub fn set_hostnames(&self, names: Vec<String>) {
        let _ = self.cmd.try_send(Cmd::Hostnames(names));
    }

    /// Switch between "boards only" and "every host"; takes effect for hosts seen from now on.
    pub fn set_boards_only(&self, on: bool) {
        let _ = self.cmd.try_send(Cmd::BoardsOnly(on));
        let _ = self.cmd.try_send(Cmd::Rescan);
    }

    /// Resolve a `.local` name via our own mDNS (fast), empty if unknown.
    pub async fn resolve_local(&self, name: &str, timeout: Duration) -> Vec<IpAddr> {
        match &self.mdns {
            Some(m) => m.resolve(name, timeout).await,
            None => Vec::new(),
        }
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        if let Some(m) = &self.mdns {
            m.shutdown();
        }
    }
}

/// Resolve a `.local` name with a short-lived mDNS daemon (for one-shot CLI use).
pub async fn resolve_local_once(name: &str, timeout: Duration) -> Vec<IpAddr> {
    match mdns::Mdns::new() {
        Ok(m) => {
            let r = m.resolve(name, timeout).await;
            m.shutdown();
            r
        }
        Err(_) => Vec::new(),
    }
}

/// Run discovery for `duration` and return what was found (CLI `boardit scan`).
pub async fn scan_for(config: Config, duration: Duration) -> Vec<Device> {
    let (d, mut rx) = Discovery::start(config);
    let deadline = tokio::time::Instant::now() + duration;
    let mut devices: Vec<Device> = Vec::new();
    while let Ok(Some(ev)) = tokio::time::timeout_at(deadline, rx.recv()).await {
        match ev {
            Event::Upsert(dev) => match devices.iter_mut().find(|x| x.id == dev.id) {
                Some(slot) => *slot = dev,
                None => devices.push(dev),
            },
            Event::Lost(id) => devices.retain(|x| x.id != id),
            Event::ScanDone => {}
        }
    }
    drop(d);
    devices
}

async fn run(
    config: Config,
    mdns: Option<Arc<mdns::Mdns>>,
    obs_tx: mpsc::Sender<Msg>,
    mut obs_rx: mpsc::Receiver<Msg>,
    mut cmd_rx: mpsc::Receiver<Cmd>,
    ev_tx: mpsc::Sender<Event>,
) {
    let mut reg = Registry::new(config.boards_only);
    // Last SSH probe per address: new boards are probed at once, not on the next tick.
    let mut probed: std::collections::HashMap<IpAddr, tokio::time::Instant> = Default::default();
    let mut hostnames: Vec<String> = DEFAULT_HOSTNAMES.iter().map(|s| s.to_string()).collect();
    hostnames.extend(config.hostnames.iter().cloned());

    // Kick off the first pass immediately.
    spawn_pass(
        &config,
        mdns.clone(),
        &hostnames,
        obs_tx.clone(),
        config.sweep,
    );
    let mut probe_tick = tokio::time::interval(config.probe_interval);
    probe_tick.tick().await;
    let mut expire_tick = tokio::time::interval(Duration::from_secs(3));

    loop {
        tokio::select! {
            Some(msg) = obs_rx.recv() => {
                let obs = match msg {
                    Msg::Obs(o) => o,
                    Msg::PassDone => {
                        if ev_tx.send(Event::ScanDone).await.is_err() { return; }
                        continue;
                    }
                };
                if let Some(change) = reg.observe(obs) {
                    let ev = match change {
                        Change::Upsert(d) => {
                            if let Some(ip) = d.addresses.iter().find(|a| a.is_ipv4()).copied() {
                                let due = probed.get(&ip).is_none_or(|t| t.elapsed() >= config.probe_interval);
                                if due {
                                    probed.insert(ip, tokio::time::Instant::now());
                                    spawn_probe(ip, obs_tx.clone());
                                }
                            }
                            Event::Upsert(d)
                        }
                        Change::Lost(id) => Event::Lost(id),
                    };
                    if ev_tx.send(ev).await.is_err() { return; }
                }
            }
            cmd = cmd_rx.recv() => match cmd {
                Some(Cmd::Rescan) => spawn_pass(&config, mdns.clone(), &hostnames, obs_tx.clone(), config.sweep),
                Some(Cmd::BoardsOnly(on)) => reg.boards_only = on,
                Some(Cmd::Hostnames(names)) => {
                    for n in names {
                        let n = n.trim_end_matches(".local").to_owned();
                        if !hostnames.contains(&n) { hostnames.push(n); }
                    }
                }
                None => return,
            },
            _ = probe_tick.tick() => {
                // Refresh ARP knowledge and re-probe known boards (presence + SSH status).
                let table = arp::read_table().await;
                reg.set_arp(&table);
                for (ip, mac) in table.iter().filter(|(_, m)| oui::is_raspberry_pi(m)) {
                    let _ = obs_tx.try_send(Msg::Obs(Observation {
                        source: Some(DiscoverySource::Arp),
                        ips: vec![*ip],
                        mac: Some(*mac),
                        at_ms: now_ms(),
                        ..Default::default()
                    }));
                }
                for d in reg.devices() {
                    if let Some(ip) = d.addresses.iter().find(|a| a.is_ipv4()).copied() {
                        probed.insert(ip, tokio::time::Instant::now());
                        spawn_probe(ip, obs_tx.clone());
                    }
                }
                spawn_hostnames(mdns.clone(), &hostnames, obs_tx.clone(), None);
            }
            _ = expire_tick.tick() => {
                for change in reg.expire(now_ms(), config.ttl.as_millis() as u64) {
                    if let Change::Lost(id) = change
                        && ev_tx.send(Event::Lost(id)).await.is_err() { return; }
                }
            }
        }
    }
}

fn spawn_probe(ip: IpAddr, tx: mpsc::Sender<Msg>) {
    tokio::spawn(async move {
        let r = probe::ssh(ip, 22, probe::PROBE_TIMEOUT).await;
        if r.reachable {
            let _ = tx
                .send(Msg::Obs(Observation {
                    ips: vec![ip],
                    ssh: Some((r.status, r.banner)),
                    at_ms: now_ms(),
                    ..Default::default()
                }))
                .await;
        }
    });
}

fn spawn_hostnames(
    mdns: Option<Arc<mdns::Mdns>>,
    names: &[String],
    tx: mpsc::Sender<Msg>,
    done: Option<tokio::sync::oneshot::Sender<()>>,
) {
    let names = names.to_vec();
    tokio::spawn(async move {
        if let Some(m) = mdns {
            let lookups = names.into_iter().map(|n| {
                let m = m.clone();
                async move {
                    let ips = m.resolve(&n, Duration::from_millis(1500)).await;
                    (n, ips)
                }
            });
            for (name, ips) in futures_join_all(lookups).await {
                if ips.is_empty() {
                    continue;
                }
                let _ = tx
                    .send(Msg::Obs(Observation {
                        source: Some(DiscoverySource::HostnameProbe),
                        hostname: Some(name),
                        ips,
                        at_ms: now_ms(),
                        ..Default::default()
                    }))
                    .await;
            }
        }
        if let Some(d) = done {
            let _ = d.send(());
        }
    });
}

/// One full pass: hostname probes, optional subnet sweep, ARP read. Ends with a marker.
fn spawn_pass(
    config: &Config,
    mdns: Option<Arc<mdns::Mdns>>,
    hostnames: &[String],
    tx: mpsc::Sender<Msg>,
    sweep: bool,
) {
    let (done_tx, done_rx) = tokio::sync::oneshot::channel();
    spawn_hostnames(mdns, hostnames, tx.clone(), Some(done_tx));
    let concurrency = config.sweep_concurrency.max(1);
    tokio::spawn(async move {
        let mut found: Vec<(IpAddr, probe::ProbeResult)> = Vec::new();
        if sweep {
            let hosts: Vec<IpAddr> = net::local_networks()
                .into_iter()
                .filter(|n| n.gateway.is_some() && n.prefix_len < 31)
                .take(2)
                .flat_map(|n| n.sweep_hosts())
                .map(IpAddr::V4)
                .collect();
            tracing::debug!(count = hosts.len(), "sweeping");
            let sem = Arc::new(tokio::sync::Semaphore::new(concurrency));
            let tasks: Vec<_> = hosts
                .into_iter()
                .map(|ip| {
                    let sem = sem.clone();
                    tokio::spawn(async move {
                        let _permit = sem.acquire_owned().await.ok()?;
                        let r = probe::ssh(ip, 22, Duration::from_millis(600)).await;
                        r.reachable.then_some((ip, r))
                    })
                })
                .collect();
            for t in tasks {
                if let Ok(Some(hit)) = t.await {
                    found.push(hit);
                }
            }
        }
        // The sweep filled the OS ARP cache: now MACs are known for every host that answered.
        let table = arp::read_table().await;
        for (ip, mac) in &table {
            let hit = found.iter().find(|(f, _)| f == ip);
            if !oui::is_raspberry_pi(mac) && hit.is_none() {
                continue;
            }
            let _ = tx
                .send(Msg::Obs(Observation {
                    source: Some(if hit.is_some() {
                        DiscoverySource::Scan
                    } else {
                        DiscoverySource::Arp
                    }),
                    ips: vec![*ip],
                    mac: Some(*mac),
                    ssh: hit.map(|(_, r)| (r.status, r.banner.clone())),
                    at_ms: now_ms(),
                    ..Default::default()
                }))
                .await;
        }
        let _ = done_rx.await;
        let _ = tx.send(Msg::PassDone).await;
    });
}

/// Minimal join_all without pulling in the `futures` crate.
async fn futures_join_all<F, T>(futs: impl IntoIterator<Item = F>) -> Vec<T>
where
    F: std::future::Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    let handles: Vec<_> = futs.into_iter().map(tokio::spawn).collect();
    let mut out = Vec::with_capacity(handles.len());
    for h in handles {
        if let Ok(v) = h.await {
            out.push(v);
        }
    }
    out
}
