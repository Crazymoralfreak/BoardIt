//! MicroPython in one step: which official build fits the chip, where its newest release is on
//! micropython.org and at which flash address it goes. The download itself is the caller's.

use boardit_core::board::EspChip;
use serde::Serialize;

/// An official MicroPython build for one chip.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Build {
    /// The board name on micropython.org: `ESP32_GENERIC_S3`.
    pub board: &'static str,
    /// `SPIRAM_OCT` for an ESP32-S3 with octal PSRAM; the plain build finds quad PSRAM itself.
    pub variant: Option<&'static str>,
    /// Where the image is written: 0x1000 on ESP32 and ESP32-S2, 0 on the newer chips.
    pub addr: u32,
}

impl Build {
    /// What the board is called in file names: `ESP32_GENERIC_S3-SPIRAM_OCT`.
    pub fn name(&self) -> String {
        match self.variant {
            Some(v) => format!("{}-{v}", self.board),
            None => self.board.to_owned(),
        }
    }

    /// The board's download page, which lists every release.
    pub fn page(&self) -> String {
        format!("https://micropython.org/download/{}/", self.board)
    }
}

/// The build for `chip`; `None` for chips micropython.org has no generic build for.
pub fn build_for(chip: EspChip, octal_psram: bool) -> Option<Build> {
    let (board, addr) = match chip {
        EspChip::Esp32 => ("ESP32_GENERIC", 0x1000),
        EspChip::Esp32S2 => ("ESP32_GENERIC_S2", 0x1000),
        EspChip::Esp32S3 => ("ESP32_GENERIC_S3", 0),
        EspChip::Esp32C3 => ("ESP32_GENERIC_C3", 0),
        EspChip::Esp32C6 => ("ESP32_GENERIC_C6", 0),
        _ => return None,
    };
    let variant = (chip == EspChip::Esp32S3 && octal_psram).then_some("SPIRAM_OCT");
    Some(Build {
        board,
        variant,
        addr,
    })
}

/// Where eFuse block 1 of an ESP32-S3 is read; its words 4 and 5 hold the PSRAM size.
pub const S3_EFUSE_BLOCK1: u32 = 0x6000_7044;

/// The size of the ESP32-S3's embedded PSRAM in MB from eFuse words 4 and 5 of block 1, the
/// way esptool decodes it; `None` when there is none.
pub fn s3_psram_mb(word4: u32, word5: u32) -> Option<u32> {
    let cap = (((word5 >> 19) & 1) << 2) | ((word4 >> 3) & 3);
    match cap {
        1 => Some(8),
        2 => Some(2),
        3 => Some(16),
        4 => Some(4),
        _ => None,
    }
}

/// The 8 and 16 MB parts (ESP32-S3R8, R8V, R16V) carry octal PSRAM; the 2 MB ones quad.
pub fn s3_octal(psram_mb: Option<u32>) -> bool {
    matches!(psram_mb, Some(8 | 16))
}

/// The newest stable release on the board's page: its full URL and version (`v1.29.0`).
/// Previews and other file types (`.uf2`, `.app-bin`, `.elf`) are skipped.
pub fn newest(html: &str, build: &Build) -> Option<(String, String)> {
    let prefix = format!("/resources/firmware/{}-", build.name());
    let mut best: Option<(&str, String, String)> = None;
    let mut rest = html;
    while let Some(i) = rest.find(&prefix) {
        let tail = &rest[i + prefix.len()..];
        rest = tail;
        let end = tail.find(['"', '\'', ' ', '>']).unwrap_or(tail.len());
        let file = &tail[..end];
        // `20260824-v1.29.0.bin`: a date, then the version. Anything else is another variant
        // (`SPIRAM_OCT-…` after the plain prefix) or a preview.
        let Some(version) = file
            .strip_suffix(".bin")
            .and_then(|f| f.split_once("-v"))
            .filter(|(date, v)| {
                date.len() == 8
                    && date.bytes().all(|b| b.is_ascii_digit())
                    && !v.is_empty()
                    && v.bytes().all(|b| b.is_ascii_digit() || b == b'.')
            })
            .map(|(date, v)| (date, format!("v{v}")))
        else {
            continue;
        };
        if best.as_ref().is_none_or(|(d, _, _)| version.0 > *d) {
            best = Some((
                version.0,
                format!("https://micropython.org{prefix}{file}"),
                version.1,
            ));
        }
    }
    best.map(|(_, url, v)| (url, v))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"
<a href="/resources/firmware/ESP32_GENERIC_S3-20261216-v1.30.0-preview.478.g2c0bd59892.bin">x</a>
<a href="/resources/firmware/ESP32_GENERIC_S3-20260824-v1.29.0.bin">v1.29.0 (latest)</a>
<a href="/resources/firmware/ESP32_GENERIC_S3-20260824-v1.29.0.uf2">.uf2</a>
<a href="/resources/firmware/ESP32_GENERIC_S3-20260824-v1.29.0.app-bin">.app-bin</a>
<a href="/resources/firmware/ESP32_GENERIC_S3-20251209-v1.28.0.bin">v1.28.0</a>
<a href="/resources/firmware/ESP32_GENERIC_S3-SPIRAM_OCT-20261216-v1.30.0-preview.478.g2c0bd59892.bin">x</a>
<a href="/resources/firmware/ESP32_GENERIC_S3-SPIRAM_OCT-20251209-v1.28.0.bin">v1.28.0</a>
<a href="/resources/firmware/ESP32_GENERIC_S3-SPIRAM_OCT-20260824-v1.29.0.bin">v1.29.0 (latest)</a>
<a href="/resources/firmware/ESP32_GENERIC_S3-FLASH_4M-20250415-v1.25.0.bin">v1.25.0</a>
"#;

    #[test]
    fn picks_the_newest_stable_bin_of_the_plain_build() {
        let b = build_for(EspChip::Esp32S3, false).unwrap();
        assert_eq!(
            newest(PAGE, &b),
            Some((
                "https://micropython.org/resources/firmware/ESP32_GENERIC_S3-20260824-v1.29.0.bin"
                    .into(),
                "v1.29.0".into()
            ))
        );
    }

    #[test]
    fn picks_the_octal_build_only_for_octal_psram() {
        let b = build_for(EspChip::Esp32S3, true).unwrap();
        assert_eq!(b.name(), "ESP32_GENERIC_S3-SPIRAM_OCT");
        let (url, v) = newest(PAGE, &b).unwrap();
        assert!(url.ends_with("/ESP32_GENERIC_S3-SPIRAM_OCT-20260824-v1.29.0.bin"));
        assert_eq!(v, "v1.29.0");
        // Octal PSRAM means nothing to the other chips.
        assert_eq!(build_for(EspChip::Esp32C3, true).unwrap().variant, None);
    }

    #[test]
    fn nothing_when_the_page_has_no_release() {
        let b = build_for(EspChip::Esp32C6, false).unwrap();
        assert_eq!(newest(PAGE, &b), None);
        assert_eq!(newest("", &b), None);
    }

    #[test]
    fn addresses_follow_micropython_org() {
        let addr = |c| build_for(c, false).unwrap().addr;
        assert_eq!(addr(EspChip::Esp32), 0x1000);
        assert_eq!(addr(EspChip::Esp32S2), 0x1000);
        assert_eq!(addr(EspChip::Esp32S3), 0);
        assert_eq!(addr(EspChip::Esp32C3), 0);
        assert_eq!(addr(EspChip::Esp32C6), 0);
        assert_eq!(build_for(EspChip::Esp8266, false), None);
        assert_eq!(build_for(EspChip::Other, false), None);
    }

    #[test]
    fn psram_size_from_efuse_like_esptool() {
        assert_eq!(s3_psram_mb(0, 0), None);
        assert_eq!(s3_psram_mb(1 << 3, 0), Some(8));
        assert_eq!(s3_psram_mb(2 << 3, 0), Some(2));
        assert_eq!(s3_psram_mb(3 << 3, 0), Some(16));
        assert_eq!(s3_psram_mb(0, 1 << 19), Some(4));
        // Other bits of the words do not count.
        assert_eq!(s3_psram_mb(!(3 << 3) | (1 << 3), !(1 << 19)), Some(8));
        assert!(s3_octal(Some(8)) && s3_octal(Some(16)));
        assert!(!s3_octal(Some(2)) && !s3_octal(None));
    }
}
