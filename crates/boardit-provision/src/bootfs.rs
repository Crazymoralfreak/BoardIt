//! The card's FAT boot partition as the OS mounted it: find it, tell which first-boot
//! format the image expects, and write the configuration.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::firstboot::{BootFile, Format};

#[derive(Debug, thiserror::Error)]
pub enum BootfsError {
    #[error("{0} is not a Raspberry Pi boot partition (no config.txt / cmdline.txt)")]
    NotBootfs(PathBuf),
    #[error("cannot write to the boot partition: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Bootfs {
    pub path: PathBuf,
    pub format: Format,
    /// Already carries a first-boot config (by BoardIt or Imager).
    pub configured: bool,
}

pub fn is_bootfs(dir: &Path) -> bool {
    dir.join("config.txt").is_file() && dir.join("cmdline.txt").is_file()
}

/// Which format the image on this partition reads. A cloud-init image ships a
/// `meta-data`/`user-data` seed (Trixie+); Bookworm's cmdline starts the
/// `raspberrypi-sys-mods` firstboot script instead.
pub fn detect(dir: &Path) -> Result<Bootfs, BootfsError> {
    if !is_bootfs(dir) {
        return Err(BootfsError::NotBootfs(dir.to_owned()));
    }
    let has = |n: &str| dir.join(n).is_file();
    let cmdline = std::fs::read_to_string(dir.join("cmdline.txt")).unwrap_or_default();
    let format = if has("meta-data")
        || has("user-data")
        || has("network-config")
        || cmdline.contains("ds=nocloud")
    {
        Format::CloudInit
    } else {
        Format::CustomToml
    };
    let configured = match format {
        Format::CustomToml => has("custom.toml"),
        Format::CloudInit => std::fs::read_to_string(dir.join("user-data"))
            .map(|u| {
                u.lines()
                    .any(|l| l.trim_start().starts_with("users:") || l.starts_with("hostname:"))
            })
            .unwrap_or(false),
    };
    Ok(Bootfs {
        path: dir.to_owned(),
        format,
        configured,
    })
}

/// Mounted boot partitions of Raspberry Pi cards on this computer.
pub fn find_mounted() -> Vec<Bootfs> {
    candidates().iter().filter_map(|d| detect(d).ok()).collect()
}

fn candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    #[cfg(windows)]
    for letter in b'D'..=b'Z' {
        out.push(PathBuf::from(format!("{}:\\", letter as char)));
    }
    #[cfg(target_os = "macos")]
    if let Ok(rd) = std::fs::read_dir("/Volumes") {
        out.extend(rd.flatten().map(|e| e.path()));
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let user = std::env::var("USER").unwrap_or_default();
        for base in [
            format!("/media/{user}"),
            format!("/run/media/{user}"),
            "/media".into(),
            "/mnt".into(),
        ] {
            if let Ok(rd) = std::fs::read_dir(base) {
                out.extend(rd.flatten().map(|e| e.path()));
            }
        }
    }
    out
}

/// Write first-boot files. Each file goes to a temp name first, then is renamed, so a
/// pulled card never holds a half-written config. Existing seed files are replaced.
pub fn write(dir: &Path, files: &[BootFile]) -> Result<(), BootfsError> {
    if !is_bootfs(dir) {
        return Err(BootfsError::NotBootfs(dir.to_owned()));
    }
    for f in files {
        let tmp = dir.join(format!("{}.boardit-tmp", f.name));
        std::fs::write(&tmp, f.contents.as_bytes())?;
        let dst = dir.join(f.name);
        if dst.exists() {
            std::fs::remove_file(&dst)?; // FAT rename does not replace
        }
        std::fs::rename(&tmp, &dst)?;
    }
    Ok(())
}

/// USB gadget mode: the board's USB-C (or the Zero's USB) port becomes an Ethernet
/// adapter for the computer. Sets the dwc2 controller to peripheral mode and loads
/// `g_ether` at boot. Running it twice changes nothing.
pub fn enable_usb_gadget(dir: &Path) -> Result<(), BootfsError> {
    if !is_bootfs(dir) {
        return Err(BootfsError::NotBootfs(dir.to_owned()));
    }
    let cfg_path = dir.join("config.txt");
    let cfg = std::fs::read_to_string(&cfg_path)?;
    let mut lines: Vec<String> = cfg
        .lines()
        .filter(|l| !l.trim_start().starts_with("dtoverlay=dwc2"))
        .map(str::to_owned)
        .collect();
    match lines.iter().position(|l| l.trim() == "[all]") {
        Some(i) => lines.insert(i + 1, "dtoverlay=dwc2,dr_mode=peripheral".into()),
        None => {
            lines.push("[all]".into());
            lines.push("dtoverlay=dwc2,dr_mode=peripheral".into());
        }
    }
    std::fs::write(&cfg_path, lines.join("\n") + "\n")?;
    let cmd_path = dir.join("cmdline.txt");
    let cmd = std::fs::read_to_string(&cmd_path)?;
    let mut words: Vec<&str> = cmd
        .split_whitespace()
        .filter(|w| !w.starts_with("modules-load="))
        .collect();
    let pos = words
        .iter()
        .position(|w| *w == "rootwait")
        .map_or(words.len(), |i| i + 1);
    words.insert(pos, "modules-load=dwc2,g_ether");
    // cmdline.txt must stay one line.
    std::fs::write(&cmd_path, words.join(" ") + "\n")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usb_gadget_edits_boot_files_once() {
        let dir = std::env::temp_dir().join(format!("boardit-gadget-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("config.txt"),
            "arm_64bit=1\n[all]\ndtoverlay=dwc2,dr_mode=host\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("cmdline.txt"),
            "console=tty1 root=PARTUUID=x rootfstype=ext4 rootwait quiet\n",
        )
        .unwrap();
        enable_usb_gadget(&dir).unwrap();
        enable_usb_gadget(&dir).unwrap();
        let cfg = std::fs::read_to_string(dir.join("config.txt")).unwrap();
        assert_eq!(cfg.matches("dtoverlay=dwc2").count(), 1);
        assert!(cfg.contains("dtoverlay=dwc2,dr_mode=peripheral"));
        let cmd = std::fs::read_to_string(dir.join("cmdline.txt")).unwrap();
        assert_eq!(cmd.lines().count(), 1);
        assert_eq!(cmd.matches("modules-load=").count(), 1);
        assert!(cmd.contains("rootwait modules-load=dwc2,g_ether quiet"));
        let _ = std::fs::remove_dir_all(dir);
    }

    fn fake(dir: &Path, extra: &[&str]) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("config.txt"), "arm_64bit=1\n").unwrap();
        std::fs::write(
            dir.join("cmdline.txt"),
            "console=tty1 root=PARTUUID=1-02 rootwait\n",
        )
        .unwrap();
        for n in extra {
            std::fs::write(
                dir.join(n),
                "#cloud-config\nrpi:\n  interfaces:\n    serial: true\n",
            )
            .unwrap();
        }
    }

    #[test]
    fn detect_and_write() {
        let root = std::env::temp_dir().join(format!("boardit-bootfs-{}", std::process::id()));
        let trixie = root.join("trixie");
        let bookworm = root.join("bookworm");
        fake(&trixie, &["user-data", "meta-data"]);
        fake(&bookworm, &[]);

        let t = detect(&trixie).unwrap();
        assert_eq!((t.format, t.configured), (Format::CloudInit, false));
        assert_eq!(detect(&bookworm).unwrap().format, Format::CustomToml);
        assert!(matches!(detect(&root), Err(BootfsError::NotBootfs(_))));

        let files = vec![BootFile {
            name: "user-data",
            contents: "#cloud-config\nhostname: \"x\"\n".into(),
        }];
        write(&trixie, &files).unwrap();
        assert!(detect(&trixie).unwrap().configured);
        assert!(!trixie.join("user-data.boardit-tmp").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
