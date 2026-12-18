//! OS image catalog (the same list Raspberry Pi Imager uses), download with
//! checksum verification, and `.xz` decompression.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use crate::firstboot::Format;

pub const CATALOG_URL: &str = "https://downloads.raspberrypi.com/os_list_imagingutility_v4.json";

#[derive(Debug, thiserror::Error)]
pub enum ImageError {
    #[error("network: {0}")]
    Http(#[from] reqwest::Error),
    #[error("file: {0}")]
    Io(#[from] std::io::Error),
    #[error("bad catalog: {0}")]
    Catalog(String),
    #[error("checksum mismatch: the download is corrupted")]
    Checksum,
    #[error("cancelled")]
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OsImage {
    pub name: String,
    pub description: String,
    pub url: String,
    pub release_date: String,
    pub download_size: u64,
    pub extract_size: u64,
    /// SHA-256 of the decompressed image.
    pub extract_sha256: String,
    pub devices: Vec<String>,
    /// First-boot config the image reads; `None` for images we cannot configure.
    pub format: Option<Format>,
}

#[derive(Deserialize)]
struct RawItem {
    name: Option<String>,
    description: Option<String>,
    url: Option<String>,
    release_date: Option<String>,
    image_download_size: Option<u64>,
    extract_size: Option<u64>,
    extract_sha256: Option<String>,
    #[serde(default)]
    devices: Vec<String>,
    init_format: Option<String>,
    #[serde(default)]
    subitems: Vec<RawItem>,
}

#[derive(Deserialize)]
struct RawCatalog {
    os_list: Vec<RawItem>,
}

fn flatten(items: Vec<RawItem>, out: &mut Vec<OsImage>) {
    for it in items {
        if !it.subitems.is_empty() {
            flatten(it.subitems, out);
            continue;
        }
        let (Some(name), Some(url), Some(sha)) = (it.name, it.url, it.extract_sha256) else {
            continue;
        };
        if !url.ends_with(".img.xz") {
            continue;
        }
        let format = match it.init_format.as_deref() {
            Some("cloudinit-rpi" | "cloudinit") => Some(Format::CloudInit),
            Some("systemd") => Some(Format::CustomToml),
            _ => None,
        };
        out.push(OsImage {
            name,
            description: it.description.unwrap_or_default(),
            url,
            release_date: it.release_date.unwrap_or_default(),
            download_size: it.image_download_size.unwrap_or(0),
            extract_size: it.extract_size.unwrap_or(0),
            extract_sha256: sha.to_lowercase(),
            devices: it.devices,
            format,
        });
    }
}

/// Parse the catalog, keeping only Raspberry Pi OS images we know how to configure.
pub fn parse_catalog(json: &str) -> Result<Vec<OsImage>, ImageError> {
    let raw: RawCatalog =
        serde_json::from_str(json).map_err(|e| ImageError::Catalog(e.to_string()))?;
    let mut out = Vec::new();
    flatten(raw.os_list, &mut out);
    out.retain(|i| i.format.is_some() && i.name.starts_with("Raspberry Pi OS"));
    Ok(out)
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(concat!("BoardIt/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(15))
        .build()
        .expect("http client")
}

pub async fn fetch_catalog() -> Result<Vec<OsImage>, ImageError> {
    let text = client()
        .get(CATALOG_URL)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    parse_catalog(&text)
}

/// Images for a board model tag such as `pi5-64bit`.
pub fn for_device<'a>(images: &'a [OsImage], device: &str) -> Vec<&'a OsImage> {
    images
        .iter()
        .filter(|i| i.devices.iter().any(|d| d == device))
        .collect()
}

/// Where a downloaded, decompressed image is cached.
pub fn cache_path(cache_dir: &Path, image: &OsImage) -> PathBuf {
    let file = image
        .url
        .rsplit('/')
        .next()
        .unwrap_or("image.img.xz")
        .trim_end_matches(".xz");
    cache_dir.join(file)
}

/// Download and decompress `image` into the cache, verifying the SHA-256 of the
/// decompressed bytes. Reuses a cached copy whose checksum matches.
/// `progress(phase, done, total)` with phase `download` or `verify`.
pub async fn ensure_image(
    image: &OsImage,
    cache_dir: &Path,
    mut progress: impl FnMut(&str, u64, u64) + Send,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<PathBuf, ImageError> {
    use std::sync::atomic::Ordering;
    tokio::fs::create_dir_all(cache_dir).await?;
    let dst = cache_path(cache_dir, image);
    if dst.is_file()
        && sha256_file(&dst, |d, t| progress("verify", d, t)).await? == image.extract_sha256
    {
        return Ok(dst);
    }

    let xz = dst.with_extension("img.xz.part");
    let mut resp = client().get(&image.url).send().await?.error_for_status()?;
    let total = resp.content_length().unwrap_or(image.download_size);
    let mut f = tokio::fs::File::create(&xz).await?;
    let mut done = 0u64;
    while let Some(chunk) = resp.chunk().await? {
        if cancel.load(Ordering::Relaxed) {
            drop(f);
            let _ = tokio::fs::remove_file(&xz).await;
            return Err(ImageError::Cancelled);
        }
        f.write_all(&chunk).await?;
        done += chunk.len() as u64;
        progress("download", done, total);
    }
    f.flush().await?;
    drop(f);

    let part = dst.with_extension("img.part");
    let (xz2, part2) = (xz.clone(), part.clone());
    let sha = tokio::task::spawn_blocking(move || decompress(&xz2, &part2))
        .await
        .map_err(|e| ImageError::Io(std::io::Error::other(e)))??;
    let _ = tokio::fs::remove_file(&xz).await;
    if sha != image.extract_sha256 {
        let _ = tokio::fs::remove_file(&part).await;
        return Err(ImageError::Checksum);
    }
    tokio::fs::rename(&part, &dst).await?;
    Ok(dst)
}

/// `.xz` → raw image, returning the SHA-256 of the output.
pub fn decompress(xz: &Path, out: &Path) -> Result<String, ImageError> {
    let mut r =
        xz2::read::XzDecoder::new_multi_decoder(std::io::BufReader::new(std::fs::File::open(xz)?));
    let mut w = std::io::BufWriter::new(std::fs::File::create(out)?);
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        w.write_all(&buf[..n])?;
    }
    w.flush()?;
    Ok(hex::encode(h.finalize()))
}

pub async fn sha256_file(
    path: &Path,
    mut progress: impl FnMut(u64, u64),
) -> Result<String, ImageError> {
    use tokio::io::AsyncReadExt;
    let mut f = tokio::fs::File::open(path).await?;
    let total = f.metadata().await?.len();
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut done = 0;
    loop {
        let n = f.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        done += n as u64;
        progress(done, total);
    }
    Ok(hex::encode(h.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"imager":{},"os_list":[
      {"name":"Raspberry Pi OS (64-bit)","description":"Trixie","url":"https://x/a/2026-12-16-raspios-trixie-arm64.img.xz",
       "extract_size":5,"extract_sha256":"AB","image_download_size":3,"release_date":"2026-12-16",
       "init_format":"cloudinit-rpi","devices":["pi5-64bit","pi4-64bit"]},
      {"name":"Raspberry Pi OS (other)","subitems":[
        {"name":"Raspberry Pi OS (Legacy, 64-bit) Lite","url":"https://x/b.img.xz","extract_sha256":"cd",
         "init_format":"systemd","devices":["pi5-64bit"]}]},
      {"name":"Other OS","url":"https://x/c.img.xz","extract_sha256":"ef","devices":["pi5-64bit"]},
      {"name":"Misc utility images","subitems_url":"https://x/u.json"}
    ]}"#;

    #[test]
    fn catalog() {
        let list = parse_catalog(SAMPLE).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].format, Some(Format::CloudInit));
        assert_eq!(list[0].extract_sha256, "ab");
        assert_eq!(list[1].format, Some(Format::CustomToml));
        assert_eq!(for_device(&list, "pi4-64bit").len(), 1);
        assert_eq!(
            cache_path(Path::new("/c"), &list[0]),
            Path::new("/c").join("2026-12-16-raspios-trixie-arm64.img")
        );
    }

    #[test]
    fn xz_roundtrip() {
        let dir = std::env::temp_dir().join(format!("boardit-xz-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let data = b"boardit image bytes".repeat(1000);
        let mut enc = xz2::write::XzEncoder::new(Vec::new(), 1);
        enc.write_all(&data).unwrap();
        std::fs::write(dir.join("a.img.xz"), enc.finish().unwrap()).unwrap();
        let sha = decompress(&dir.join("a.img.xz"), &dir.join("a.img")).unwrap();
        assert_eq!(sha, hex::encode(Sha256::digest(&data)));
        assert_eq!(std::fs::read(dir.join("a.img")).unwrap(), data);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
