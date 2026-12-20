//! Chip details, flashing, erasing and backups through the `espflash` library.
//! Every call resets the chip into its ROM bootloader and back: the user agrees first.

use std::path::Path;
use std::time::Duration;

use espflash::connection::{Connection, ResetAfterOperation, ResetBeforeOperation};
use espflash::flasher::Flasher;
use espflash::target::ProgressCallbacks;
use serde::Serialize;

use boardit_core::board::EspChip;

#[derive(Debug, thiserror::Error)]
pub enum FlashError {
    #[error("порт {0} не открылся: {1}")]
    Port(String, String),
    #[error("ESP не отвечает загрузчиком: {0}. Зажмите BOOT и нажмите RESET, затем повторите")]
    Connect(String),
    #[error("{0}")]
    Esp(String),
    #[error("образ для {image}, а подключён {chip}: такой образ эту плату не запустит")]
    WrongChip { image: String, chip: String },
    #[error("это не образ прошивки ESP")]
    NotImage,
}

impl From<espflash::Error> for FlashError {
    fn from(e: espflash::Error) -> Self {
        Self::Esp(e.to_string())
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChipInfo {
    pub chip: EspChip,
    /// As espflash names it: "esp32s3".
    pub name: String,
    pub revision: Option<String>,
    pub flash_bytes: u32,
    pub crystal: String,
    pub features: Vec<String>,
    pub mac: Option<String>,
}

/// Progress of a long operation: `done` of `total` bytes at flash address `addr`.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Progress {
    /// A step of a longer job begins: `chip`, `download`, `erase`, `write`.
    Stage {
        step: &'static str,
    },
    Start {
        addr: u32,
        total: usize,
    },
    Step {
        done: usize,
    },
    Verifying,
    Done,
}

struct Report<'a>(&'a mut dyn FnMut(Progress));

impl ProgressCallbacks for Report<'_> {
    fn init(&mut self, addr: u32, total: usize) {
        (self.0)(Progress::Start { addr, total });
    }
    fn update(&mut self, current: usize) {
        (self.0)(Progress::Step { done: current });
    }
    fn verifying(&mut self) {
        (self.0)(Progress::Verifying);
    }
    fn finish(&mut self, _skipped: bool) {
        (self.0)(Progress::Done);
    }
}

pub fn chip_from(c: espflash::target::Chip) -> EspChip {
    EspChip::from_name(&c.to_string())
}

/// Reset the chip into its bootloader and connect (115200 baud, then `baud` for the transfer).
pub fn connect(port: &str, baud: Option<u32>) -> Result<Flasher, FlashError> {
    let serial = serialport::new(port, 115_200)
        .timeout(Duration::from_secs(3))
        .open_native()
        .map_err(|e| FlashError::Port(port.into(), e.to_string()))?;
    let mut conn = Connection::new(
        serial,
        crate::ports::usb_info(port),
        ResetAfterOperation::HardReset,
        ResetBeforeOperation::DefaultReset,
        115_200,
    );
    conn.begin()
        .map_err(|e| FlashError::Connect(e.to_string()))?;
    Flasher::connect(conn, true, true, false, None, baud)
        .map_err(|e| FlashError::Connect(e.to_string()))
}

pub fn info(port: &str) -> Result<ChipInfo, FlashError> {
    let mut f = connect(port, None)?;
    let d = f.device_info()?;
    let out = ChipInfo {
        chip: chip_from(d.chip),
        name: d.chip.to_string(),
        revision: d.revision.map(|(a, b)| format!("v{a}.{b}")),
        flash_bytes: d.flash_size.size(),
        crystal: d.crystal_frequency.to_string(),
        features: d.features,
        mac: d.mac_address,
    };
    // Start the program on the chip again.
    let _ = f.connection().reset();
    Ok(out)
}

/// Write `data` at `addr`. A firmware image must be built for the connected chip.
pub fn write(
    port: &str,
    addr: u32,
    data: &[u8],
    on: &mut dyn FnMut(Progress),
) -> Result<ChipInfo, FlashError> {
    let mut f = connect(port, Some(460_800))?;
    let chip = chip_from(f.chip());
    if let Some(img) = crate::image::chip_of(data)
        && img != EspChip::Other
        && img != chip
    {
        return Err(FlashError::WrongChip {
            image: img.label().into(),
            chip: chip.label().into(),
        });
    }
    f.write_bin_to_flash(addr, data, &mut Report(on))?;
    let info = ChipInfo {
        chip,
        name: f.chip().to_string(),
        revision: None,
        flash_bytes: 0,
        crystal: String::new(),
        features: Vec::new(),
        mac: None,
    };
    let _ = f.connection().reset();
    Ok(info)
}

/// Erase the whole flash: the program and everything it stored are gone.
pub fn erase(port: &str) -> Result<(), FlashError> {
    let mut f = connect(port, None)?;
    f.erase_flash()?;
    let _ = f.connection().reset();
    Ok(())
}

/// MicroPython that went onto the board.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    pub chip: EspChip,
    /// `ESP32_GENERIC_S3-SPIRAM_OCT`.
    pub build: String,
    /// `v1.29.0`.
    pub version: String,
    /// The embedded PSRAM, when the chip says (ESP32-S3).
    pub psram_mb: Option<u32>,
}

/// The official image for a build: its bytes and version. The download is the caller's.
pub type Fetch<'a> =
    dyn FnMut(&crate::micropython::Build) -> Result<(Vec<u8>, String), String> + 'a;

/// Put MicroPython on the board in one bootloader session: find the chip (and on an ESP32-S3
/// whether its PSRAM is octal), get the matching official image, erase the flash, write it at
/// its address and restart.
pub fn install_micropython(
    port: &str,
    fetch: &mut Fetch,
    on: &mut dyn FnMut(Progress),
) -> Result<Installed, FlashError> {
    use crate::micropython::{S3_EFUSE_BLOCK1, build_for, s3_octal, s3_psram_mb};
    on(Progress::Stage { step: "chip" });
    let mut f = connect(port, Some(460_800))?;
    let chip = chip_from(f.chip());
    let psram_mb = if chip == EspChip::Esp32S3 {
        let c = f.connection();
        let w4 = c.read_reg(S3_EFUSE_BLOCK1 + 16)?;
        let w5 = c.read_reg(S3_EFUSE_BLOCK1 + 20)?;
        s3_psram_mb(w4, w5)
    } else {
        None
    };
    let build = build_for(chip, s3_octal(psram_mb)).ok_or_else(|| {
        FlashError::Esp(format!(
            "для {} на micropython.org нет готовой сборки MicroPython",
            chip.label()
        ))
    })?;
    on(Progress::Stage { step: "download" });
    let (data, version) = fetch(&build).map_err(FlashError::Esp)?;
    match crate::image::chip_of(&data) {
        Some(img) if img == chip => {}
        Some(img) => {
            return Err(FlashError::WrongChip {
                image: img.label().into(),
                chip: chip.label().into(),
            });
        }
        None => return Err(FlashError::NotImage),
    }
    on(Progress::Stage { step: "erase" });
    f.erase_flash()?;
    on(Progress::Stage { step: "write" });
    f.write_bin_to_flash(build.addr, &data, &mut Report(on))?;
    let _ = f.connection().reset();
    Ok(Installed {
        chip,
        build: build.name(),
        version,
        psram_mb,
    })
}

/// How much of the flash one read asks for: small enough to show progress, each piece is still
/// checked against the chip's own MD5.
const READ_PIECE: u32 = 256 * 1024;

/// Copy the whole flash into `file` (a backup that [`write`] at 0 puts back). The flash is read
/// in pieces so `on` hears how far it got; the file appears only once all of it is read.
pub fn backup(port: &str, file: &Path, on: &mut dyn FnMut(Progress)) -> Result<u32, FlashError> {
    let mut f = connect(port, Some(460_800))?;
    let size = f.device_info()?.flash_size.size();
    on(Progress::Start {
        addr: 0,
        total: size as usize,
    });
    let part = file.with_extension("part");
    let mut data = Vec::with_capacity(size as usize);
    let result = (|| {
        for (offset, len) in pieces(size, READ_PIECE) {
            f.read_flash(offset, len, 0x1000, 64, part.clone())?;
            data.extend(std::fs::read(&part).map_err(|e| FlashError::Esp(e.to_string()))?);
            on(Progress::Step { done: data.len() });
        }
        std::fs::write(file, &data).map_err(|e| FlashError::Esp(e.to_string()))
    })();
    let _ = std::fs::remove_file(&part);
    let _ = f.connection().reset();
    result?;
    on(Progress::Done);
    Ok(size)
}

/// `(offset, length)` of each piece that covers `size` bytes.
fn pieces(size: u32, piece: u32) -> Vec<(u32, u32)> {
    (0..size.div_ceil(piece))
        .map(|i| (i * piece, piece.min(size - i * piece)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::pieces;

    #[test]
    fn pieces_cover_the_flash_once() {
        assert_eq!(pieces(16 << 20, 256 << 10).len(), 64);
        assert_eq!(pieces(600, 256), vec![(0, 256), (256, 256), (512, 88)]);
        assert_eq!(pieces(512, 256), vec![(0, 256), (256, 256)]);
        assert!(pieces(0, 256).is_empty());
    }
}
