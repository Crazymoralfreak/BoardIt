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
    Start { addr: u32, total: usize },
    Step { done: usize },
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

/// Copy the whole flash into `file` (a backup that [`write`] at 0 puts back).
pub fn backup(port: &str, file: &Path) -> Result<u32, FlashError> {
    let mut f = connect(port, Some(460_800))?;
    let size = f.device_info()?.flash_size.size();
    f.read_flash(0, size, 0x1000, 64, file.to_path_buf())?;
    let _ = f.connection().reset();
    Ok(size)
}
