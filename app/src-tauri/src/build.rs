//! Building a program on this computer for the board (aarch64 Linux): Rust, Go, C.
//! Nothing is installed here: a missing toolchain is reported with what to install.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde::Serialize;
use tauri::ipc::Channel;
use tokio::io::{AsyncBufReadExt, BufReader};

use crate::error::{UiError, UiResult};

const RUST_TARGET: &str = "aarch64-unknown-linux-gnu";

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Tools {
    pub cargo: bool,
    pub rust_target: bool,
    pub zigbuild: bool,
    pub zig: bool,
    pub go: bool,
    pub gnu_linker: bool,
}

fn quiet(cmd: &str, args: &[&str]) -> Option<String> {
    let mut c = std::process::Command::new(cmd);
    c.args(args).stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c.output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
}

pub fn tools() -> Tools {
    Tools {
        cargo: quiet("cargo", &["--version"]).is_some(),
        rust_target: quiet("rustup", &["target", "list", "--installed"])
            .is_some_and(|s| s.lines().any(|l| l.trim() == RUST_TARGET)),
        zigbuild: quiet("cargo", &["zigbuild", "--version"]).is_some(),
        zig: quiet("zig", &["version"]).is_some(),
        go: quiet("go", &["version"]).is_some(),
        gnu_linker: quiet("aarch64-linux-gnu-gcc", &["--version"]).is_some(),
    }
}

#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum BuildMsg {
    Line { data: String },
    Done { path: String },
    Failed { error: String },
}

/// Which language the folder holds.
pub fn detect(dir: &Path) -> Option<&'static str> {
    if dir.join("Cargo.toml").is_file() {
        Some("rust")
    } else if dir.join("go.mod").is_file() {
        Some("go")
    } else if std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .any(|e| e.path().extension().is_some_and(|x| x == "c"))
    {
        Some("c")
    } else {
        None
    }
}

fn rust_bin_name(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("Cargo.toml")).ok()?;
    let v: toml::Value = toml::from_str(&text).ok()?;
    if let Some(b) = v
        .get("bin")
        .and_then(|b| b.as_array())
        .and_then(|a| a.first())
    {
        return b.get("name")?.as_str().map(str::to_owned);
    }
    v.get("package")?.get("name")?.as_str().map(str::to_owned)
}

fn folder_name(dir: &Path) -> String {
    dir.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("app")
        .to_owned()
}

/// Program, arguments, extra environment, and where the built file appears.
type Plan = (String, Vec<String>, Vec<(String, String)>, PathBuf);

/// The command to run, and where the program will be. Err: what is missing and how to get it.
fn plan(dir: &Path, lang: &str, t: &Tools) -> Result<Plan, String> {
    match lang {
        "rust" => {
            if !t.cargo {
                return Err("missing:cargo".into());
            }
            if !t.rust_target {
                return Err(format!("missing:rust_target:{RUST_TARGET}"));
            }
            let name = rust_bin_name(dir).ok_or("no package name in Cargo.toml")?;
            let out = dir
                .join("target")
                .join(RUST_TARGET)
                .join("release")
                .join(&name);
            let args: Vec<String> = ["build", "--release", "--target", RUST_TARGET]
                .map(String::from)
                .to_vec();
            if t.zigbuild {
                let mut a = args;
                a[0] = "zigbuild".into();
                Ok(("cargo".into(), a, vec![], out))
            } else if t.gnu_linker {
                Ok((
                    "cargo".into(),
                    args,
                    vec![(
                        "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER".into(),
                        "aarch64-linux-gnu-gcc".into(),
                    )],
                    out,
                ))
            } else {
                Err("missing:linker".into())
            }
        }
        "go" => {
            if !t.go {
                return Err("missing:go".into());
            }
            let out = dir
                .join("build")
                .join(format!("{}-arm64", folder_name(dir)));
            Ok((
                "go".into(),
                vec![
                    "build".into(),
                    "-o".into(),
                    out.to_string_lossy().into_owned(),
                    ".".into(),
                ],
                vec![
                    ("GOOS".into(), "linux".into()),
                    ("GOARCH".into(), "arm64".into()),
                    ("CGO_ENABLED".into(), "0".into()),
                ],
                out,
            ))
        }
        "c" => {
            if !t.zig {
                return Err("missing:zig".into());
            }
            let out = dir
                .join("build")
                .join(format!("{}-arm64", folder_name(dir)));
            let mut args: Vec<String> = ["cc", "-target", "aarch64-linux-gnu", "-O2", "-o"]
                .map(String::from)
                .to_vec();
            args.push(out.to_string_lossy().into_owned());
            let mut sources: Vec<String> = std::fs::read_dir(dir)
                .map_err(|e| e.to_string())?
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "c"))
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            sources.sort();
            args.extend(sources);
            Ok(("zig".into(), args, vec![], out))
        }
        _ => Err(format!("unknown language {lang}")),
    }
}

pub async fn build(dir: PathBuf, lang: Option<String>, on: Channel<BuildMsg>) -> UiResult<()> {
    let lang = match lang.or_else(|| detect(&dir).map(str::to_owned)) {
        Some(l) => l,
        None => {
            let _ = on.send(BuildMsg::Failed {
                error: "unknown_project".into(),
            });
            return Ok(());
        }
    };
    let t = tokio::task::spawn_blocking(tools)
        .await
        .map_err(|e| UiError::new("build", e.to_string()))?;
    let (prog, args, env, out) = match plan(&dir, &lang, &t) {
        Ok(p) => p,
        Err(e) => {
            let _ = on.send(BuildMsg::Failed { error: e });
            return Ok(());
        }
    };
    if let Some(parent) = out.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = on.send(BuildMsg::Line {
        data: format!("$ {prog} {}", args.join(" ")),
    });
    let mut cmd = tokio::process::Command::new(&prog);
    cmd.args(&args)
        .current_dir(&dir)
        .envs(env)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let mut child = cmd
        .spawn()
        .map_err(|e| UiError::new("build", format!("{prog}: {e}")))?;
    let mut lines_out = BufReader::new(child.stdout.take().expect("piped")).lines();
    let mut lines_err = BufReader::new(child.stderr.take().expect("piped")).lines();
    let (mut a, mut b) = (true, true);
    while a || b {
        tokio::select! {
            l = lines_out.next_line(), if a => match l { Ok(Some(l)) => { let _ = on.send(BuildMsg::Line { data: l }); } _ => a = false },
            l = lines_err.next_line(), if b => match l { Ok(Some(l)) => { let _ = on.send(BuildMsg::Line { data: l }); } _ => b = false },
        }
    }
    let status = child
        .wait()
        .await
        .map_err(|e| UiError::new("build", e.to_string()))?;
    if status.success() && out.is_file() {
        let _ = on.send(BuildMsg::Done {
            path: out.to_string_lossy().into_owned(),
        });
    } else {
        let _ = on.send(BuildMsg::Failed {
            error: format!("exit {}", status.code().unwrap_or(-1)),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_tools_are_named() {
        let dir = std::env::temp_dir().join(format!("boardit-build-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"hello\"\n").unwrap();
        assert_eq!(detect(&dir), Some("rust"));
        let none = Tools::default();
        assert_eq!(plan(&dir, "rust", &none).unwrap_err(), "missing:cargo");
        let some = Tools {
            cargo: true,
            rust_target: true,
            ..Tools::default()
        };
        assert_eq!(plan(&dir, "rust", &some).unwrap_err(), "missing:linker");
        let zb = Tools {
            cargo: true,
            rust_target: true,
            zigbuild: true,
            ..Tools::default()
        };
        let (p, a, _, out) = plan(&dir, "rust", &zb).unwrap();
        assert_eq!((p.as_str(), a[0].as_str()), ("cargo", "zigbuild"));
        assert!(out.ends_with("target/aarch64-unknown-linux-gnu/release/hello"));
        assert_eq!(plan(&dir, "go", &none).unwrap_err(), "missing:go");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
