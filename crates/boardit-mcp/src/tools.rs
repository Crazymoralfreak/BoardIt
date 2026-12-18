//! The tools an agent sees, and what each one does.
//!
//! Every tool works only on boards the user saved in "My boards" and allowed on the
//! "Agents" page. Reading is allowed once agents are on; commands, file writes and GPIO
//! outputs need their own switch and the user's yes in the BoardIt window, every time.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use boardit_core::profiles::{Profile, ProfileStore};
use boardit_core::settings::{Agents, Settings};
use boardit_gpio::protocol::{Request, encode};
use boardit_ssh::{Auth, HostKeyPolicy, Session, StreamEvent};
use serde_json::{Value, json};
use tokio::sync::Mutex;

use crate::bridge::{self, ConfirmRequest, Refusal};

/// What a call needs beyond "agents are on".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    Read,
    Command,
    FileWrite,
    GpioWrite,
}

pub struct Tool {
    pub name: &'static str,
    pub description: &'static str,
    pub need: Need,
    pub params: Value,
}

fn board_param() -> Value {
    json!({"type": "string", "description": "Board name or id from list_boards."})
}

fn schema(props: Value, required: &[&str]) -> Value {
    let mut p = props;
    if let Some(m) = p.as_object_mut() {
        m.insert("board".into(), board_param());
    }
    let mut req: Vec<&str> = vec!["board"];
    req.extend_from_slice(required);
    json!({"type": "object", "properties": p, "required": req})
}

pub fn definitions() -> Vec<Tool> {
    vec![
        Tool {
            name: "list_boards",
            description: "List the Raspberry Pi boards the user saved in BoardIt and allowed for agents.",
            need: Need::Read,
            params: json!({"type": "object", "properties": {}}),
        },
        Tool {
            name: "plugin_list",
            description: "The user's BoardIt plugins (own board actions): id, title, description and parameters. Run one with plugin_run.",
            need: Need::Read,
            params: json!({"type": "object", "properties": {}}),
        },
        Tool {
            name: "project_list",
            description: "The user's BoardIt projects: name, boards (profile ids, usable as `board`), note and the project's own commands.",
            need: Need::Read,
            params: json!({"type": "object", "properties": {}}),
        },
        Tool {
            name: "wol_send",
            description: "Send a Wake-on-LAN packet to the board's network card (needs its MAC address, known once BoardIt has seen the board on the network). Note: Raspberry Pi boards do not wake on LAN; this is for other boards and PCs.",
            need: Need::Read,
            params: schema(json!({}), &[]),
        },
        Tool {
            name: "plugin_run",
            description: "Run one of the user's BoardIt plugins on a board. params is an object of the plugin's parameters. The user confirms it in the BoardIt window.",
            need: Need::Command,
            params: schema(
                json!({
                    "plugin": {"type": "string", "description": "Plugin id from plugin_list, like plugin:blink."},
                    "params": {"type": "object"}
                }),
                &["plugin"],
            ),
        },
        Tool {
            name: "board_status",
            description: "Model, OS, uptime, temperature, throttling (power/heat), CPU, memory, disk and Wi-Fi of a board.",
            need: Need::Read,
            params: schema(json!({}), &[]),
        },
        Tool {
            name: "telemetry_history",
            description: "Temperature, CPU, memory, frequency and power/throttling flags of a saved board over a past period. Recorded while the board is connected in the BoardIt window.",
            need: Need::Read,
            params: schema(
                json!({
                    "seconds": {"type": "integer", "minimum": 60, "maximum": 86400, "description": "How far back. Default 3600."},
                    "points": {"type": "integer", "minimum": 10, "maximum": 500, "description": "At most this many averaged points. Default 60."}
                }),
                &[],
            ),
        },
        Tool {
            name: "snippets_list",
            description: "The user's saved commands (snippets) that apply to this board.",
            need: Need::Read,
            params: schema(json!({}), &[]),
        },
        Tool {
            name: "snippets_run",
            description: "Run one of the user's saved commands on the board by its name. The user confirms it in the BoardIt window.",
            need: Need::Command,
            params: schema(json!({"name": {"type": "string"}}), &["name"]),
        },
        Tool {
            name: "run_command",
            description: "Run a shell command on the board as the saved user. The user confirms every command in the BoardIt window. Returns stdout, stderr and the exit code.",
            need: Need::Command,
            params: schema(
                json!({
                    "command": {"type": "string"},
                    "timeout_s": {"type": "integer", "minimum": 1, "maximum": 300, "description": "Default 30."}
                }),
                &["command"],
            ),
        },
        Tool {
            name: "list_files",
            description: "List a folder on the board (home folder when path is omitted).",
            need: Need::Read,
            params: schema(json!({"path": {"type": "string"}}), &[]),
        },
        Tool {
            name: "read_file",
            description: "Read a file on the board. Text comes back as is, binary data as base64.",
            need: Need::Read,
            params: schema(
                json!({
                    "path": {"type": "string"},
                    "max_bytes": {"type": "integer", "minimum": 1, "maximum": 1048576, "description": "Default 65536."}
                }),
                &["path"],
            ),
        },
        Tool {
            name: "write_file",
            description: "Write a text file on the board (replaces it). The user confirms it in the BoardIt window.",
            need: Need::FileWrite,
            params: schema(
                json!({"path": {"type": "string"}, "content": {"type": "string", "maxLength": 262144}}),
                &["path", "content"],
            ),
        },
        Tool {
            name: "deploy_binary",
            description: "Copy a file from this computer to the board (for example a program built for aarch64) and make it executable. The user confirms it in the BoardIt window.",
            need: Need::FileWrite,
            params: schema(
                json!({
                    "local_path": {"type": "string", "description": "Absolute path of the file on this computer."},
                    "remote_path": {"type": "string", "description": "Where to put it on the board, e.g. ~/bin/app."}
                }),
                &["local_path", "remote_path"],
            ),
        },
        Tool {
            name: "delete_file",
            description: "Delete a file or an empty folder on the board. The user confirms it in the BoardIt window.",
            need: Need::FileWrite,
            params: schema(json!({"path": {"type": "string"}}), &["path"]),
        },
        Tool {
            name: "diagnose",
            description: "Run BoardIt's network diagnosis for a board that cannot be reached: name resolution, ping, SSH port, login.",
            need: Need::Read,
            params: schema(json!({}), &[]),
        },
        Tool {
            name: "screenshot",
            description: "Take a screenshot of the board's desktop (Wayland, needs grim). Returns a JPEG or PNG image.",
            need: Need::Read,
            params: schema(
                json!({"scale": {"type": "number", "minimum": 0.1, "maximum": 1, "description": "Default 0.5."}}),
                &[],
            ),
        },
        Tool {
            name: "gpio_pins",
            description: "State of the 40-pin header: for each BCM GPIO its level, mode, pull, function and whether it is locked (in use by the system).",
            need: Need::Read,
            params: schema(json!({}), &[]),
        },
        Tool {
            name: "gpio_read",
            description: "Read the level of one GPIO (BCM number 0-27).",
            need: Need::Read,
            params: schema(
                json!({"pin": {"type": "integer", "minimum": 0, "maximum": 27}}),
                &["pin"],
            ),
        },
        Tool {
            name: "gpio_write",
            description: "Drive a GPIO (BCM 2-27) HIGH (3.3 V) or LOW for a few seconds, then return it to input. \
Refused if the pin is in use by the system or driven from outside (short-circuit check). \
Never connect motors or relay coils directly; at most 16 mA per pin. The user confirms it in the BoardIt window.",
            need: Need::GpioWrite,
            params: schema(
                json!({
                    "pin": {"type": "integer", "minimum": 2, "maximum": 27},
                    "value": {"type": "integer", "enum": [0, 1]},
                    "seconds": {"type": "integer", "minimum": 1, "maximum": 30, "description": "Default 3."}
                }),
                &["pin", "value"],
            ),
        },
        Tool {
            name: "i2c_scan",
            description: "Find devices on an I2C bus (default bus 1, pins 3/5) with likely chip names.",
            need: Need::Read,
            params: schema(
                json!({"bus": {"type": "integer", "minimum": 0, "maximum": 30}}),
                &[],
            ),
        },
    ]
    .into_iter()
    .chain(recipe_tools())
    .collect()
}

/// Board recipes exposed to agents. Anything that changes the board needs the
/// "run commands" switch and the user's confirmation in the window.
fn recipe_tools() -> impl Iterator<Item = Tool> {
    use boardit_recipes::{Kind, Risk};
    boardit_recipes::RECIPES.iter().filter_map(|r| {
        let (name, description) = r.mcp?;
        let mut props = serde_json::Map::new();
        let mut required = Vec::new();
        for prm in r.params {
            let v = match prm.kind {
                Kind::Choice { options } => json!({"type": "string", "enum": options}),
                Kind::Int { min, max } => {
                    json!({"type": "integer", "minimum": min, "maximum": max})
                }
                Kind::Name | Kind::Path => json!({"type": "string"}),
                Kind::Text { max } => json!({"type": "string", "maxLength": max}),
            };
            props.insert(prm.name.into(), v);
            if prm.default.is_none() {
                required.push(prm.name);
            }
        }
        Some(Tool {
            name,
            description,
            need: if r.risk == Risk::Read {
                Need::Read
            } else {
                Need::Command
            },
            params: schema(Value::Object(props), &required),
        })
    })
}

pub struct Ctx {
    pub data_dir: PathBuf,
    sessions: Mutex<HashMap<String, Arc<Session>>>,
}

pub type ToolResult = Result<Vec<Content>, String>;

pub enum Content {
    Text(String),
    Image { data: String, mime: &'static str },
}

fn text(v: impl Into<String>) -> ToolResult {
    Ok(vec![Content::Text(v.into())])
}

fn json_out(v: &Value) -> ToolResult {
    text(serde_json::to_string_pretty(v).unwrap_or_default())
}

fn s(args: &Value, key: &str) -> Option<String> {
    args.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn n(args: &Value, key: &str) -> Option<u64> {
    args.get(key).and_then(Value::as_u64)
}

/// `'…'` with embedded quotes escaped, for a POSIX shell.
pub fn sh_quote(v: &str) -> String {
    format!("'{}'", v.replace('\'', "'\\''"))
}

fn cut(v: &str, max: usize) -> String {
    if v.len() <= max {
        return v.to_owned();
    }
    let mut end = max;
    while !v.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n… [{} more bytes cut]", &v[..end], v.len() - end)
}

impl Ctx {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            data_dir,
            sessions: Mutex::new(HashMap::new()),
        }
    }

    pub fn settings(&self) -> Agents {
        Settings::load(&self.data_dir).agents
    }

    fn store(&self) -> ProfileStore {
        ProfileStore::load(&self.data_dir).unwrap_or_else(|_| ProfileStore::empty(&self.data_dir))
    }

    fn board(&self, agents: &Agents, args: &Value) -> Result<Profile, String> {
        let key = s(args, "board").ok_or("`board` is required: call list_boards first.")?;
        let store = self.store();
        let p = store
            .find(&key)
            .ok_or_else(|| format!("No saved board called {key:?}; call list_boards."))?;
        if !agents.board_allowed(&p.id) {
            return Err(format!(
                "The user has not allowed agents to use {:?} (BoardIt → Settings → Agents).",
                p.name
            ));
        }
        Ok(p.clone())
    }

    /// Drop the cached session (the board went away on purpose).
    async fn forget(&self, id: &str) {
        if let Some(s) = self.sessions.lock().await.remove(id) {
            s.close().await;
        }
    }

    async fn session(&self, p: &Profile) -> Result<Arc<Session>, String> {
        let mut map = self.sessions.lock().await;
        if let Some(s) = map.get(&p.id)
            && !s.is_closed()
        {
            return Ok(s.clone());
        }
        let mut t = boardit_ssh::profiles::target_for_profile(p);
        if t.addrs.is_empty() && t.host.ends_with(".local") {
            t.addrs = boardit_discovery::resolve_local_once(&t.host, Duration::from_secs(3)).await;
        }
        // Agents never accept a new host key: the user connects once from the window first.
        let policy = HostKeyPolicy::standard(&self.data_dir, false);
        let own = boardit_ssh::keygen::key_path(&self.data_dir);
        let s = Session::connect(&t, Auth::Keys, &policy, std::slice::from_ref(&own))
            .await
            .map_err(|e| {
                format!(
                    "Cannot connect to {}: {e}. Try the diagnose tool, or connect once from the BoardIt window.",
                    p.name
                )
            })?;
        let s = Arc::new(s);
        map.insert(p.id.clone(), s.clone());
        Ok(s)
    }

    pub async fn close_all(&self) {
        for (_, s) in self.sessions.lock().await.drain() {
            s.close().await;
        }
    }

    async fn confirm(
        &self,
        client: &str,
        tool: &str,
        board: &str,
        summary: String,
    ) -> Result<(), String> {
        let req = ConfirmRequest {
            token: String::new(),
            client: client.to_owned(),
            tool: tool.to_owned(),
            board: board.to_owned(),
            summary,
        };
        match bridge::ask(&self.data_dir, req).await {
            Ok(()) => Ok(()),
            Err(Refusal::NoWindow) => Err(
                "This action needs the user's confirmation in the BoardIt window, and BoardIt is not open. \
Ask the user to open BoardIt, then try again."
                    .into(),
            ),
            Err(Refusal::Declined) => Err("The user declined this action in BoardIt.".into()),
            Err(Refusal::TimedOut) => {
                Err("The user did not answer in BoardIt within 60 seconds.".into())
            }
        }
    }

    pub async fn call(&self, name: &str, args: &Value, client: &str) -> (ToolResult, String) {
        let agents = self.settings();
        if !agents.enabled {
            return (
                Err("Agent access is turned off. The user can turn it on in BoardIt → Settings → Agents.".into()),
                String::new(),
            );
        }
        let Some(tool) = definitions().into_iter().find(|t| t.name == name) else {
            return (Err(format!("Unknown tool {name}.")), String::new());
        };
        let switch = match tool.need {
            Need::Read => true,
            Need::Command => agents.allow_commands,
            Need::FileWrite => agents.allow_file_write,
            Need::GpioWrite => agents.allow_gpio_write,
        };
        if !switch {
            let what = match tool.need {
                Need::Command => "running commands",
                Need::FileWrite => "changing files",
                _ => "driving GPIO outputs",
            };
            return (
                Err(format!(
                    "The user has not allowed agents {what} (BoardIt → Settings → Agents)."
                )),
                String::new(),
            );
        }
        if name == "list_boards" {
            return (self.list_boards(&agents), String::new());
        }
        if name == "project_list" {
            let v = boardit_core::docs::load(&self.data_dir, "projects");
            let list: Vec<Value> = v
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|p| json!({"name": p["name"], "boards": p["boards"], "note": p["note"], "commands": p["commands"]}))
                        .collect()
                })
                .unwrap_or_default();
            return (json_out(&json!({"projects": list})), String::new());
        }
        if name == "plugin_list" {
            let (ok, bad) = boardit_recipes::plugins::load(&self.data_dir);
            let list: Vec<Value> = ok
                .iter()
                .map(|p| {
                    json!({
                        "id": p.id, "title": p.title, "description": p.description,
                        "params": p.recipe.params, "sudo": p.recipe.sudo, "stream": p.recipe.stream,
                    })
                })
                .collect();
            return (
                json_out(&json!({"plugins": list, "broken": bad})),
                String::new(),
            );
        }
        let board = match self.board(&agents, args) {
            Ok(b) => b,
            Err(e) => return (Err(e), s(args, "board").unwrap_or_default()),
        };
        let result = self.run(name, &board, args, client).await;
        (result, board.name)
    }

    fn list_boards(&self, agents: &Agents) -> ToolResult {
        let boards: Vec<Value> = self
            .store()
            .profiles
            .iter()
            .filter(|p| agents.board_allowed(&p.id))
            .map(|p| {
                json!({
                    "id": p.id,
                    "name": p.name,
                    "host": p.host,
                    "user": p.user,
                    "lastAddress": p.last_address,
                })
            })
            .collect();
        json_out(&json!({
            "boards": boards,
            "permissions": {
                "commands": agents.allow_commands,
                "fileWrite": agents.allow_file_write,
                "gpioWrite": agents.allow_gpio_write,
            }
        }))
    }

    /// Saved snippets for every board or for this one.
    fn snippets(&self, profile_id: &str) -> Vec<Value> {
        match boardit_core::docs::load(&self.data_dir, "snippets") {
            Value::Array(list) => list
                .into_iter()
                .filter(|x| {
                    x["command"].is_string()
                        && x["profileId"].as_str().is_none_or(|id| id == profile_id)
                })
                .map(|x| json!({"name": x["name"], "command": x["command"]}))
                .collect(),
            _ => Vec::new(),
        }
    }

    async fn run(&self, name: &str, p: &Profile, args: &Value, client: &str) -> ToolResult {
        match name {
            "diagnose" => {
                let opts = boardit_diag::GatherOptions {
                    target: boardit_ssh::profiles::target_for_profile(p),
                    policy: HostKeyPolicy::standard(&self.data_dir, false),
                    extra_keys: vec![boardit_ssh::keygen::key_path(&self.data_dir)],
                    try_auth: true,
                };
                let report = boardit_diag::run(&p.name, opts).await;
                text(boardit_diag::render_text(&report, false))
            }
            "plugin_run" => {
                let id = s(args, "plugin").ok_or("`plugin` is required.")?;
                let r = boardit_recipes::plugins::find(&self.data_dir, &id)
                    .ok_or_else(|| format!("No plugin {id}. See plugin_list."))?;
                if r.stream {
                    return Err(
                        "This plugin streams its output; run it from the BoardIt window.".into(),
                    );
                }
                let params = args
                    .get("params")
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default();
                boardit_recipes::render(r, &params)?;
                let what = r
                    .params
                    .iter()
                    .filter_map(|x| params.get(x.name).map(|v| format!("{}={v}", x.name)))
                    .collect::<Vec<_>>()
                    .join(" ");
                self.confirm(client, name, &p.name, format!("{id} {what}"))
                    .await?;
                let sess = self.session(p).await?;
                let out = boardit_recipes::run_once(&sess, r, &params, None)
                    .await
                    .map_err(|e| e.to_string())?;
                match out.value.get("text").and_then(Value::as_str) {
                    Some(t) if out.value.as_object().is_some_and(|o| o.len() == 1) => {
                        text(cut(t, 65536))
                    }
                    _ => json_out(&out.value),
                }
            }
            "run_command" => {
                let cmd = s(args, "command").ok_or("`command` is required.")?;
                let timeout = n(args, "timeout_s").unwrap_or(30).clamp(1, 300);
                self.confirm(client, name, &p.name, format!("$ {cmd}"))
                    .await?;
                let sess = self.session(p).await?;
                let out = tokio::time::timeout(Duration::from_secs(timeout), sess.exec(&cmd))
                    .await
                    .map_err(|_| format!("The command did not finish in {timeout} s."))?
                    .map_err(|e| e.to_string())?;
                json_out(&json!({
                    "exitCode": out.exit_status,
                    "stdout": cut(&out.stdout, 65536),
                    "stderr": cut(&out.stderr, 16384),
                }))
            }
            "telemetry_history" => {
                use boardit_core::history;
                let secs = n(args, "seconds").unwrap_or(3600).clamp(60, 86400);
                let points = n(args, "points").unwrap_or(60).clamp(10, 500) as usize;
                let file = history::file(&self.data_dir, &p.id);
                let all = history::read(&file, history::now_s().saturating_sub(secs));
                json_out(&json!({
                    "samples": history::downsample(&all, points),
                    "note": "t is unix seconds; temp °C; cpu and mem percent; uv = under-voltage; thr = throttled.",
                }))
            }
            "snippets_list" => json_out(&json!({"snippets": self.snippets(&p.id)})),
            "snippets_run" => {
                let want = s(args, "name").ok_or("`name` is required.")?;
                let sn = self
                    .snippets(&p.id)
                    .into_iter()
                    .find(|x| x["name"].as_str() == Some(want.as_str()))
                    .ok_or_else(|| format!("No snippet named {want:?} for this board."))?;
                let cmd = sn["command"].as_str().unwrap_or_default().to_owned();
                self.confirm(client, name, &p.name, format!("{want}: $ {cmd}"))
                    .await?;
                let sess = self.session(p).await?;
                let out = tokio::time::timeout(Duration::from_secs(60), sess.exec(&cmd))
                    .await
                    .map_err(|_| "The command did not finish in 60 s.".to_owned())?
                    .map_err(|e| e.to_string())?;
                json_out(&json!({
                    "exitCode": out.exit_status,
                    "stdout": cut(&out.stdout, 65536),
                    "stderr": cut(&out.stderr, 16384),
                }))
            }
            "board_status" => {
                let sess = self.session(p).await?;
                let out = sess
                    .exec(boardit_telemetry::SCRIPT)
                    .await
                    .map_err(|e| e.to_string())?;
                let t = boardit_telemetry::parse(&out.stdout);
                json_out(&serde_json::to_value(t).unwrap_or_default())
            }
            "list_files" => {
                let sess = self.session(p).await?;
                let sftp = sess.sftp().await.map_err(|e| e.to_string())?;
                let dir = match s(args, "path") {
                    Some(d) => d,
                    None => boardit_ssh::files::home(&sftp)
                        .await
                        .map_err(|e| e.to_string())?,
                };
                let list = boardit_ssh::files::list(&sftp, &dir)
                    .await
                    .map_err(|e| e.to_string())?;
                json_out(&json!({"path": dir, "entries": list}))
            }
            "read_file" => {
                let path = s(args, "path").ok_or("`path` is required.")?;
                let max = n(args, "max_bytes").unwrap_or(65536).clamp(1, 1 << 20);
                let sess = self.session(p).await?;
                let cmd = format!(
                    "f={}; [ -f \"$f\" ] || {{ echo 'not a file' >&2; exit 2; }}; \
                     stat -L -c %s \"$f\"; head -c {max} -- \"$f\" | base64 -w0",
                    sh_quote(&path)
                );
                let out = sess.exec(&cmd).await.map_err(|e| e.to_string())?;
                if out.exit_status != Some(0) {
                    return Err(format!("Cannot read {path}: {}", out.stderr.trim()));
                }
                let (size, b64) = out.stdout.split_once('\n').unwrap_or(("0", ""));
                let bytes = boardit_gpio::base64_decode(b64.trim()).unwrap_or_default();
                let size: u64 = size.trim().parse().unwrap_or(0);
                let note = if size > max {
                    format!("\n… [file is {size} bytes, first {max} shown]")
                } else {
                    String::new()
                };
                match String::from_utf8(bytes) {
                    Ok(t) => text(t + &note),
                    Err(e) => json_out(&json!({
                        "binary": true,
                        "size": size,
                        "base64": boardit_gpio::base64_encode(e.as_bytes()),
                    })),
                }
            }
            "write_file" => {
                let path = s(args, "path").ok_or("`path` is required.")?;
                let content = s(args, "content").ok_or("`content` is required.")?;
                if content.len() > 262_144 {
                    return Err("Content is over 256 KiB.".into());
                }
                let preview: String = content.chars().take(400).collect();
                self.confirm(
                    client,
                    name,
                    &p.name,
                    format!("write {} bytes to {path}:\n{preview}", content.len()),
                )
                .await?;
                let sess = self.session(p).await?;
                let sftp = sess.sftp().await.map_err(|e| e.to_string())?;
                let tmp =
                    std::env::temp_dir().join(format!("boardit-agent-{}", bridge::new_token()));
                std::fs::write(&tmp, content.as_bytes()).map_err(|e| e.to_string())?;
                let r = boardit_ssh::files::upload(&sftp, &tmp, &path, |_, _| {}).await;
                let _ = std::fs::remove_file(&tmp);
                let n = r.map_err(|e| e.to_string())?;
                text(format!("Wrote {n} bytes to {path}."))
            }
            "wol_send" => {
                let mac = p
                    .mac
                    .map(|m| m.to_string())
                    .ok_or("BoardIt does not know this board's MAC address yet.")?;
                boardit_core::wol::wake(&mac).map_err(|e| e.to_string())?;
                text(format!("Sent the Wake-on-LAN packet to {mac}."))
            }
            "deploy_binary" => {
                let local = s(args, "local_path").ok_or("`local_path` is required.")?;
                let remote = s(args, "remote_path").ok_or("`remote_path` is required.")?;
                let meta = std::fs::metadata(&local).map_err(|e| format!("{local}: {e}"))?;
                if !meta.is_file() {
                    return Err(format!("{local} is not a file."));
                }
                self.confirm(
                    client,
                    name,
                    &p.name,
                    format!(
                        "copy {local} ({} bytes) to {remote} and make it executable",
                        meta.len()
                    ),
                )
                .await?;
                let sess = self.session(p).await?;
                let sftp = sess.sftp().await.map_err(|e| e.to_string())?;
                // SFTP paths without a leading slash start in the home folder.
                let sftp_path = remote.strip_prefix("~/").unwrap_or(&remote).to_owned();
                let n = boardit_ssh::files::upload(
                    &sftp,
                    std::path::Path::new(&local),
                    &sftp_path,
                    |_, _| {},
                )
                .await
                .map_err(|e| e.to_string())?;
                let path = match remote.strip_prefix("~/") {
                    Some(rest) => format!("\"$HOME\"/{}", sh_quote(rest)),
                    None => sh_quote(&remote),
                };
                let o = sess
                    .exec(&format!(
                        "chmod 755 {path} && file -b {path} 2>/dev/null | cut -c1-120"
                    ))
                    .await
                    .map_err(|e| e.to_string())?;
                text(format!("Copied {n} bytes to {remote}. {}", o.stdout.trim()))
            }
            "delete_file" => {
                let path = s(args, "path").ok_or("`path` is required.")?;
                self.confirm(client, name, &p.name, format!("delete {path}"))
                    .await?;
                let sess = self.session(p).await?;
                let sftp = sess.sftp().await.map_err(|e| e.to_string())?;
                boardit_ssh::files::remove(&sftp, &path)
                    .await
                    .map_err(|e| e.to_string())?;
                text(format!("Deleted {path}."))
            }
            "screenshot" => {
                let scale = args
                    .get("scale")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.5)
                    .clamp(0.1, 1.0);
                let sess = self.session(p).await?;
                let cmd = format!(
                    "export XDG_RUNTIME_DIR=\"${{XDG_RUNTIME_DIR:-/run/user/$(id -u)}}\"; \
                     w=\"${{WAYLAND_DISPLAY:-$(ls \"$XDG_RUNTIME_DIR\" 2>/dev/null | grep -m1 '^wayland-[0-9]*$')}}\"; \
                     [ -n \"$w\" ] || {{ echo 'no Wayland desktop is running' >&2; exit 3; }}; \
                     command -v grim >/dev/null || {{ echo 'grim is not installed' >&2; exit 4; }}; \
                     export WAYLAND_DISPLAY=\"$w\"; t=$(mktemp); \
                     if grim -s {scale:.2} -t jpeg -q 70 \"$t\" 2>/dev/null; then echo jpeg; \
                     else grim -s {scale:.2} -t png -l 9 \"$t\" && echo png; fi; \
                     base64 -w0 \"$t\"; rm -f \"$t\""
                );
                let out = sess.exec(&cmd).await.map_err(|e| e.to_string())?;
                let (kind, data) = out.stdout.split_once('\n').unwrap_or(("", ""));
                if out.exit_status != Some(0) || data.trim().is_empty() {
                    return Err(format!("No screenshot: {}", out.stderr.trim()));
                }
                Ok(vec![Content::Image {
                    data: data.trim().to_owned(),
                    mime: if kind == "jpeg" {
                        "image/jpeg"
                    } else {
                        "image/png"
                    },
                }])
            }
            "gpio_pins" | "gpio_read" => {
                let sess = self.session(p).await?;
                let replies = gpio(&sess, &[Request::State], Duration::ZERO).await?;
                let state = replies
                    .first()
                    .and_then(|r| r.get("state"))
                    .cloned()
                    .unwrap_or_default();
                if name == "gpio_pins" {
                    return json_out(&state);
                }
                let pin = n(args, "pin").ok_or("`pin` is required.")?;
                let found = state
                    .get("pins")
                    .and_then(Value::as_array)
                    .and_then(|ps| {
                        ps.iter()
                            .find(|x| x.get("pin").and_then(Value::as_u64) == Some(pin))
                    })
                    .cloned()
                    .ok_or("Not a header GPIO (BCM 0-27).")?;
                json_out(&found)
            }
            "gpio_write" => {
                let pin = n(args, "pin").ok_or("`pin` is required.")?;
                let value = n(args, "value").ok_or("`value` is required.")?;
                let secs = n(args, "seconds").unwrap_or(3).clamp(1, 30);
                if !(2..=27).contains(&pin) || value > 1 {
                    return Err("pin must be 2-27 and value 0 or 1.".into());
                }
                self.confirm(
                    client,
                    name,
                    &p.name,
                    format!(
                        "GPIO{pin} → {} for {secs} s, then back to input",
                        if value == 1 { "HIGH (3.3 V)" } else { "LOW" }
                    ),
                )
                .await?;
                let sess = self.session(p).await?;
                let req = Request::Output {
                    pin: pin as u8,
                    value: Some(value as u8),
                    timeout: secs as u32,
                };
                let replies = gpio(&sess, &[req], Duration::from_secs(secs)).await?;
                let r = replies.first().cloned().unwrap_or_default();
                if r.get("ok").and_then(Value::as_bool) == Some(true) {
                    text(format!(
                        "GPIO{pin} was {} for {secs} s and is an input again.",
                        if value == 1 { "HIGH" } else { "LOW" }
                    ))
                } else {
                    let code = r.get("error").and_then(Value::as_str).unwrap_or("error");
                    Err(boardit_gpio::safety::explain_error(code))
                }
            }
            "i2c_scan" => {
                let bus = n(args, "bus").unwrap_or(1) as u8;
                let sess = self.session(p).await?;
                let replies = gpio(&sess, &[Request::I2cScan { bus }], Duration::ZERO).await?;
                let mut r = replies.first().cloned().unwrap_or_default();
                if let Some(found) = r.get("found").and_then(Value::as_array).cloned() {
                    let named: Vec<Value> = found
                        .iter()
                        .filter_map(Value::as_u64)
                        .map(|a| {
                            json!({
                                "address": format!("0x{a:02x}"),
                                "maybe": boardit_gpio::i2c::candidates(a as u8),
                            })
                        })
                        .collect();
                    r["found"] = Value::Array(named);
                }
                json_out(&r)
            }
            _ => {
                let r = boardit_recipes::by_mcp_name(name)
                    .ok_or_else(|| format!("Unknown tool {name}."))?;
                let params = args.as_object().cloned().unwrap_or_default();
                // Check the parameters before asking the user.
                boardit_recipes::render(r, &params)?;
                if r.risk != boardit_recipes::Risk::Read {
                    let what = r
                        .params
                        .iter()
                        .filter_map(|x| params.get(x.name).map(|v| format!("{}={v}", x.name)))
                        .collect::<Vec<_>>()
                        .join(" ");
                    let warn = if r.drops_connection {
                        " (the board will drop off the network for a while)"
                    } else {
                        ""
                    };
                    self.confirm(client, name, &p.name, format!("{name} {what}{warn}"))
                        .await?;
                }
                let sess = self.session(p).await?;
                let out = boardit_recipes::run_once(&sess, r, &params, None)
                    .await
                    .map_err(|e| match e {
                        boardit_recipes::RunError::NeedsPassword => {
                            "sudo on this board needs a password, which agents cannot give. \
The user can run this from BoardIt, or allow passwordless sudo on the board."
                                .to_owned()
                        }
                        other => other.to_string(),
                    })?;
                if r.drops_connection {
                    self.forget(&p.id).await;
                }
                if let Some(jpeg) = out.value.get("jpeg").and_then(Value::as_str) {
                    return Ok(vec![Content::Image {
                        data: jpeg.to_owned(),
                        mime: "image/jpeg",
                    }]);
                }
                match out.value.get("text").and_then(Value::as_str) {
                    Some(t) if out.value.as_object().is_some_and(|o| o.len() == 1) => {
                        text(cut(t, 65536))
                    }
                    _ => json_out(&out.value),
                }
            }
        }
    }
}

/// Start the GPIO helper on the board, send `requests`, keep it running for `hold`
/// (outputs stay on), then close its stdin: the helper sets every line back to input.
async fn gpio(sess: &Session, requests: &[Request], hold: Duration) -> Result<Vec<Value>, String> {
    let (mut reader, writer) = sess
        .exec_stream(&boardit_gpio::launch_command())
        .await
        .map_err(|e| e.to_string())?;
    let mut buf: Vec<u8> = Vec::new();
    let next_line = async |reader: &mut boardit_ssh::StreamReader,
                           buf: &mut Vec<u8>,
                           limit: Duration|
           -> Result<Value, String> {
        let deadline = tokio::time::Instant::now() + limit;
        loop {
            if let Some(i) = buf.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = buf.drain(..=i).collect();
                if let Ok(v) = serde_json::from_slice::<Value>(&line) {
                    return Ok(v);
                }
                continue;
            }
            match tokio::time::timeout_at(deadline, reader.next()).await {
                Err(_) => return Err("The GPIO helper on the board did not answer.".into()),
                Ok(StreamEvent::Stdout(d)) => buf.extend_from_slice(&d),
                Ok(StreamEvent::Stderr(_)) => {}
                Ok(StreamEvent::Exit(_)) => {
                    return Err("The GPIO helper stopped (is python3-lgpio installed?).".into());
                }
            }
        }
    };
    loop {
        let v = next_line(&mut reader, &mut buf, Duration::from_secs(10)).await?;
        if v.get("t").and_then(Value::as_str) == Some("hello") {
            if v.get("lgpio").and_then(Value::as_bool) == Some(false) {
                writer.close().await;
                return Err("python3-lgpio is not installed on the board.".into());
            }
            break;
        }
    }
    let mut replies = Vec::new();
    for (i, req) in requests.iter().enumerate() {
        let id = i as u64 + 1;
        let line = encode(id, req) + "\n";
        writer
            .write(line.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
        loop {
            let v = next_line(&mut reader, &mut buf, Duration::from_secs(15)).await?;
            if v.get("t").and_then(Value::as_str) == Some("reply")
                && v.get("id").and_then(Value::as_u64) == Some(id)
            {
                replies.push(v);
                break;
            }
        }
    }
    if !hold.is_zero() {
        // Keep the helper's watchdog fed while the output is on.
        let end = tokio::time::Instant::now() + hold;
        while tokio::time::Instant::now() < end {
            let _ = writer
                .write((encode(999_999, &Request::Ping) + "\n").as_bytes())
                .await;
            tokio::time::sleep_until(end.min(tokio::time::Instant::now() + Duration::from_secs(5)))
                .await;
        }
    }
    writer.close().await;
    Ok(replies)
}

pub fn need_of(name: &str) -> Option<Need> {
    definitions()
        .into_iter()
        .find(|t| t.name == name)
        .map(|t| t.need)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_names_its_board() {
        for t in definitions() {
            assert!(t.params.get("type").is_some(), "{}", t.name);
            if !["list_boards", "plugin_list", "project_list"].contains(&t.name) {
                let req = t.params["required"].as_array().unwrap();
                assert!(req.iter().any(|r| r == "board"), "{}", t.name);
            }
        }
    }

    #[test]
    fn risky_tools_need_a_switch() {
        assert_eq!(need_of("run_command"), Some(Need::Command));
        assert_eq!(need_of("write_file"), Some(Need::FileWrite));
        assert_eq!(need_of("delete_file"), Some(Need::FileWrite));
        assert_eq!(need_of("gpio_write"), Some(Need::GpioWrite));
        assert_eq!(need_of("gpio_read"), Some(Need::Read));
        assert_eq!(need_of("services_list"), Some(Need::Read));
        assert_eq!(need_of("service_action"), Some(Need::Command));
        assert_eq!(need_of("reboot"), Some(Need::Command));
    }

    #[test]
    fn quoting_survives_quotes() {
        assert_eq!(sh_quote("a'b"), "'a'\\''b'");
        assert_eq!(cut("абв", 3), "а\n… [4 more bytes cut]");
    }

    #[tokio::test]
    async fn everything_is_refused_while_agents_are_off() {
        let dir = std::env::temp_dir().join(format!("boardit-mcp-off-{}", bridge::new_token()));
        let ctx = Ctx::new(dir.clone());
        let (r, _) = ctx.call("list_boards", &json!({}), "test").await;
        assert!(r.err().unwrap().contains("turned off"));
        let mut st = Settings::default();
        st.agents.enabled = true;
        st.save(&dir).unwrap();
        let (r, _) = ctx
            .call("run_command", &json!({"board": "x", "command": "ls"}), "t")
            .await;
        assert!(
            r.err()
                .unwrap()
                .contains("not allowed agents running commands")
        );
        let (r, _) = ctx
            .call("board_status", &json!({"board": "nope"}), "t")
            .await;
        assert!(r.err().unwrap().contains("No saved board"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
