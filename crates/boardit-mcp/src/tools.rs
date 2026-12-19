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
            description: "List the boards the user saved in BoardIt and allowed for agents: Raspberry Pi, Jetson, other single-board computers and Linux machines, with the model and the features each one has when it is known.",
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
        Tool {
            name: "esp_list",
            description: "ESP microcontrollers: serial ports of this computer that are an ESP or its USB adapter (CP210x, CH340, FTDI), and ESPHome, Arduino OTA and Tasmota devices on the network.",
            need: Need::Read,
            params: json!({"type": "object", "properties": {}}),
        },
        Tool {
            name: "esp_info",
            description: "Chip, revision, flash size and MAC of the ESP on a serial port. Resets it into its bootloader and back (the program restarts), so the user confirms in BoardIt.",
            need: Need::Read,
            params: schema(json!({"port": {"type": "string"}}), &["port"]),
        },
        Tool {
            name: "esp_monitor_tail",
            description: "What the ESP on a serial port prints for a few seconds (its serial log), with crashes (Guru Meditation, backtrace addresses) picked out. Fails while the port is open in BoardIt.",
            need: Need::Read,
            params: schema(
                json!({
                    "port": {"type": "string"},
                    "seconds": {"type": "integer", "minimum": 1, "maximum": 30},
                    "baud": {"type": "integer", "minimum": 300, "maximum": 2000000}
                }),
                &["port"],
            ),
        },
        Tool {
            name: "esp_files",
            description: "Files on an ESP running MicroPython (path default /). Stops the running program (Ctrl-C) to reach the REPL, so the user confirms in BoardIt.",
            need: Need::Read,
            params: schema(
                json!({"port": {"type": "string"}, "path": {"type": "string"}}),
                &["port"],
            ),
        },
        Tool {
            name: "esp_repl_exec",
            description: "Run MicroPython code on an ESP through its raw REPL and return what it printed. Needs the user's permission for commands and a confirmation in BoardIt. Never drive the ESP's flash pins (ESP32 GPIO 6-11).",
            need: Need::Command,
            params: schema(
                json!({"port": {"type": "string"}, "code": {"type": "string"}}),
                &["port", "code"],
            ),
        },
        Tool {
            name: "esp_flash",
            description: "Write a firmware file from this computer to an ESP's flash at an address (0x0 or 0x1000 for a merged image with the bootloader, 0x10000 for an application alone). The image must be built for the connected chip. Needs the user's permission for commands and a confirmation in BoardIt.",
            need: Need::Command,
            params: schema(
                json!({
                    "port": {"type": "string"},
                    "file": {"type": "string", "description": "Path of the .bin on this computer"},
                    "address": {"type": "string", "description": "Flash address, e.g. 0x10000"}
                }),
                &["port", "file", "address"],
            ),
        },
        Tool {
            name: "system_list",
            description: "Systems built on BoardIt's System canvas (a product made of boards, microcontrollers, parts and links), the ready templates, and the parts library (ids, pins, I2C addresses). Start here before building or changing a system.",
            need: Need::Read,
            params: schema(json!({"parts": {"type": "boolean", "description": "Include every part with its pins"}}), &[]),
        },
        Tool {
            name: "system_get",
            description: "One system: its nodes, wires (node.pin to node.pin), links (USB, Wi-Fi, Bluetooth, MQTT, Ethernet, UART), rules, and the result of its checks.",
            need: Need::Read,
            params: schema(json!({"file": {"type": "string"}}), &["file"]),
        },
        Tool {
            name: "system_new",
            description: "Create a system on the canvas, empty or from a template (weather-station, smart-relay, watering, alarm, greenhouse, thermostat, water-tank, autolight, door, rfid-lock, gas, traffic-light, night-light, scale, robot, stepper, power-meter, air-quality, temp-logger). Returns its file name. Systems live in BoardIt's own folder; nothing reaches a board.",
            need: Need::Read,
            params: schema(json!({"name": {"type": "string"}, "template": {"type": "string"}}), &["name"]),
        },
        Tool {
            name: "system_add_node",
            description: "Add a board, microcontroller, part or service to a system (part id from system_list). Returns the node id (n1, n2…).",
            need: Need::Read,
            params: schema(
                json!({
                    "file": {"type": "string"},
                    "part": {"type": "string"},
                    "label": {"type": "string"},
                    "x": {"type": "number"}, "y": {"type": "number"},
                    "props": {"type": "object", "description": "e.g. {\"address\": 119} for an I2C address, {\"activeLow\": true} for a relay"}
                }),
                &["file", "part"],
            ),
        },
        Tool {
            name: "system_connect",
            description: "Wire two pins (a and b as node.pin, e.g. n2.SIG and n1.GPIO17), or link two nodes with `kind` usb, wifi, bluetooth, mqtt, ethernet or uart (a and b are node ids). Run system_check afterwards: it catches 5 V on 3.3 V pins, shorts, missing grounds, I2C conflicts and current limits.",
            need: Need::Read,
            params: schema(
                json!({
                    "file": {"type": "string"},
                    "a": {"type": "string"}, "b": {"type": "string"},
                    "kind": {"type": "string", "enum": ["wire", "usb", "wifi", "bluetooth", "mqtt", "ethernet", "uart"]}
                }),
                &["file", "a", "b"],
            ),
        },
        Tool {
            name: "system_add_rule",
            description: "Add a behaviour rule to a controller node: when (kind start | pin {pin, edge rising/falling/change} | every {ms} | mqtt {topic, payload} | sensor {sensor, quantity, above, below} | message {payload}) then a list of actions (set {pin, level, afterMs} | toggle {pin} | publish {topic, payload} | send {to, payload} | value {target, value} | log {text}). The emulator runs these rules and the code generator turns them into programs.",
            need: Need::Read,
            params: schema(
                json!({
                    "file": {"type": "string"},
                    "node": {"type": "string"},
                    "name": {"type": "string"},
                    "when": {"type": "object"},
                    "then": {"type": "array", "items": {"type": "object"}}
                }),
                &["file", "node", "when", "then"],
            ),
        },
        Tool {
            name: "system_remove",
            description: "Remove a node (with its wires, links and rules), a wire, a link or a rule from a system by its id.",
            need: Need::Read,
            params: schema(json!({"file": {"type": "string"}, "id": {"type": "string"}}), &["file", "id"]),
        },
        Tool {
            name: "system_check",
            description: "Check a system's wiring and power: voltages on pins, shorts, outputs fighting, grounds, I2C pins and addresses, pin and supply currents, battery time, ESP flash and strapping pins, rules. Errors mean real hardware would be damaged or not work.",
            need: Need::Read,
            params: schema(json!({"file": {"type": "string"}}), &["file"]),
        },
        Tool {
            name: "system_simulate",
            description: "Run a system in the emulator: levels travel along wires, rules fire, MQTT and messages go over links. `events` are inputs at times: {atMs, node, input: press|release|motion|<sensor quantity>, value}. Returns the timeline and the final state of every part (LED on, relay closed, pump running…).",
            need: Need::Read,
            params: schema(
                json!({
                    "file": {"type": "string"},
                    "events": {"type": "array", "items": {"type": "object"}},
                    "durationMs": {"type": "integer", "minimum": 0, "maximum": 600000}
                }),
                &["file"],
            ),
        },
        Tool {
            name: "system_code",
            description: "The program for each controller of a system (or one `node`), from its wiring and rules: Python/gpiozero for a Raspberry Pi, MicroPython for an ESP or a Pico, an Arduino sketch. A program the user (or system_code_set) edited by hand comes back as `code` with `edited: true`; `generated` is what the canvas makes, and `stale: true` means the wiring or rules changed since the edit. Nothing is uploaded.",
            need: Need::Read,
            params: schema(json!({"file": {"type": "string"}, "node": {"type": "string"}}), &["file"]),
        },
        Tool {
            name: "system_code_set",
            description: "Replace a controller's program with your own text (kept in the system and used by Deploy all), or pass an empty `code` to go back to the generated program. Nothing is uploaded.",
            need: Need::Read,
            params: schema(
                json!({"file": {"type": "string"}, "node": {"type": "string"}, "code": {"type": "string"}}),
                &["file", "node", "code"],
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
        if name.starts_with("system_") {
            return (self.system(name, args), s(args, "file").unwrap_or_default());
        }
        if name.starts_with("esp_") {
            let port = s(args, "port").unwrap_or_default();
            return (self.esp(name, args, client).await, port);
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
                    // What the board was on its last connection; null until BoardIt saw it.
                    "board": p.board.as_ref().map(|b| json!({
                        "model": b.label,
                        "family": b.family,
                        "capabilities": b.capabilities,
                    })),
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

    /// System canvas tools: they work on files in BoardIt's own folder, never on a board.
    fn system(&self, name: &str, args: &Value) -> ToolResult {
        use boardit_system::{check, codegen, edit, model::LinkKind, sim, store, templates};
        let dir = &self.data_dir;
        let (lib, _) = edit::library(dir);
        if name == "system_list" {
            let parts: Vec<Value> = lib
                .iter()
                .map(|p| {
                    if args.get("parts").and_then(Value::as_bool).unwrap_or(false) {
                        serde_json::to_value(p).unwrap_or_default()
                    } else {
                        json!({"id": p.id, "name": p.name, "category": p.category, "i2c": p.i2c})
                    }
                })
                .collect();
            return json_out(&json!({
                "systems": store::list(dir),
                "templates": templates::list(),
                "parts": parts,
            }));
        }
        if name == "system_new" {
            let title = s(args, "name").ok_or("`name` is required")?;
            let mut sys = match s(args, "template") {
                Some(t) => templates::get(&t).ok_or(format!("no template \"{t}\""))?,
                None => boardit_system::System::new(&title),
            };
            sys.name = title.clone();
            let file = store::new_file(dir, &title);
            store::save(dir, &file, &sys)?;
            return json_out(&json!({"file": file}));
        }
        let file = s(args, "file").ok_or("`file` is required: see system_list")?;
        let mut sys = store::load(dir, &file)?;
        let changed = |sys: &boardit_system::System, out: Value| -> ToolResult {
            store::save(dir, &file, sys)?;
            json_out(&out)
        };
        match name {
            "system_get" => json_out(&json!({"system": sys, "checks": check::run(&sys, &lib)})),
            "system_check" => {
                let found = check::run(&sys, &lib);
                let errors = found
                    .iter()
                    .filter(|f| f.level == check::Level::Error)
                    .count();
                json_out(&json!({"errors": errors, "findings": found}))
            }
            "system_add_node" => {
                let part = s(args, "part").ok_or("`part` is required")?;
                let at = args
                    .get("x")
                    .and_then(Value::as_f64)
                    .zip(args.get("y").and_then(Value::as_f64));
                let id = edit::add_node(
                    &mut sys,
                    &lib,
                    &part,
                    s(args, "label").as_deref(),
                    at,
                    args.get("props"),
                )?;
                changed(&sys, json!({"node": id}))
            }
            "system_connect" => {
                let (a, b) = (
                    s(args, "a").ok_or("`a` is required")?,
                    s(args, "b").ok_or("`b` is required")?,
                );
                let kind = s(args, "kind").unwrap_or_else(|| "wire".into());
                let id = if kind == "wire" {
                    edit::wire(&mut sys, &lib, &a, &b)?
                } else {
                    let k: LinkKind = serde_json::from_value(json!(kind))
                        .map_err(|_| format!("unknown link kind {kind}"))?;
                    edit::link(&mut sys, k, &a, &b, "")?
                };
                changed(&sys, json!({"id": id}))
            }
            "system_add_rule" => {
                let id = edit::rule(&mut sys, args)?;
                changed(&sys, json!({"rule": id}))
            }
            "system_remove" => {
                let id = s(args, "id").ok_or("`id` is required")?;
                let before = (
                    sys.nodes.len(),
                    sys.wires.len(),
                    sys.links.len(),
                    sys.rules.len(),
                );
                sys.remove_node(&id);
                sys.wires.retain(|w| w.id != id);
                sys.links.retain(|l| l.id != id);
                sys.rules.retain(|r| r.id != id);
                if before
                    == (
                        sys.nodes.len(),
                        sys.wires.len(),
                        sys.links.len(),
                        sys.rules.len(),
                    )
                {
                    return Err(format!("nothing with id \"{id}\" in this system"));
                }
                changed(&sys, json!({"removed": id}))
            }
            "system_simulate" => {
                let events: Vec<sim::ScriptEvent> = match args.get("events") {
                    Some(v) => {
                        serde_json::from_value(v.clone()).map_err(|e| format!("bad events: {e}"))?
                    }
                    None => Vec::new(),
                };
                let ms = n(args, "durationMs").unwrap_or(5000).min(600_000);
                let (timeline, state) = sim::run_script(sys, lib, &events, ms);
                json_out(&json!({"timeline": timeline, "state": state}))
            }
            "system_code" => {
                let mut progs = codegen::generate_all(&sys, &lib);
                if let Some(node) = s(args, "node") {
                    progs.retain(|p| p.node == node);
                    if progs.is_empty() {
                        codegen::generate(&sys, &lib, &node)?;
                    }
                }
                json_out(&json!({"programs": progs}))
            }
            "system_code_set" => {
                let node = s(args, "node").ok_or("`node` is required")?;
                let code = s(args, "code").unwrap_or_default();
                let prog = codegen::generate(&sys, &lib, &node)?;
                if code.trim().is_empty() || code == prog.generated {
                    sys.code.remove(&node);
                } else {
                    let base = sys
                        .code
                        .get(&node)
                        .map(|e| e.base.clone())
                        .filter(|b| !b.is_empty())
                        .unwrap_or(prog.generated);
                    sys.code.insert(
                        node.clone(),
                        boardit_system::model::CodeEdit { text: code, base },
                    );
                }
                changed(
                    &sys,
                    json!({"node": node, "edited": sys.code.contains_key(&node)}),
                )
            }
            _ => Err(format!("unknown tool {name}")),
        }
    }

    /// ESP tools: they open the serial port themselves (a port BoardIt holds is busy).
    async fn esp(&self, name: &str, args: &Value, client: &str) -> ToolResult {
        use std::time::Duration;
        let blocking = |f: Box<dyn FnOnce() -> ToolResult + Send>| async move {
            tokio::task::spawn_blocking(f)
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
        };
        if name == "esp_list" {
            return blocking(Box::new(|| {
                let net = boardit_esp::net::browse(Duration::from_secs(2)).unwrap_or_default();
                json_out(&json!({"ports": boardit_esp::ports::list(), "network": net}))
            }))
            .await;
        }
        let port = s(args, "port").ok_or("`port` is required: see esp_list.")?;
        match name {
            "esp_info" => {
                self.confirm(
                    client,
                    name,
                    &port,
                    format!("Reset the ESP on {port} into its bootloader to read the chip. Its program restarts."),
                )
                .await?;
                blocking(Box::new(move || {
                    let i = boardit_esp::flash::info(&port).map_err(|e| e.to_string())?;
                    json_out(&serde_json::to_value(i).unwrap_or_default())
                }))
                .await
            }
            "esp_monitor_tail" => {
                let secs = args
                    .get("seconds")
                    .and_then(Value::as_u64)
                    .unwrap_or(5)
                    .clamp(1, 30);
                let baud = args.get("baud").and_then(Value::as_u64).unwrap_or(115_200) as u32;
                blocking(Box::new(move || {
                    let log = boardit_esp::ports::read_for(&port, baud, Duration::from_secs(secs))
                        .map_err(|e| format!("{port}: {e} (is it open in BoardIt?)"))?;
                    let crashes = boardit_esp::panic::find(&log);
                    json_out(&json!({"log": log, "crashes": crashes}))
                }))
                .await
            }
            "esp_files" => {
                let path = s(args, "path").unwrap_or_else(|| "/".into());
                self.confirm(
                    client,
                    name,
                    &port,
                    format!("List {path} on the ESP on {port}. This stops its running MicroPython program."),
                )
                .await?;
                blocking(Box::new(move || {
                    let out = esp_repl(&port, &boardit_esp::repl::list_code(&path))?;
                    json_out(&json!({"path": path, "entries": boardit_esp::repl::parse_list(&out)}))
                }))
                .await
            }
            "esp_repl_exec" => {
                let code = s(args, "code").ok_or("`code` is required.")?;
                self.confirm(
                    client,
                    name,
                    &port,
                    format!("Run this MicroPython code on the ESP on {port}:\n{code}"),
                )
                .await?;
                blocking(Box::new(move || text(esp_repl(&port, &code)?))).await
            }
            "esp_flash" => {
                let file = s(args, "file").ok_or("`file` is required.")?;
                let addr_text = s(args, "address").ok_or("`address` is required.")?;
                let addr = u32::from_str_radix(addr_text.trim_start_matches("0x"), 16)
                    .map_err(|_| format!("Bad address {addr_text}: use hex like 0x10000."))?;
                let data = std::fs::read(&file).map_err(|e| format!("{file}: {e}"))?;
                if boardit_esp::image::chip_of(&data).is_none() {
                    return Err(format!("{file} is not an ESP firmware image."));
                }
                self.confirm(
                    client,
                    name,
                    &port,
                    format!("Write {file} ({} bytes) to the ESP on {port} at 0x{addr:x}. What was there is overwritten.", data.len()),
                )
                .await?;
                blocking(Box::new(move || {
                    let i = boardit_esp::flash::write(&port, addr, &data, &mut |_| {})
                        .map_err(|e| e.to_string())?;
                    text(format!(
                        "Written to the {} on {port}; it restarted.",
                        i.name
                    ))
                }))
                .await
            }
            _ => Err(format!("Unknown tool {name}.")),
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

/// Run MicroPython code on the ESP on `port` and leave its REPL friendly again.
fn esp_repl(port: &str, code: &str) -> Result<String, String> {
    let p = boardit_esp::ports::open_quiet(port, 115_200)
        .map_err(|e| format!("{port}: {e} (is it open in BoardIt?)"))?;
    let mut r = boardit_esp::repl::Repl::new(p);
    let out = r
        .exec(code, std::time::Duration::from_secs(20))
        .map_err(|e| e.to_string());
    let _ = r.exit();
    Ok(out?.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_names_its_board() {
        for t in definitions() {
            assert!(t.params.get("type").is_some(), "{}", t.name);
            let local = t.name.starts_with("esp_") || t.name.starts_with("system_");
            if !local && !["list_boards", "plugin_list", "project_list"].contains(&t.name) {
                let req = t.params["required"].as_array().unwrap();
                assert!(req.iter().any(|r| r == "board"), "{}", t.name);
            }
        }
    }

    #[test]
    fn local_tools_have_their_required_fields() {
        for t in definitions()
            .iter()
            .filter(|t| t.name.starts_with("system_") || t.name.starts_with("esp_"))
        {
            for r in t
                .params
                .get("required")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let r = r.as_str().unwrap();
                assert!(t.params["properties"].get(r).is_some(), "{}: {r}", t.name);
            }
        }
    }

    #[test]
    fn system_tools_build_and_run_a_system() {
        let dir = std::env::temp_dir().join(format!("boardit-mcp-sys-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ctx = Ctx::new(dir.clone());
        let out = |r: ToolResult| -> Value {
            match &r.unwrap()[0] {
                Content::Text(t) => serde_json::from_str(t).unwrap(),
                Content::Image { .. } => panic!("image"),
            }
        };
        let file = out(ctx.system(
            "system_new",
            &json!({"name": "Test", "template": "smart-relay"}),
        ))["file"]
            .as_str()
            .unwrap()
            .to_owned();
        let checks = out(ctx.system("system_check", &json!({"file": file})));
        assert_eq!(checks["errors"], 0);
        let led = out(ctx.system("system_add_node", &json!({"file": file, "part": "led"})))["node"]
            .as_str()
            .unwrap()
            .to_owned();
        assert_eq!(led, "n6");
        ctx.system(
            "system_connect",
            &json!({"file": file, "a": "n1.GPIO22", "b": "n1.5V-2"}),
        )
        .unwrap();
        let checks = out(ctx.system("system_check", &json!({"file": file})));
        assert!(checks["errors"].as_u64().unwrap() >= 1, "{checks}");
        let run = out(ctx.system(
            "system_simulate",
            &json!({"file": file, "events": [{"atMs": 100, "node": "n3", "input": "press"}], "durationMs": 300}),
        ));
        assert_eq!(run["state"]["nodes"]["n5"]["on"], json!(true));
        let code = out(ctx.system("system_code", &json!({"file": file, "node": "n2"})));
        assert!(
            code["programs"][0]["code"]
                .as_str()
                .unwrap()
                .contains("umqtt")
        );
        let _ = std::fs::remove_dir_all(&dir);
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
