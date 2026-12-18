//! SSH session: connect with host-key checking, run commands, open a PTY shell or SFTP.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use russh::client::{self, Handle};
use russh::keys::{self, HashAlg, PrivateKeyWithHashAlg, PublicKeyOrCertificate};
use russh::{ChannelMsg, ChannelReadHalf, ChannelWriteHalf, Disconnect};
use russh_sftp::client::SftpSession;
use serde::Serialize;
use tokio::net::TcpStream;

use crate::error::SshError;

/// Where and as whom to connect. Secrets are not part of it: see [`Auth`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct Target {
    pub host: String,
    pub port: u16,
    pub user: String,
    /// Private keys to try, in order. Defaults (`~/.ssh/id_*`, BoardIt's own key) are tried after.
    pub identity_files: Vec<PathBuf>,
    /// Name to look up in known_hosts instead of `host` (OpenSSH `HostKeyAlias`).
    pub host_key_alias: Option<String>,
    /// Addresses already known (from discovery or our own mDNS). Tried before asking the
    /// OS resolver, which can take ~11 s for `*.local` on Windows.
    #[serde(default)]
    pub addrs: Vec<std::net::IpAddr>,
}

impl Target {
    pub fn new(host: impl Into<String>, user: impl Into<String>) -> Self {
        Self {
            host: host.into(),
            port: 22,
            user: user.into(),
            identity_files: Vec::new(),
            host_key_alias: None,
            addrs: Vec::new(),
        }
    }
}

pub enum Auth {
    /// Private key files from the target plus the defaults.
    Keys,
    /// One-time password, e.g. to install a key. Never stored.
    Password(String),
}

/// known_hosts handling. Files in `check` are read; new keys are only ever written to `learn`.
#[derive(Debug, Clone)]
pub struct HostKeyPolicy {
    pub check: Vec<PathBuf>,
    pub learn: PathBuf,
    /// Trust on first use: accept and record a host we have never seen.
    pub accept_new: bool,
}

impl HostKeyPolicy {
    /// User's `~/.ssh/known_hosts` (read only) plus BoardIt's own file in `data_dir`.
    pub fn standard(data_dir: &Path, accept_new: bool) -> Self {
        let own = data_dir.join("known_hosts");
        let mut check = Vec::new();
        if let Some(home) = std::env::home_dir() {
            check.push(home.join(".ssh").join("known_hosts"));
        }
        check.push(own.clone());
        Self {
            check,
            learn: own,
            accept_new,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HostKeyStatus {
    Known {
        fingerprint: String,
    },
    Learned {
        fingerprint: String,
    },
    Unknown {
        fingerprint: String,
    },
    Changed {
        fingerprint: String,
        file: PathBuf,
        line: usize,
    },
}

struct Client {
    names: Vec<String>,
    port: u16,
    policy: HostKeyPolicy,
    status: Arc<Mutex<Option<HostKeyStatus>>>,
}

impl Client {
    fn verify(&self, key: &keys::PublicKey) -> HostKeyStatus {
        let fingerprint = key.fingerprint(HashAlg::Sha256).to_string();
        for file in &self.policy.check {
            for name in &self.names {
                match keys::check_known_hosts_path(name, self.port, key, file) {
                    Ok(true) => return HostKeyStatus::Known { fingerprint },
                    Err(keys::Error::KeyChanged { line }) => {
                        return HostKeyStatus::Changed {
                            fingerprint,
                            file: file.clone(),
                            line,
                        };
                    }
                    Ok(false) | Err(_) => {}
                }
            }
        }
        if self.policy.accept_new {
            let name = &self.names[0];
            match keys::known_hosts::learn_known_hosts_path(
                name,
                self.port,
                key,
                &self.policy.learn,
            ) {
                Ok(()) => return HostKeyStatus::Learned { fingerprint },
                Err(e) => tracing::warn!("could not record host key: {e}"),
            }
        }
        HostKeyStatus::Unknown { fingerprint }
    }
}

impl client::Handler for Client {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let PublicKeyOrCertificate::PublicKey { key, .. } = key else {
            // Host certificates are not supported yet: treat as untrusted.
            return Ok(false);
        };
        let status = self.verify(key);
        let ok = matches!(
            status,
            HostKeyStatus::Known { .. } | HostKeyStatus::Learned { .. }
        );
        *self.status.lock().expect("lock") = Some(status);
        Ok(ok)
    }
}

/// Output of a finished command.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ExecOutput {
    pub stdout: String,
    pub stderr: String,
    pub exit_status: Option<u32>,
}

pub struct Session {
    handle: Handle<Client>,
    pub addr: SocketAddr,
    pub host_key: HostKeyStatus,
    pub user: String,
}

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Resolve `host`, IPv4 first (the LAN case; link-local IPv6 often fails on Windows).
pub async fn resolve(host: &str, port: u16) -> Result<Vec<SocketAddr>, SshError> {
    let lookup = tokio::net::lookup_host((host, port));
    let mut addrs: Vec<SocketAddr> = tokio::time::timeout(CONNECT_TIMEOUT, lookup)
        .await
        .map_err(|_| SshError::Resolve(host.into(), "timeout".into()))?
        .map_err(|e| SshError::Resolve(host.into(), e.to_string()))?
        .collect();
    addrs.sort_by_key(|a| !a.is_ipv4());
    if addrs.is_empty() {
        return Err(SshError::Resolve(host.into(), "no addresses".into()));
    }
    Ok(addrs)
}

async fn tcp_connect(addrs: &[SocketAddr]) -> Result<(TcpStream, SocketAddr), SshError> {
    if addrs.is_empty() {
        return Err(SshError::Resolve(String::new(), "no addresses".into()));
    }
    let mut last = None;
    for addr in addrs {
        match tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(addr)).await {
            Ok(Ok(s)) => {
                let _ = s.set_nodelay(true);
                return Ok((s, *addr));
            }
            Ok(Err(e)) => last = Some(SshError::Connect(*addr, e.to_string())),
            Err(_) => last = Some(SshError::Connect(*addr, "timeout".into())),
        }
    }
    Err(last.expect("addrs is not empty"))
}

/// Keys to try: explicit ones, then `~/.ssh/id_{ed25519,ecdsa,rsa}`, then `extra`.
fn candidate_keys(target: &Target, extra: &[PathBuf]) -> Vec<PathBuf> {
    let mut keys: Vec<PathBuf> = target.identity_files.clone();
    if let Some(home) = std::env::home_dir() {
        for name in ["id_ed25519", "id_ecdsa", "id_rsa"] {
            keys.push(home.join(".ssh").join(name));
        }
    }
    keys.extend(extra.iter().cloned());
    let mut seen = Vec::new();
    keys.retain(|k| {
        k.is_file() && !seen.contains(k) && {
            seen.push(k.clone());
            true
        }
    });
    keys
}

impl Session {
    /// Connect and authenticate. `extra_keys` are tried after the target's and default keys
    /// (BoardIt passes its own generated key here).
    pub async fn connect(
        target: &Target,
        auth: Auth,
        policy: &HostKeyPolicy,
        extra_keys: &[PathBuf],
    ) -> Result<Self, SshError> {
        let known: Vec<SocketAddr> = target
            .addrs
            .iter()
            .map(|ip| SocketAddr::new(*ip, target.port))
            .collect();
        let (stream, addr) = match tcp_connect(&known).await {
            Ok(ok) if !known.is_empty() => ok,
            _ => tcp_connect(&resolve(&target.host, target.port).await?).await?,
        };

        let mut names = Vec::new();
        if let Some(a) = &target.host_key_alias {
            names.push(a.clone());
        }
        names.push(target.host.clone());
        names.push(addr.ip().to_string());
        names.dedup();

        let status = Arc::new(Mutex::new(None));
        let handler = Client {
            names,
            port: target.port,
            policy: policy.clone(),
            status: status.clone(),
        };
        let config = Arc::new(client::Config {
            inactivity_timeout: None,
            keepalive_interval: Some(Duration::from_secs(15)),
            keepalive_max: 3,
            ..Default::default()
        });

        let handshake = client::connect_stream(config, stream, handler).await;
        let host_key = status.lock().expect("lock").clone();
        let mut handle = match (handshake, host_key.clone()) {
            (Ok(h), _) => h,
            (
                Err(_),
                Some(HostKeyStatus::Changed {
                    fingerprint,
                    file,
                    line,
                }),
            ) => {
                return Err(SshError::HostKeyChanged {
                    fingerprint,
                    file,
                    line,
                });
            }
            (Err(_), Some(HostKeyStatus::Unknown { fingerprint })) => {
                return Err(SshError::HostKeyUnknown { fingerprint });
            }
            (Err(e), _) => return Err(SshError::Handshake(e.to_string())),
        };
        let host_key = host_key.expect("handshake succeeded only after key check");

        let ok = match auth {
            Auth::Password(pw) => handle
                .authenticate_password(&target.user, pw)
                .await
                .map_err(|e| SshError::Handshake(e.to_string()))?
                .success(),
            Auth::Keys => {
                let mut ok = false;
                for path in candidate_keys(target, extra_keys) {
                    let key = match keys::load_secret_key(&path, None) {
                        Ok(k) => k,
                        Err(e) => {
                            tracing::debug!(key = %path.display(), "skipping key: {e}");
                            continue;
                        }
                    };
                    let hash = handle
                        .best_supported_rsa_hash()
                        .await
                        .ok()
                        .flatten()
                        .flatten();
                    let res = handle
                        .authenticate_publickey(
                            &target.user,
                            PrivateKeyWithHashAlg::new(Arc::new(key), hash),
                        )
                        .await
                        .map_err(|e| SshError::Handshake(e.to_string()))?;
                    tracing::debug!(key = %path.display(), ok = res.success(), "publickey auth");
                    if res.success() {
                        ok = true;
                        break;
                    }
                }
                ok
            }
        };
        if !ok {
            return Err(SshError::AuthFailed {
                user: target.user.clone(),
            });
        }
        tracing::info!(%addr, user = %target.user, "ssh connected");
        Ok(Self {
            handle,
            addr,
            host_key,
            user: target.user.clone(),
        })
    }

    pub fn is_closed(&self) -> bool {
        self.handle.is_closed()
    }

    /// Run `command` through the remote shell and collect its output.
    pub async fn exec(&self, command: &str) -> Result<ExecOutput, SshError> {
        let mut ch = self.handle.channel_open_session().await?;
        ch.exec(true, command).await?;
        let mut out = ExecOutput::default();
        let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
        while let Some(msg) = ch.wait().await {
            match msg {
                ChannelMsg::Data { data } => stdout.extend_from_slice(&data),
                ChannelMsg::ExtendedData { data, ext: 1 } => stderr.extend_from_slice(&data),
                ChannelMsg::ExitStatus { exit_status } => out.exit_status = Some(exit_status),
                ChannelMsg::Close => break,
                _ => {}
            }
        }
        out.stdout = String::from_utf8_lossy(&stdout).into_owned();
        out.stderr = String::from_utf8_lossy(&stderr).into_owned();
        Ok(out)
    }

    /// Interactive login shell on a PTY, or `command` on a PTY (e.g. a tmux session).
    pub async fn open_shell(
        &self,
        cols: u32,
        rows: u32,
        command: Option<&str>,
    ) -> Result<Shell, SshError> {
        let ch = self.handle.channel_open_session().await?;
        ch.request_pty(true, "xterm-256color", cols, rows, 0, 0, &[])
            .await?;
        match command {
            Some(c) => ch.exec(true, c).await?,
            None => ch.request_shell(true).await?,
        }
        let (reader, writer) = ch.split();
        Ok(Shell { reader, writer })
    }

    /// Byte stream to a unix socket on the board (SSH `direct-streamlocal`).
    pub async fn open_streamlocal(
        &self,
        socket_path: &str,
    ) -> Result<russh::ChannelStream<client::Msg>, SshError> {
        let ch = self
            .handle
            .channel_open_direct_streamlocal(socket_path)
            .await?;
        Ok(ch.into_stream())
    }

    /// Run `command` keeping the channel open: stdout/stderr come from the read half,
    /// stdin goes to the write half; dropping both closes the channel.
    pub(crate) async fn exec_channel(
        &self,
        command: &str,
    ) -> Result<(ChannelReadHalf, ChannelWriteHalf<client::Msg>), SshError> {
        let ch = self.handle.channel_open_session().await?;
        ch.exec(true, command).await?;
        Ok(ch.split())
    }

    pub async fn sftp(&self) -> Result<SftpSession, SshError> {
        let ch = self.handle.channel_open_session().await?;
        ch.request_subsystem(true, "sftp").await?;
        SftpSession::new(ch.into_stream())
            .await
            .map_err(|e| SshError::Sftp(e.to_string()))
    }

    /// Append `public_key` (one OpenSSH line) to `~/.ssh/authorized_keys` if not there yet.
    pub async fn install_public_key(&self, public_key: &str) -> Result<(), SshError> {
        let key = public_key.trim();
        if key.is_empty() || key.contains(['\'', '\n']) {
            return Err(SshError::Command("invalid public key".into()));
        }
        let cmd = format!(
            "umask 077 && mkdir -p ~/.ssh && touch ~/.ssh/authorized_keys && \
             (grep -qxF '{key}' ~/.ssh/authorized_keys || echo '{key}' >> ~/.ssh/authorized_keys)"
        );
        let out = self.exec(&cmd).await?;
        match out.exit_status {
            Some(0) => Ok(()),
            _ => Err(SshError::Command(out.stderr.trim().to_owned())),
        }
    }

    pub async fn close(&self) {
        let _ = self
            .handle
            .disconnect(Disconnect::ByApplication, "", "en")
            .await;
    }
}

/// Interactive shell: read output with [`Shell::read`], send keys and resizes with the writer.
pub struct Shell {
    reader: ChannelReadHalf,
    writer: ChannelWriteHalf<client::Msg>,
}

pub enum ShellEvent {
    Output(Vec<u8>),
    Exit(Option<u32>),
}

impl Shell {
    pub fn split(self) -> (ShellReader, ShellWriter) {
        (ShellReader(self.reader), ShellWriter(self.writer))
    }
}

pub struct ShellReader(ChannelReadHalf);

impl ShellReader {
    /// Next chunk of output, or `Exit` once the shell has ended.
    pub async fn next(&mut self) -> ShellEvent {
        let mut status = None;
        loop {
            match self.0.wait().await {
                Some(ChannelMsg::Data { data }) => return ShellEvent::Output(data.to_vec()),
                Some(ChannelMsg::ExtendedData { data, .. }) => {
                    return ShellEvent::Output(data.to_vec());
                }
                Some(ChannelMsg::ExitStatus { exit_status }) => status = Some(exit_status),
                Some(ChannelMsg::Close) | None => return ShellEvent::Exit(status),
                Some(_) => {}
            }
        }
    }
}

pub struct ShellWriter(ChannelWriteHalf<client::Msg>);

impl ShellWriter {
    pub async fn write(&self, data: &[u8]) -> Result<(), SshError> {
        self.0.data(data).await?;
        Ok(())
    }

    pub async fn resize(&self, cols: u32, rows: u32) -> Result<(), SshError> {
        self.0.window_change(cols, rows, 0, 0).await?;
        Ok(())
    }

    /// End of input: the command sees EOF on stdin and keeps running.
    pub async fn eof(&self) {
        let _ = self.0.eof().await;
    }

    pub async fn close(&self) {
        let _ = self.0.eof().await;
        let _ = self.0.close().await;
    }
}

/// What a streaming command sends back.
#[derive(Debug)]
pub enum StreamEvent {
    Stdout(Vec<u8>),
    Stderr(Vec<u8>),
    /// The command ended (with its status if the board sent one).
    Exit(Option<u32>),
}

/// Output side of [`Session::exec_stream`].
pub struct StreamReader(ChannelReadHalf);

impl StreamReader {
    pub async fn next(&mut self) -> StreamEvent {
        let mut status = None;
        loop {
            match self.0.wait().await {
                Some(ChannelMsg::Data { data }) => return StreamEvent::Stdout(data.to_vec()),
                Some(ChannelMsg::ExtendedData { data, .. }) => {
                    return StreamEvent::Stderr(data.to_vec());
                }
                Some(ChannelMsg::ExitStatus { exit_status }) => status = Some(exit_status),
                Some(ChannelMsg::Close) | None => return StreamEvent::Exit(status),
                Some(_) => {}
            }
        }
    }
}

impl Session {
    /// Run a long command: read its output as it comes, write to its stdin.
    /// Closing the writer (EOF) is how helpers on the board learn to stop.
    pub async fn exec_stream(
        &self,
        command: &str,
    ) -> Result<(StreamReader, ShellWriter), SshError> {
        let (reader, writer) = self.exec_channel(command).await?;
        Ok((StreamReader(reader), ShellWriter(writer)))
    }

    /// Byte stream to `host:port` as seen from the board (SSH `direct-tcpip`).
    pub async fn open_tcp(
        &self,
        host: &str,
        port: u16,
    ) -> Result<russh::ChannelStream<client::Msg>, SshError> {
        let ch = self
            .handle
            .channel_open_direct_tcpip(host, u32::from(port), "127.0.0.1", 0)
            .await?;
        Ok(ch.into_stream())
    }
}
