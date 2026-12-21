//! Recipes: what BoardIt runs on a board, kept in one place.
//!
//! A recipe is a POSIX shell script with `{{name}}` placeholders. Parameters are checked
//! against their kind and always inserted shell-quoted, so a value can never become code.
//! Most recipes print one JSON document; streaming ones print lines as they go.
//! The interface and the MCP server use the same table, with the same risk levels.

mod catalog;
pub mod plugins;
mod run;

pub use run::{Outcome, RunError, run_once, start_stream};

pub use catalog::RECIPES;

use serde::Serialize;
use serde_json::{Map, Value};

/// How careful the caller has to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Risk {
    /// Only reads.
    Read,
    /// Changes the board; the user confirms.
    Change,
    /// Can cut the connection, reboot, or lose data; the user confirms with a warning.
    Danger,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Kind {
    /// One of a fixed list.
    Choice {
        options: &'static [&'static str],
    },
    /// A systemd unit, a package, a container: `[A-Za-z0-9@._:+-]`.
    Name,
    /// An absolute or home-relative path.
    Path,
    Int {
        min: i64,
        max: i64,
    },
    /// Any text (quoted, so still safe).
    Text {
        max: usize,
    },
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Param {
    pub name: &'static str,
    #[serde(flatten)]
    pub kind: Kind,
    /// Used when the caller leaves the parameter out; `None` makes it required.
    pub default: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recipe {
    pub id: &'static str,
    pub risk: Risk,
    /// Runs as root through `sudo`.
    pub sudo: bool,
    /// Prints lines until stopped instead of one result.
    pub stream: bool,
    /// The board reboots or powers off: the connection will drop.
    pub drops_connection: bool,
    pub timeout_s: u32,
    pub params: &'static [Param],
    #[serde(skip)]
    pub script: &'static str,
    /// Exposed to agents under this name and description.
    pub mcp: Option<(&'static str, &'static str)>,
}

pub fn find(id: &str) -> Option<&'static Recipe> {
    RECIPES.iter().find(|r| r.id == id)
}

pub fn by_mcp_name(name: &str) -> Option<&'static Recipe> {
    RECIPES
        .iter()
        .find(|r| r.mcp.is_some_and(|(n, _)| n == name))
}

/// `'…'` for a POSIX shell.
pub fn sh_quote(v: &str) -> String {
    format!("'{}'", v.replace('\'', "'\\''"))
}

fn check(p: &Param, v: &str) -> Result<(), String> {
    let bad = |why: &str| Err(format!("{}: {why}", p.name));
    match p.kind {
        Kind::Choice { options } => {
            if !options.contains(&v) {
                return bad(&format!("must be one of {}", options.join(", ")));
            }
        }
        Kind::Name => {
            if v.is_empty()
                || v.len() > 200
                || !v
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "@._:+-".contains(c))
            {
                return bad("not a valid name");
            }
        }
        Kind::Path => {
            if v.is_empty() || v.len() > 4096 || v.contains('\0') {
                return bad("not a valid path");
            }
        }
        Kind::Int { min, max } => match v.parse::<i64>() {
            Ok(n) if (min..=max).contains(&n) => {}
            _ => return bad(&format!("must be a number from {min} to {max}")),
        },
        Kind::Text { max } => {
            if v.len() > max || v.contains('\0') {
                return bad("too long");
            }
        }
    }
    Ok(())
}

fn value_text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// The script with every parameter checked and quoted in. Without `sudo`.
pub fn render(r: &Recipe, params: &Map<String, Value>) -> Result<String, String> {
    let mut script = r.script.to_owned();
    for p in r.params {
        let v = match params.get(p.name).and_then(value_text) {
            Some(v) => v,
            None => match p.default {
                Some(d) => d.to_owned(),
                None => return Err(format!("{} is required", p.name)),
            },
        };
        if !(v.is_empty() && p.default == Some("")) {
            check(p, &v)?;
        }
        script = script.replace(&format!("{{{{{}}}}}", p.name), &sh_quote(&v));
    }
    Ok(format!("export LC_ALL=C LANG=C\n{script}"))
}

/// The full command for an SSH exec channel. With `password`, sudo reads it from stdin
/// (the caller writes it as the first line); without, sudo must not ask (`-n`).
pub fn command(r: &Recipe, params: &Map<String, Value>, password: bool) -> Result<String, String> {
    let script = render(r, params)?;
    if !r.sudo {
        return Ok(format!("sh -c {}", sh_quote(&script)));
    }
    let sudo = if password { "sudo -S -p ''" } else { "sudo -n" };
    Ok(format!("{sudo} sh -c {}", sh_quote(&script)))
}

/// sudo wants a password (said on stderr by `sudo -n`).
pub fn needs_password(stderr: &str) -> bool {
    stderr.contains("a password is required") || stderr.contains("a terminal is required")
}

/// The result of a one-shot recipe: its JSON, or `{"text": …}`.
pub fn parse_output(stdout: &str) -> Value {
    let t = stdout.trim();
    serde_json::from_str(t).unwrap_or_else(|_| serde_json::json!({ "text": stdout }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn args(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap()
    }

    #[test]
    fn ids_are_unique_and_scripts_have_all_params() {
        let mut ids = std::collections::HashSet::new();
        let mut names = std::collections::HashSet::new();
        for r in RECIPES {
            assert!(ids.insert(r.id), "duplicate {}", r.id);
            if let Some((n, d)) = r.mcp {
                assert!(names.insert(n), "duplicate mcp name {n}");
                assert!(!d.is_empty());
            }
            for p in r.params {
                assert!(
                    r.script.contains(&format!("{{{{{}}}}}", p.name)),
                    "{} does not use {}",
                    r.id,
                    p.name
                );
            }
            assert!(r.timeout_s > 0, "{}", r.id);
            if r.drops_connection {
                assert_eq!(r.risk, Risk::Danger, "{}", r.id);
            }
        }
    }

    #[test]
    fn values_are_quoted_and_checked() {
        let r = find("service.action").unwrap();
        let cmd = render(
            r,
            &args(json!({"unit": "ssh.service", "action": "restart"})),
        )
        .unwrap();
        assert!(cmd.contains("systemctl 'restart' 'ssh.service'"), "{cmd}");
        assert!(render(r, &args(json!({"unit": "a; rm -rf /", "action": "stop"}))).is_err());
        assert!(render(r, &args(json!({"unit": "ssh", "action": "mask"}))).is_err());
        assert!(render(r, &args(json!({"action": "stop"}))).is_err());
    }

    #[test]
    fn programs_from_the_canvas() {
        let run = find("app.run").unwrap();
        let ok = render(
            run,
            &args(json!({"unit": "boardit-greenhouse-n1", "file": "~/boardit/greenhouse/main.py"})),
        )
        .unwrap();
        assert!(ok.contains("u='boardit-greenhouse-n1'"), "{ok}");
        assert!(render(run, &args(json!({"unit": "x;y", "file": "~/a.py"}))).is_err());
        let svc = find("app.service_install").unwrap();
        assert!(svc.sudo && svc.risk == Risk::Change);
        // The service runs as the user who asked, never as root, and only BoardIt's own units.
        assert!(svc.script.contains("User=%s") && svc.script.contains("SUDO_USER"));
        for id in [
            "app.run",
            "app.stop",
            "app.service_install",
            "app.service_remove",
        ] {
            assert!(find(id).unwrap().script.contains("boardit-*)"), "{id}");
        }
    }

    #[test]
    fn text_with_quotes_stays_one_argument() {
        assert_eq!(sh_quote("it's"), "'it'\\''s'");
    }

    #[test]
    fn sudo_wrapping() {
        let r = find("service.action").unwrap();
        let a = args(json!({"unit": "ssh", "action": "start"}));
        assert!(
            command(r, &a, false)
                .unwrap()
                .starts_with("sudo -n sh -c '")
        );
        assert!(
            command(r, &a, true)
                .unwrap()
                .starts_with("sudo -S -p '' sh -c '")
        );
        let read = find("services.list").unwrap();
        assert!(
            command(read, &Map::new(), false)
                .unwrap()
                .starts_with("sh -c '")
        );
    }

    #[test]
    fn output_parsing() {
        assert_eq!(parse_output(" [1,2]\n"), json!([1, 2]));
        assert_eq!(parse_output("hi"), json!({"text": "hi"}));
        assert!(needs_password("sudo: a password is required"));
    }
}
