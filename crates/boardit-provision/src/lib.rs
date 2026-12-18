//! Cold start (FR 3.3): turn a blank card into a board that joins Wi-Fi with SSH on
//! and the user's key installed, then wait for it to appear on the network.
//!
//! Flow: [`images`] (pick + download + verify) → [`disks`] (write the card) →
//! [`bootfs`] + [`firstboot`] (first-boot config) → discovery waits for the hostname.

pub mod bootfs;
pub mod disks;
pub mod firstboot;
pub mod images;
pub mod settings;

pub use firstboot::Format;
pub use settings::{BoardSettings, Wifi};

/// Render the first-boot config for `settings` and write it to a mounted boot partition.
pub fn configure_bootfs(
    dir: &std::path::Path,
    settings: &BoardSettings,
) -> Result<bootfs::Bootfs, ConfigureError> {
    settings.validate()?;
    let fs = bootfs::detect(dir)?;
    bootfs::write(dir, &firstboot::render(fs.format, settings))?;
    if settings.usb_gadget {
        bootfs::enable_usb_gadget(dir)?;
    }
    Ok(bootfs::detect(dir)?)
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigureError {
    #[error(transparent)]
    Settings(#[from] settings::SettingsError),
    #[error(transparent)]
    Bootfs(#[from] bootfs::BootfsError),
}
