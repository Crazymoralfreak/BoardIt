//! Plugins: the user's own board actions, as `plugins/<name>/plugin.json` in the data folder.
//!
//! A plugin is a recipe that BoardIt did not ship: a shell script run on the board with
//! typed, shell-quoted parameters. Plugins never run without the user's confirmation
//! (their risk is at least [`Risk::Change`]) and never see BoardIt's secrets: the script
//! gets only its parameters.
//!
//! ```json
//! { "title": "Blink a pin", "icon": "💡", "description": "…",
//!   "script": "run.sh", "output": "text", "risk": "change", "sudo": false, "stream": false,
//!   "params": [ { "name": "pin", "label": "GPIO", "kind": "int", "min": 2, "max": 27, "default": "17" } ] }
//! ```
//! `script` is a file next to `plugin.json` or the script itself (when it has a newline).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::{Kind, Param, Recipe, Risk};

pub const PREFIX: &str = "plugin:";
const MAX_SCRIPT: usize = 256 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    title: String,
    #[serde(default)]
    icon: String,
    #[serde(default)]
    description: String,
    script: String,
    #[serde(default)]
    output: String,
    #[serde(default)]
    risk: String,
    #[serde(default)]
    sudo: bool,
    #[serde(default)]
    stream: bool,
    #[serde(default)]
    timeout_s: Option<u32>,
    #[serde(default)]
    params: Vec<ManifestParam>,
}

#[derive(Deserialize)]
struct ManifestParam {
    name: String,
    #[serde(default)]
    label: String,
    kind: String,
    #[serde(default)]
    options: Vec<String>,
    #[serde(default)]
    min: Option<i64>,
    #[serde(default)]
    max: Option<i64>,
    #[serde(default)]
    default: Option<String>,
}

/// What the interface and agents see of a plugin.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginInfo {
    pub id: String,
    pub title: String,
    pub icon: String,
    pub description: String,
    /// `text` (default), `json` or `table` (JSON array of objects).
    pub output: String,
    pub labels: Vec<(String, String)>,
    pub recipe: &'static Recipe,
    pub dir: PathBuf,
}

#[derive(Clone, Debug, Serialize)]
pub struct PluginError {
    pub dir: String,
    pub error: String,
}

type Cache = HashMap<PathBuf, (SystemTime, SystemTime, PluginInfo)>;
static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

fn name_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-".contains(c))
}

fn param(p: ManifestParam) -> Result<Param, String> {
    if !name_ok(&p.name) {
        return Err(format!("bad parameter name {:?}", p.name));
    }
    let kind = match p.kind.as_str() {
        "choice" => {
            if p.options.is_empty() {
                return Err(format!("{}: choice needs options", p.name));
            }
            let opts: Vec<&'static str> = p.options.into_iter().map(leak).collect();
            Kind::Choice {
                options: Box::leak(opts.into_boxed_slice()),
            }
        }
        "name" => Kind::Name,
        "path" => Kind::Path,
        "int" => Kind::Int {
            min: p.min.unwrap_or(i64::MIN),
            max: p.max.unwrap_or(i64::MAX),
        },
        "text" => Kind::Text {
            max: p.max.map_or(1000, |m| m.clamp(1, 100_000) as usize),
        },
        other => return Err(format!("{}: unknown kind {other}", p.name)),
    };
    Ok(Param {
        name: leak(p.name),
        kind,
        default: p.default.map(leak),
    })
}

fn load_one(dir: &Path) -> Result<PluginInfo, String> {
    let name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_owned();
    if !name_ok(&name) {
        return Err("folder name may use only letters, digits, - and _".into());
    }
    let text = std::fs::read_to_string(dir.join("plugin.json")).map_err(|e| e.to_string())?;
    let m: Manifest = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let script = if m.script.contains('\n') {
        m.script
    } else {
        let file = dir.join(&m.script);
        if file.parent() != Some(dir) {
            return Err("script must be a file inside the plugin folder".into());
        }
        std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", m.script))?
    };
    if script.len() > MAX_SCRIPT {
        return Err("script is too big".into());
    }
    let risk = match m.risk.as_str() {
        "danger" => Risk::Danger,
        // Even a "read" plugin is code the user did not get from BoardIt: always confirmed.
        _ => Risk::Change,
    };
    let mut labels = Vec::new();
    let mut params = Vec::new();
    for p in m.params {
        labels.push((
            p.name.clone(),
            if p.label.is_empty() {
                p.name.clone()
            } else {
                p.label.clone()
            },
        ));
        params.push(param(p)?);
    }
    let id = format!("{PREFIX}{name}");
    let recipe: &'static Recipe = Box::leak(Box::new(Recipe {
        id: leak(id.clone()),
        risk,
        sudo: m.sudo,
        stream: m.stream,
        drops_connection: false,
        timeout_s: m
            .timeout_s
            .unwrap_or(if m.stream { 3600 } else { 120 })
            .clamp(5, 86_400),
        params: Box::leak(params.into_boxed_slice()),
        script: leak(script),
        mcp: None,
    }));
    let output = match m.output.as_str() {
        "json" | "table" => m.output,
        _ => "text".into(),
    };
    Ok(PluginInfo {
        id,
        title: m.title,
        icon: if m.icon.is_empty() {
            "⚙".into()
        } else {
            m.icon
        },
        description: m.description,
        output,
        labels,
        recipe,
        dir: dir.to_path_buf(),
    })
}

fn mtime(p: &Path) -> SystemTime {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH)
}

/// Every plugin in `<data_dir>/plugins`, and the folders that failed to load.
pub fn load(data_dir: &Path) -> (Vec<PluginInfo>, Vec<PluginError>) {
    let root = data_dir.join("plugins");
    let mut ok = Vec::new();
    let mut bad = Vec::new();
    let Ok(rd) = std::fs::read_dir(&root) else {
        return (ok, bad);
    };
    let mut dirs: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    let mut cache = CACHE.lock().unwrap_or_else(|p| p.into_inner());
    let cache = cache.get_or_insert_with(HashMap::new);
    for dir in dirs {
        let stamp = (mtime(&dir.join("plugin.json")), newest(&dir));
        if let Some((a, b, info)) = cache.get(&dir)
            && (*a, *b) == stamp
        {
            ok.push(info.clone());
            continue;
        }
        match load_one(&dir) {
            Ok(info) => {
                cache.insert(dir.clone(), (stamp.0, stamp.1, info.clone()));
                ok.push(info);
            }
            Err(error) => bad.push(PluginError {
                dir: dir.display().to_string(),
                error,
            }),
        }
    }
    (ok, bad)
}

fn newest(dir: &Path) -> SystemTime {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| mtime(&e.path()))
                .max()
                .unwrap_or(SystemTime::UNIX_EPOCH)
        })
        .unwrap_or(SystemTime::UNIX_EPOCH)
}

/// A plugin's recipe by id (`plugin:<folder>`).
pub fn find(data_dir: &Path, id: &str) -> Option<&'static Recipe> {
    id.strip_prefix(PREFIX)?;
    load(data_dir)
        .0
        .into_iter()
        .find(|p| p.id == id)
        .map(|p| p.recipe)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Map, Value, json};

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("boardit-plugins-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("plugins")).unwrap();
        d
    }

    #[test]
    fn loads_and_renders_quoted() {
        let d = tmp("ok");
        let p = d.join("plugins/blink");
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join("run.sh"), "echo {{pin}} {{msg}}\n").unwrap();
        std::fs::write(
            p.join("plugin.json"),
            r#"{"title":"Blink","script":"run.sh","risk":"read","params":[
                {"name":"pin","kind":"int","min":2,"max":27,"default":"17"},
                {"name":"msg","label":"Message","kind":"text","max":20}]}"#,
        )
        .unwrap();
        let (ok, bad) = load(&d);
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(ok[0].id, "plugin:blink");
        assert_eq!(
            ok[0].recipe.risk,
            Risk::Change,
            "read plugins are still confirmed"
        );
        let r = find(&d, "plugin:blink").unwrap();
        let mut args = Map::new();
        args.insert("msg".into(), Value::String("a'; rm -rf / #".into()));
        let s = crate::render(r, &args).unwrap();
        assert!(s.contains("echo '17' 'a'\\''; rm -rf / #'"), "{s}");
        args.insert("pin".into(), json!(40));
        assert!(crate::render(r, &args).is_err());
    }

    #[test]
    fn rejects_bad_plugins() {
        let d = tmp("bad");
        for (name, manifest) in [
            ("escape", r#"{"title":"x","script":"../../etc/passwd"}"#),
            (
                "kind",
                "{\"title\":\"x\",\"script\":\"echo\\n\",\"params\":[{\"name\":\"a\",\"kind\":\"shell\"}]}",
            ),
            ("bad name!", r#"{"title":"x","script":"echo\n"}"#),
        ] {
            let p = d.join("plugins").join(name);
            std::fs::create_dir_all(&p).unwrap();
            std::fs::write(p.join("plugin.json"), manifest).unwrap();
        }
        let (ok, bad) = load(&d);
        assert!(ok.is_empty());
        assert_eq!(bad.len(), 3, "{bad:?}");
    }
}
