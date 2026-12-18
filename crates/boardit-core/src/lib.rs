//! BoardIt core: domain model shared by discovery, SSH, diagnostics and UI,
//! plus cross-cutting infrastructure (logging with secret redaction, app paths).

pub mod board;
pub mod device;
pub mod docs;
pub mod history;
pub mod logging;
pub mod paths;
pub mod profiles;
pub mod settings;
pub mod store;
pub mod support;
pub mod wol;

pub use device::{Device, DeviceId, DiscoverySource, MacAddr, SshStatus, Tier, Transport};
