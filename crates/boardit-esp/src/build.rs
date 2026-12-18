//! Arduino sketches and PlatformIO projects built with the tools installed on this computer
//! (`arduino-cli`, `pio`); BoardIt does not install them by itself.

use std::path::{Path, PathBuf};

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ProjectKind {
    Arduino,
    PlatformIo,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tools {
    pub arduino_cli: Option<PathBuf>,
    pub pio: Option<PathBuf>,
}

fn which(name: &str) -> Option<PathBuf> {
    let exts: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat", ""]
    } else {
        &[""]
    };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    // PlatformIO's own installer puts pio here and does not always touch PATH.
    if let Some(home) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) {
        let home = PathBuf::from(home);
        dirs.push(
            home.join(".platformio")
                .join("penv")
                .join(if cfg!(windows) { "Scripts" } else { "bin" }),
        );
    }
    dirs.into_iter()
        .flat_map(|d| exts.iter().map(move |e| d.join(format!("{name}{e}"))))
        .find(|p| p.is_file())
}

pub fn tools() -> Tools {
    Tools {
        arduino_cli: which("arduino-cli"),
        pio: which("pio").or_else(|| which("platformio")),
    }
}

/// What kind of project the folder is.
pub fn project_kind(dir: &Path) -> Option<ProjectKind> {
    if dir.join("platformio.ini").is_file() {
        return Some(ProjectKind::PlatformIo);
    }
    let has_ino = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .any(|e| e.path().extension().is_some_and(|x| x == "ino"));
    has_ino.then_some(ProjectKind::Arduino)
}

/// Program and arguments for a build (and an upload to `port` when given).
pub fn command(
    kind: ProjectKind,
    tools: &Tools,
    dir: &Path,
    fqbn: Option<&str>,
    port: Option<&str>,
) -> Result<(PathBuf, Vec<String>), &'static str> {
    let d = dir.to_string_lossy().into_owned();
    match kind {
        ProjectKind::PlatformIo => {
            let pio = tools.pio.clone().ok_or("no_pio")?;
            let mut a = vec!["run".into(), "-d".into(), d];
            if let Some(p) = port {
                a.extend([
                    "-t".into(),
                    "upload".into(),
                    "--upload-port".into(),
                    p.into(),
                ]);
            }
            Ok((pio, a))
        }
        ProjectKind::Arduino => {
            let cli = tools.arduino_cli.clone().ok_or("no_arduino_cli")?;
            let fqbn = fqbn.filter(|f| !f.trim().is_empty()).ok_or("no_fqbn")?;
            let mut a = vec!["compile".into(), "--fqbn".into(), fqbn.into()];
            if let Some(p) = port {
                a.extend(["--upload".into(), "-p".into(), p.into()]);
            }
            a.push(d);
            Ok((cli, a))
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    pub file: String,
    pub line: u32,
    pub column: Option<u32>,
    pub error: bool,
    pub message: String,
}

/// `file:line:col: error: message` lines of GCC in a build log.
pub fn problems(log: &str) -> Vec<Problem> {
    log.lines()
        .filter_map(|l| {
            let (head, rest) = l
                .split_once(": error: ")
                .map(|(h, r)| (h, (true, r)))
                .or_else(|| l.split_once(": warning: ").map(|(h, r)| (h, (false, r))))?;
            // The file part may contain a drive letter (C:\…): take the numbers from the end.
            let mut parts = head.rsplitn(3, ':');
            let a = parts.next()?;
            let b = parts.next()?;
            let (file, line, column) = match (b.parse::<u32>(), a.parse::<u32>()) {
                (Ok(line), Ok(col)) => (parts.next()?.to_owned(), line, Some(col)),
                (_, Ok(line)) => (
                    format!("{}:{b}", parts.next().unwrap_or_default())
                        .trim_start_matches(':')
                        .to_owned(),
                    line,
                    None,
                ),
                _ => return None,
            };
            Some(Problem {
                file,
                line,
                column,
                error: rest.0,
                message: rest.1.trim().to_owned(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_problems() {
        let log = "Compiling sketch...\n\
C:\\Users\\a\\Blink\\Blink.ino:5:3: error: 'digitalWrit' was not declared in this scope\n\
/home/a/proj/src/main.cpp:12:10: warning: unused variable 'x' [-Wunused-variable]\n\
exit status 1\n";
        let p = problems(log);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].file, "C:\\Users\\a\\Blink\\Blink.ino");
        assert_eq!((p[0].line, p[0].column, p[0].error), (5, Some(3), true));
        assert_eq!(p[1].file, "/home/a/proj/src/main.cpp");
        assert!(!p[1].error);
    }

    #[test]
    fn commands() {
        let t = Tools {
            arduino_cli: Some("arduino-cli".into()),
            pio: None,
        };
        let (_, a) = command(
            ProjectKind::Arduino,
            &t,
            Path::new("/p/Blink"),
            Some("esp32:esp32:esp32"),
            Some("COM5"),
        )
        .unwrap();
        assert_eq!(
            a,
            [
                "compile",
                "--fqbn",
                "esp32:esp32:esp32",
                "--upload",
                "-p",
                "COM5",
                "/p/Blink"
            ]
        );
        assert_eq!(
            command(ProjectKind::PlatformIo, &t, Path::new("/p"), None, None).unwrap_err(),
            "no_pio"
        );
        assert_eq!(
            command(ProjectKind::Arduino, &t, Path::new("/p"), None, None).unwrap_err(),
            "no_fqbn"
        );
    }

    #[test]
    fn project_kinds() {
        let dir = std::env::temp_dir().join(format!("boardit-esp-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(project_kind(&dir), None);
        std::fs::write(dir.join("Blink.ino"), "void setup(){}").unwrap();
        assert_eq!(project_kind(&dir), Some(ProjectKind::Arduino));
        std::fs::write(dir.join("platformio.ini"), "[env:x]").unwrap();
        assert_eq!(project_kind(&dir), Some(ProjectKind::PlatformIo));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
