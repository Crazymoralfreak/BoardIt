//! Remote desktop: a private `wayvnc` on the board, reachable only through this SSH
//! connection. On an X11 desktop (older Raspberry Pi OS, Jetson, most Armbian images) it
//! is a private `x11vnc` instead: stock x11vnc cannot listen on a unix socket, so it
//! listens on the board's loopback only, with a one-time password that only this
//! connection learns, and is reached through an SSH `direct-tcpip` channel.
//!
//! BoardIt starts its own `wayvnc` on a unix socket inside `$XDG_RUNTIME_DIR` (mode
//! 0700, owned by the user), so no TCP port is opened and no VNC password is needed:
//! the SSH login is the authentication. The launcher keeps its exec channel open and
//! waits on stdin; when BoardIt closes the channel or the connection drops, stdin hits
//! EOF and the launcher stops `wayvnc` and removes the socket. If `wayvnc` exits by
//! itself (its output went away: monitor unplugged, the desktop switched to the virtual
//! `NOOP-1` output), the launcher exits too and [`RemoteDesktop::is_alive`] turns false,
//! so the next start picks the current output.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use russh::{ChannelMsg, ChannelWriteHalf, client};
use serde::Serialize;

use crate::{Session, SshError};

/// Shell script run on the board. Prints exactly one status line:
/// `OK <socket>` or `ERR <code> <details>`.
const LAUNCHER: &str = r#"
rt="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
if [ ! -d "$rt" ]; then echo "ERR no_runtime $rt"; exit 3; fi
wl="${WAYLAND_DISPLAY:-}"
if [ -z "$wl" ]; then wl=$(cd "$rt" && ls 2>/dev/null | grep -E '^wayland-[0-9]+$' | head -n1); fi
if [ -z "$wl" ] || [ ! -S "$rt/$wl" ]; then
  if ! { [ -S /tmp/.X11-unix/X0 ] && pgrep -x Xorg >/dev/null 2>&1; }; then echo "ERR no_wayland"; exit 4; fi
  if ! command -v x11vnc >/dev/null 2>&1; then echo "ERR no_x11vnc"; exit 5; fi
  umask 077
  pw=$(head -c 16 /dev/urandom | od -An -tx1 | tr -d ' \n' | cut -c1-8)
  pwf="$rt/boardit-x11vnc-$$.pw"; log="$rt/boardit-x11vnc-$$.log"
  printf '%s\n' "$pw" > "$pwf"
  # Loopback only; the password file is removed by x11vnc as soon as it has read it.
  x11vnc -display :0 -auth guess -localhost -autoport 5990 -forever -shared -noxdamage \
    -passwdfile "rm:$pwf" __X11ARGS__ >"$log" 2>&1 &
  pid=$!
  trap 'kill $pid 2>/dev/null; rm -f "$pwf" "$log"; exit 0' HUP TERM INT
  i=0; port=""
  while [ -z "$port" ] && [ $i -lt 150 ] && kill -0 $pid 2>/dev/null; do
    sleep 0.1; i=$((i+1)); port=$(sed -n 's/^PORT=\([0-9]*\).*/\1/p' "$log" | head -n1)
  done
  if [ -z "$port" ]; then echo "ERR start $(tr '\n' ' ' < "$log" | cut -c1-300)"; kill $pid 2>/dev/null; rm -f "$pwf" "$log"; exit 6; fi
  rm -f "$pwf"
  echo "OK tcp:$port $pw"
  cat <&0 >/dev/null & cpid=$!
  while kill -0 $pid 2>/dev/null && kill -0 $cpid 2>/dev/null; do sleep 1; done
  kill $pid $cpid 2>/dev/null; wait $pid 2>/dev/null
  rm -f "$log"
  exit 0
fi
if ! command -v wayvnc >/dev/null 2>&1; then echo "ERR no_wayvnc"; exit 5; fi
umask 077
# Remove leftovers of launchers that were killed before they could clean up.
for f in "$rt"/boardit-vnc-*.sock; do
  [ -e "$f" ] || continue
  p=${f##*-}; p=${p%.sock}
  kill -0 "$p" 2>/dev/null || rm -f "$rt/boardit-vnc-$p.sock" "$rt/boardit-vnc-$p.ctl" "$rt/boardit-vnc-$p.log"
done
sock="$rt/boardit-vnc-$$.sock"; ctl="$rt/boardit-vnc-$$.ctl"; log="$rt/boardit-vnc-$$.log"
rm -f "$sock" "$ctl"
WAYLAND_DISPLAY="$wl" XDG_RUNTIME_DIR="$rt" wayvnc -C /dev/null -u -S "$ctl" __ARGS__ "$sock" >"$log" 2>&1 &
pid=$!
trap 'kill $pid 2>/dev/null; rm -f "$sock" "$ctl" "$log"; exit 0' HUP TERM INT
i=0
while [ ! -S "$sock" ] && [ $i -lt 50 ] && kill -0 $pid 2>/dev/null; do sleep 0.1; i=$((i+1)); done
if [ ! -S "$sock" ]; then echo "ERR start $(tr '\n' ' ' < "$log" | cut -c1-300)"; kill $pid 2>/dev/null; rm -f "$log"; exit 6; fi
echo "OK $sock"
# Stop when BoardIt goes away (stdin EOF) or wayvnc exits (e.g. its monitor was unplugged).
# (explicit <&0: a background command's stdin is /dev/null otherwise)
cat <&0 >/dev/null & cpid=$!
while kill -0 $pid 2>/dev/null && kill -0 $cpid 2>/dev/null; do sleep 1; done
kill $pid $cpid 2>/dev/null; wait $pid 2>/dev/null
rm -f "$sock" "$ctl" "$log"
"#;

#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct DesktopOptions {
    /// Read-only: show the screen, ignore mouse and keyboard.
    #[serde(default)]
    pub view_only: bool,
    /// Capture this output (e.g. `HDMI-A-1`); default: the first one.
    #[serde(default)]
    pub output: Option<String>,
    #[serde(default)]
    pub max_fps: Option<u32>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DesktopError {
    /// No graphical session (Lite image, or desktop not logged in).
    NoWayland,
    /// Desktop runs on X11 (kept for older answers; X11 is served by x11vnc now).
    X11Session,
    NoWayvnc,
    NoX11vnc,
    NoRuntime,
    Start(String),
}

impl DesktopError {
    pub fn message(&self) -> String {
        match self {
            Self::NoWayland => {
                "На плате не запущен графический рабочий стол. Если это Raspberry Pi OS Lite, \
                рабочего стола нет. Иначе включите автовход в рабочий стол: \
                sudo raspi-config nonint do_boot_behaviour B4 и перезагрузите плату."
                    .into()
            }
            Self::X11Session => "Рабочий стол платы работает на X11. Переключите его на Wayland: \
                sudo raspi-config → Advanced Options → Wayland → labwc."
                .into(),
            Self::NoWayvnc => "На плате нет wayvnc. Установите: sudo apt install wayvnc".into(),
            Self::NoX11vnc => "Рабочий стол платы работает на X11, а x11vnc на ней нет. \
                Установите: sudo apt install x11vnc"
                .into(),
            Self::NoRuntime => {
                "У пользователя нет активного сеанса на плате (нет XDG_RUNTIME_DIR).".into()
            }
            Self::Start(d) => format!("wayvnc не запустился: {d}"),
        }
    }
}

/// A running `wayvnc` on the board. Dropping it (or [`RemoteDesktop::stop`]) stops it.
pub struct RemoteDesktop {
    /// Unix socket of wayvnc, or `tcp:<port>` on the board's loopback for x11vnc.
    pub socket: String,
    /// One-time VNC password (x11vnc only).
    pub password: Option<String>,
    writer: ChannelWriteHalf<client::Msg>,
    alive: Arc<AtomicBool>,
    watcher: tokio::task::JoinHandle<()>,
}

impl RemoteDesktop {
    /// False once `wayvnc` on the board has exited (or the connection dropped).
    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Relaxed)
    }

    pub async fn stop(self) {
        self.watcher.abort();
        let _ = self.writer.eof().await;
        let _ = self.writer.close().await;
    }
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

fn launcher(opts: &DesktopOptions) -> String {
    let mut args = Vec::new();
    if opts.view_only {
        args.push("-d".to_owned());
    }
    if let Some(o) = opts.output.as_deref().filter(|o| !o.is_empty()) {
        args.push(format!("-o {}", shell_quote(o)));
    }
    args.push(format!("-f {}", opts.max_fps.unwrap_or(30).clamp(1, 60)));
    let x11 = if opts.view_only { "-viewonly" } else { "" };
    LAUNCHER
        .replace("__ARGS__", &args.join(" "))
        .replace("__X11ARGS__", x11)
}

/// Parse the launcher's status line.
fn parse_status(line: &str) -> Result<(String, Option<String>), DesktopError> {
    let line = line.trim();
    if let Some(rest) = line.strip_prefix("OK ") {
        let mut it = rest.split_whitespace();
        let sock = it.next().unwrap_or_default().to_owned();
        return Ok((sock, it.next().map(str::to_owned)));
    }
    let rest = line.strip_prefix("ERR ").unwrap_or(line);
    let (code, detail) = rest.split_once(' ').unwrap_or((rest, ""));
    Err(match code {
        "no_wayland" => DesktopError::NoWayland,
        "x11_session" => DesktopError::X11Session,
        "no_wayvnc" => DesktopError::NoWayvnc,
        "no_x11vnc" => DesktopError::NoX11vnc,
        "no_runtime" => DesktopError::NoRuntime,
        _ => DesktopError::Start(if detail.is_empty() {
            rest.to_owned()
        } else {
            detail.to_owned()
        }),
    })
}

pub enum StartError {
    Ssh(SshError),
    Desktop(DesktopError),
}

impl From<SshError> for StartError {
    fn from(e: SshError) -> Self {
        Self::Ssh(e)
    }
}

impl Session {
    /// Start a private `wayvnc` for this connection and wait until its socket is ready.
    pub async fn start_desktop(&self, opts: &DesktopOptions) -> Result<RemoteDesktop, StartError> {
        let (mut reader, writer) = self.exec_channel(&launcher(opts)).await?;
        let mut out = Vec::new();
        let status = tokio::time::timeout(std::time::Duration::from_secs(10), async {
            loop {
                match reader.wait().await {
                    Some(ChannelMsg::Data { data }) => {
                        out.extend_from_slice(&data);
                        if let Some(pos) = out.iter().position(|&b| b == b'\n') {
                            return Some(String::from_utf8_lossy(&out[..pos]).into_owned());
                        }
                    }
                    Some(ChannelMsg::ExitStatus { .. }) | Some(ChannelMsg::Close) | None => {
                        return (!out.is_empty())
                            .then(|| String::from_utf8_lossy(&out).into_owned());
                    }
                    _ => {}
                }
            }
        })
        .await
        .ok()
        .flatten()
        .ok_or_else(|| StartError::Desktop(DesktopError::Start("нет ответа от платы".into())))?;
        match parse_status(&status) {
            Ok((socket, password)) => {
                tracing::info!(%socket, "wayvnc started");
                let alive = Arc::new(AtomicBool::new(true));
                let flag = alive.clone();
                let watcher = tokio::spawn(async move {
                    while let Some(msg) = reader.wait().await {
                        if matches!(msg, ChannelMsg::ExitStatus { .. } | ChannelMsg::Close) {
                            break;
                        }
                    }
                    flag.store(false, Ordering::Relaxed);
                    tracing::info!("wayvnc on the board exited");
                });
                Ok(RemoteDesktop {
                    socket,
                    password,
                    writer,
                    alive,
                    watcher,
                })
            }
            Err(e) => {
                let _ = writer.close().await;
                Err(StartError::Desktop(e))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_lines() {
        assert_eq!(
            parse_status("OK /run/user/1000/boardit-vnc-42.sock\n"),
            Ok(("/run/user/1000/boardit-vnc-42.sock".into(), None))
        );
        assert_eq!(
            parse_status("OK tcp:5990 a1b2c3d4"),
            Ok(("tcp:5990".into(), Some("a1b2c3d4".into())))
        );
        assert_eq!(parse_status("ERR no_x11vnc"), Err(DesktopError::NoX11vnc));
        assert_eq!(parse_status("ERR no_wayland"), Err(DesktopError::NoWayland));
        assert_eq!(
            parse_status("ERR x11_session"),
            Err(DesktopError::X11Session)
        );
        assert_eq!(
            parse_status("ERR start wl_display: refused"),
            Err(DesktopError::Start("wl_display: refused".into()))
        );
    }

    #[test]
    fn launcher_args_are_quoted() {
        let s = launcher(&DesktopOptions {
            view_only: true,
            output: Some("HDMI-A-1'; rm -rf ~".into()),
            max_fps: Some(500),
        });
        assert!(s.contains(r"-d -o 'HDMI-A-1'\''; rm -rf ~' -f 60"), "{s}");
    }
}
