//! ESP firmware images: which chip an image is built for, so a wrong file never reaches a
//! chip. Layout of `esp_image_header_t`: magic 0xE9 at 0, chip id (u16, little endian) at 12.

use boardit_core::board::EspChip;

pub const MAGIC: u8 = 0xE9;

/// The chip a firmware image (application or merged image) is built for.
/// `None` when the data is not an ESP image at all.
pub fn chip_of(data: &[u8]) -> Option<EspChip> {
    // A merged image starts with the bootloader: at 0x1000 on ESP32 and ESP32-S2,
    // at 0 on the newer chips.
    for off in [0usize, 0x1000] {
        if data.get(off) != Some(&MAGIC) || data.len() < off + 24 {
            continue;
        }
        let id = u16::from_le_bytes([data[off + 12], data[off + 13]]);
        return Some(match id {
            0 => EspChip::Esp32,
            2 => EspChip::Esp32S2,
            5 => EspChip::Esp32C3,
            9 => EspChip::Esp32S3,
            13 => EspChip::Esp32C6,
            16 => EspChip::Esp32H2,
            _ => EspChip::Other,
        });
    }
    None
}

/// Where a merged image (bootloader + partitions + app) goes on this chip.
pub fn merged_offset(chip: EspChip) -> u32 {
    match chip {
        EspChip::Esp32 | EspChip::Esp32S2 => 0x1000,
        _ => 0x0,
    }
}

/// Where the application alone goes with the default partition table.
pub const APP_OFFSET: u32 = 0x10000;

/// A merged image whose bootloader sits at 0x1000 (ESP32 / ESP32-S2 MicroPython builds)
/// is padded with 0xFF before it, or starts right at the bootloader.
pub fn starts_with_bootloader_at(data: &[u8]) -> Option<u32> {
    if data.first() == Some(&MAGIC) {
        Some(0)
    } else if data.get(0x1000) == Some(&MAGIC) && data[..0x1000].iter().all(|&b| b == 0xFF) {
        Some(0x1000)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(chip_id: u16) -> Vec<u8> {
        let mut d = vec![0u8; 64];
        d[0] = MAGIC;
        d[12..14].copy_from_slice(&chip_id.to_le_bytes());
        d
    }

    #[test]
    fn chips_from_headers() {
        assert_eq!(chip_of(&image(0)), Some(EspChip::Esp32));
        assert_eq!(chip_of(&image(9)), Some(EspChip::Esp32S3));
        assert_eq!(chip_of(&image(5)), Some(EspChip::Esp32C3));
        assert_eq!(chip_of(&image(77)), Some(EspChip::Other));
        assert_eq!(chip_of(b"not an image at all, just some text......"), None);
        let mut padded = vec![0xFFu8; 0x1000];
        padded.extend(image(0));
        assert_eq!(chip_of(&padded), Some(EspChip::Esp32));
        assert_eq!(starts_with_bootloader_at(&padded), Some(0x1000));
        assert_eq!(starts_with_bootloader_at(&image(9)), Some(0));
    }

    #[test]
    fn offsets() {
        assert_eq!(merged_offset(EspChip::Esp32), 0x1000);
        assert_eq!(merged_offset(EspChip::Esp32S3), 0);
    }
}
