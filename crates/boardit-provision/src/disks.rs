//! Removable disks (SD cards, USB sticks) and raw image writing (FR 3.3.3).
//!
//! Writing a whole disk is the most dangerous thing BoardIt does, so every write:
//! * re-reads the disk list and refuses anything not removable, a system/boot disk,
//!   larger than [`MAX_DISK`], or smaller than the image;
//! * requires a confirmation token (`id` + exact size) that the UI only gets from the
//!   disk the user picked, so a re-plugged or different card does not match;
//! * verifies by reading the written bytes back.
//!
//! Writing needs administrator/root rights on every OS.

use std::io::{Read, Seek, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Bigger "removable" disks are most likely external SSDs with data, not SD cards
/// (a 512 GB card reports a little over 512e9 bytes).
pub const MAX_DISK: u64 = 600_000_000_000;

#[derive(Debug, thiserror::Error)]
pub enum DiskError {
    #[error("cannot list disks: {0}")]
    List(String),
    #[error("the selected disk is gone or changed; pick it again")]
    Changed,
    #[error("refusing to write to this disk: {0}")]
    Refused(&'static str),
    #[error("the image ({image} bytes) does not fit on the disk ({disk} bytes)")]
    TooSmall { image: u64, disk: u64 },
    #[error("administrator rights are needed to write the card: {0}")]
    Permission(String),
    #[error("disk I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("verification failed: the card returned different data (bad card?)")]
    Verify,
    #[error("cancelled")]
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Disk {
    /// Raw device: `\\.\PhysicalDrive2`, `/dev/sdb`, `/dev/disk4`.
    pub device: String,
    pub name: String,
    pub size: u64,
    pub bus: String,
    pub removable: bool,
    pub system: bool,
    /// Mounted volumes on the disk (drive letters or mount points).
    pub mounts: Vec<String>,
}

impl Disk {
    /// Why this disk may not be written, if so.
    pub fn refusal(&self) -> Option<&'static str> {
        if self.system {
            Some("it holds the running system")
        } else if !self.removable {
            Some("it is not a removable disk")
        } else if self.size == 0 {
            Some("no medium in the reader")
        } else if self.size > MAX_DISK {
            Some("it is larger than 512 GB, likely an external drive, not an SD card")
        } else {
            None
        }
    }

    pub fn confirm_token(&self) -> String {
        format!("{}#{}", self.device, self.size)
    }
}

/// All disks the OS reports; the UI shows the eligible ones (`refusal()` is `None`).
pub async fn list() -> Result<Vec<Disk>, DiskError> {
    platform::list().await
}

/// Write `image` to the disk identified by `confirm` (from [`Disk::confirm_token`]).
/// `progress(phase, done, total)`, phase `write` or `verify`. Blocking work runs on a
/// blocking thread.
pub async fn write_image(
    confirm: &str,
    image: &Path,
    progress: impl Fn(&str, u64, u64) + Send + Sync + 'static,
    cancel: std::sync::Arc<AtomicBool>,
) -> Result<(), DiskError> {
    let disk = list()
        .await?
        .into_iter()
        .find(|d| d.confirm_token() == confirm)
        .ok_or(DiskError::Changed)?;
    if let Some(why) = disk.refusal() {
        return Err(DiskError::Refused(why));
    }
    let image_len = std::fs::metadata(image)?.len();
    if image_len > disk.size {
        return Err(DiskError::TooSmall {
            image: image_len,
            disk: disk.size,
        });
    }
    tracing::warn!(device = %disk.device, name = %disk.name, size = disk.size, "writing image to disk");
    platform::prepare(&disk).await?;
    let image = image.to_owned();
    let device = disk.device.clone();
    let res =
        tokio::task::spawn_blocking(move || copy_and_verify(&image, &device, &progress, &cancel))
            .await
            .map_err(|e| DiskError::Io(std::io::Error::other(e)))?;
    platform::finish(&disk).await;
    res
}

const CHUNK: usize = 4 << 20;
const SECTOR: usize = 4096;

fn open_device(device: &str, write: bool) -> Result<std::fs::File, DiskError> {
    std::fs::OpenOptions::new()
        .read(true)
        .write(write)
        .open(device)
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::PermissionDenied => DiskError::Permission(e.to_string()),
            _ => DiskError::Io(e),
        })
}

fn copy_and_verify(
    image: &Path,
    device: &str,
    progress: &(impl Fn(&str, u64, u64) + Send + Sync),
    cancel: &AtomicBool,
) -> Result<(), DiskError> {
    let total = std::fs::metadata(image)?.len();
    let mut src = std::fs::File::open(image)?;
    let mut dst = open_device(device, true)?;
    let mut buf = vec![0u8; CHUNK];
    let mut h = Sha256::new();
    let mut done = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(DiskError::Cancelled);
        }
        let n = read_full(&mut src, &mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        // Raw devices take whole sectors only: pad the tail with zeros.
        let padded = n.div_ceil(SECTOR) * SECTOR;
        buf[n..padded].fill(0);
        dst.write_all(&buf[..padded])?;
        done += n as u64;
        progress("write", done, total);
    }
    dst.flush()?;
    dst.sync_all()?;
    drop(dst);
    let written = hex::encode(h.finalize());

    let mut dev = open_device(device, false)?;
    dev.seek(std::io::SeekFrom::Start(0))?;
    let mut h = Sha256::new();
    let mut left = total;
    let mut done = 0u64;
    while left > 0 {
        if cancel.load(Ordering::Relaxed) {
            return Err(DiskError::Cancelled);
        }
        let want = (CHUNK as u64).min(left.div_ceil(SECTOR as u64) * SECTOR as u64) as usize;
        let n = read_full(&mut dev, &mut buf[..want])?;
        if n == 0 {
            return Err(DiskError::Verify);
        }
        let used = (n as u64).min(left) as usize;
        h.update(&buf[..used]);
        left -= used as u64;
        done += used as u64;
        progress("verify", done, total);
    }
    if hex::encode(h.finalize()) != written {
        return Err(DiskError::Verify);
    }
    Ok(())
}

fn read_full(r: &mut impl Read, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match r.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

fn run_err(what: &str, out: &std::process::Output) -> DiskError {
    DiskError::List(format!(
        "{what}: {}",
        String::from_utf8_lossy(&out.stderr).trim()
    ))
}

#[cfg(windows)]
mod platform {
    use super::*;
    use boardit_core_cmd::command;

    // Disks with their bus type and volumes, as JSON.
    const LIST: &str = r#"
$ErrorActionPreference='Stop'
@(Get-Disk | ForEach-Object {
  $d=$_
  $letters=@(Get-Partition -DiskNumber $d.Number -ErrorAction SilentlyContinue | Where-Object DriveLetter | ForEach-Object { "$($_.DriveLetter):" })
  [pscustomobject]@{Number=$d.Number; Name=$d.FriendlyName; Size=[uint64]$d.Size; Bus="$($d.BusType)"; Boot=[bool]$d.IsBoot; System=[bool]$d.IsSystem; Letters=$letters}
}) | ConvertTo-Json -Compress -Depth 3
"#;

    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Raw {
        number: u32,
        name: Option<String>,
        size: u64,
        bus: String,
        boot: bool,
        system: bool,
        #[serde(default)]
        letters: Vec<String>,
    }

    pub async fn list() -> Result<Vec<Disk>, DiskError> {
        let out = command("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", LIST])
            .output()
            .await
            .map_err(|e| DiskError::List(e.to_string()))?;
        if !out.status.success() {
            return Err(run_err("Get-Disk", &out));
        }
        parse(&String::from_utf8_lossy(&out.stdout))
    }

    pub(super) fn parse(json: &str) -> Result<Vec<Disk>, DiskError> {
        let json = json.trim();
        if json.is_empty() {
            return Ok(Vec::new());
        }
        // A single disk serializes as an object, not an array.
        let raw: Vec<Raw> = if json.starts_with('[') {
            serde_json::from_str(json)
        } else {
            serde_json::from_str::<Raw>(json).map(|r| vec![r])
        }
        .map_err(|e| DiskError::List(e.to_string()))?;
        Ok(raw
            .into_iter()
            .map(|r| Disk {
                device: format!(r"\\.\PhysicalDrive{}", r.number),
                name: r.name.unwrap_or_default(),
                size: r.size,
                removable: matches!(r.bus.as_str(), "USB" | "SD" | "MMC"),
                bus: r.bus,
                system: r.boot
                    || r.system
                    || r.letters.iter().any(|l| l.eq_ignore_ascii_case("C:")),
                mounts: r.letters,
            })
            .collect())
    }

    fn number(disk: &Disk) -> &str {
        disk.device.trim_start_matches(r"\\.\PhysicalDrive")
    }

    /// Windows will not let us write over mounted volumes: wipe the partition table
    /// first (diskpart `clean`), which dismounts them.
    pub async fn prepare(disk: &Disk) -> Result<(), DiskError> {
        let script =
            std::env::temp_dir().join(format!("boardit-diskpart-{}.txt", std::process::id()));
        std::fs::write(
            &script,
            format!("select disk {}\nclean\nrescan\n", number(disk)),
        )?;
        let out = command("diskpart").arg("/s").arg(&script).output().await;
        let _ = std::fs::remove_file(&script);
        let out = out.map_err(DiskError::Io)?;
        if !out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout).to_string();
            return Err(DiskError::Permission(format!(
                "diskpart failed: {}",
                text.trim()
            )));
        }
        Ok(())
    }

    pub async fn finish(disk: &Disk) {
        let _ = command("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                &format!("Update-Disk -Number {}", number(disk)),
            ])
            .output()
            .await;
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    use boardit_core_cmd::command;

    #[derive(Deserialize)]
    struct Lsblk {
        blockdevices: Vec<Dev>,
    }
    #[derive(Deserialize)]
    struct Dev {
        path: String,
        model: Option<String>,
        size: Option<u64>,
        tran: Option<String>,
        rm: Option<bool>,
        hotplug: Option<bool>,
        #[serde(rename = "type")]
        kind: String,
        mountpoint: Option<String>,
        #[serde(default)]
        children: Vec<Dev>,
    }

    fn mounts(d: &Dev, out: &mut Vec<String>) {
        if let Some(m) = &d.mountpoint {
            out.push(m.clone());
        }
        for c in &d.children {
            mounts(c, out);
        }
    }

    pub async fn list() -> Result<Vec<Disk>, DiskError> {
        let out = command("lsblk")
            .args([
                "-J",
                "-b",
                "-o",
                "PATH,MODEL,SIZE,TRAN,RM,HOTPLUG,TYPE,MOUNTPOINT",
            ])
            .output()
            .await
            .map_err(|e| DiskError::List(e.to_string()))?;
        if !out.status.success() {
            return Err(run_err("lsblk", &out));
        }
        let l: Lsblk =
            serde_json::from_slice(&out.stdout).map_err(|e| DiskError::List(e.to_string()))?;
        Ok(l.blockdevices
            .into_iter()
            .filter(|d| d.kind == "disk")
            .map(|d| {
                let mut m = Vec::new();
                mounts(&d, &mut m);
                Disk {
                    system: m
                        .iter()
                        .any(|p| p == "/" || p == "/boot" || p == "/boot/efi" || p == "/home"),
                    removable: d.rm.unwrap_or(false)
                        || d.hotplug.unwrap_or(false)
                        || d.tran.as_deref() == Some("usb"),
                    device: d.path,
                    name: d.model.unwrap_or_default().trim().to_owned(),
                    size: d.size.unwrap_or(0),
                    bus: d.tran.unwrap_or_default(),
                    mounts: m,
                }
            })
            .collect())
    }

    pub async fn prepare(disk: &Disk) -> Result<(), DiskError> {
        for m in &disk.mounts {
            let out = command("umount").arg(m).output().await?;
            if !out.status.success() {
                return Err(DiskError::Permission(format!(
                    "umount {m}: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                )));
            }
        }
        Ok(())
    }

    pub async fn finish(disk: &Disk) {
        let _ = command("partprobe").arg(&disk.device).output().await;
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    use boardit_core_cmd::command;

    pub async fn list() -> Result<Vec<Disk>, DiskError> {
        let out = command("diskutil")
            .args(["list", "external", "physical"])
            .output()
            .await
            .map_err(|e| DiskError::List(e.to_string()))?;
        if !out.status.success() {
            return Err(run_err("diskutil", &out));
        }
        Ok(parse(&String::from_utf8_lossy(&out.stdout)))
    }

    /// `diskutil list external physical`: a header per disk, row `0:` holds its size.
    pub(super) fn parse(text: &str) -> Vec<Disk> {
        let mut out: Vec<Disk> = Vec::new();
        for line in text.lines() {
            if let Some(dev) = line.strip_suffix(" (external, physical):") {
                out.push(Disk {
                    device: dev.trim().to_owned(),
                    name: String::new(),
                    size: 0,
                    bus: "external".into(),
                    removable: true,
                    system: false,
                    mounts: Vec::new(),
                });
            } else if let Some(d) = out.last_mut()
                && line.trim_start().starts_with("0:")
                && let Some(star) = line.find('*')
            {
                let rest: Vec<&str> = line[star + 1..].split_whitespace().collect();
                if let [num, unit, ..] = rest[..] {
                    let mult = match unit {
                        "TB" => 1e12,
                        "GB" => 1e9,
                        "MB" => 1e6,
                        _ => 1.0,
                    };
                    d.size = (num.parse::<f64>().unwrap_or(0.0) * mult) as u64;
                }
                d.name = line[..star]
                    .split_whitespace()
                    .skip(2)
                    .collect::<Vec<_>>()
                    .join(" ");
            }
        }
        out
    }

    pub async fn prepare(disk: &Disk) -> Result<(), DiskError> {
        let out = command("diskutil")
            .args(["unmountDisk", &disk.device])
            .output()
            .await?;
        if !out.status.success() {
            return Err(DiskError::Permission(
                String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            ));
        }
        Ok(())
    }

    pub async fn finish(disk: &Disk) {
        let _ = command("diskutil")
            .args(["mountDisk", &disk.device])
            .output()
            .await;
    }
}

/// `tokio::process::Command` without a console window (shared helper).
mod boardit_core_cmd {
    pub fn command(program: &str) -> tokio::process::Command {
        #[allow(unused_mut)]
        let mut c = tokio::process::Command::new(program);
        #[cfg(windows)]
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        c.kill_on_drop(true);
        c
    }
}

/// For tests: the platform-independent part of a write, against a plain file.
#[doc(hidden)]
pub fn copy_and_verify_file(image: &Path, target: &Path) -> Result<(), DiskError> {
    copy_and_verify(
        image,
        &target.to_string_lossy(),
        &|_, _, _| {},
        &AtomicBool::new(false),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disk(removable: bool, system: bool, size: u64) -> Disk {
        Disk {
            device: "/dev/sdb".into(),
            name: "SD".into(),
            size,
            bus: "USB".into(),
            removable,
            system,
            mounts: vec![],
        }
    }

    #[test]
    fn refusals() {
        assert_eq!(disk(true, false, 32_000_000_000).refusal(), None);
        assert!(disk(false, false, 32_000_000_000).refusal().is_some());
        assert!(disk(true, true, 32_000_000_000).refusal().is_some());
        assert!(disk(true, false, 0).refusal().is_some());
        assert!(disk(true, false, MAX_DISK + 1).refusal().is_some());
        assert_eq!(disk(true, false, 5).confirm_token(), "/dev/sdb#5");
    }

    #[test]
    fn copy_pads_and_verifies() {
        let dir = std::env::temp_dir().join(format!("boardit-disk-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let img = dir.join("a.img");
        let data: Vec<u8> = (0..(CHUNK + 1234)).map(|i| (i % 251) as u8).collect();
        std::fs::write(&img, &data).unwrap();
        let target = dir.join("card.bin");
        std::fs::write(&target, vec![0xffu8; CHUNK * 2]).unwrap();
        copy_and_verify_file(&img, &target).unwrap();
        let written = std::fs::read(&target).unwrap();
        assert_eq!(&written[..data.len()], &data[..]);
        assert!(
            written[data.len()..(data.len().div_ceil(SECTOR) * SECTOR)]
                .iter()
                .all(|&b| b == 0)
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn windows_parse() {
        let one = r#"{"Number":2,"Name":"Generic SD","Size":31914983424,"Bus":"SD","Boot":false,"System":false,"Letters":["E:"]}"#;
        let d = platform::parse(one).unwrap();
        assert_eq!(d[0].device, r"\\.\PhysicalDrive2");
        assert_eq!(d[0].refusal(), None);
        let many = r#"[{"Number":0,"Name":"NVMe","Size":1000204886016,"Bus":"NVMe","Boot":true,"System":true,"Letters":["C:"]},
                       {"Number":1,"Name":"Ext","Size":31914983424,"Bus":"USB","Boot":false,"System":false,"Letters":[]}]"#;
        let d = platform::parse(many).unwrap();
        assert!(d[0].refusal().is_some());
        assert_eq!(d[1].refusal(), None);
    }
}
