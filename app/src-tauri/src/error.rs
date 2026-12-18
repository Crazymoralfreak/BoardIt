use serde::Serialize;

/// Error sent to the UI: a machine `kind` to branch on (e.g. ask for a password on
/// `auth_failed`) and a human `message`.
#[derive(Debug, Serialize)]
pub struct UiError {
    pub kind: String,
    pub message: String,
}

impl UiError {
    pub fn new(kind: &str, message: impl std::fmt::Display) -> Self {
        Self {
            kind: kind.into(),
            message: boardit_core::logging::redact(&message.to_string()).into_owned(),
        }
    }
}

impl From<boardit_ssh::SshError> for UiError {
    fn from(e: boardit_ssh::SshError) -> Self {
        Self::new(e.kind(), e)
    }
}

impl From<boardit_core::profiles::StoreError> for UiError {
    fn from(e: boardit_core::profiles::StoreError) -> Self {
        Self::new("profiles", e)
    }
}

impl From<boardit_provision::images::ImageError> for UiError {
    fn from(e: boardit_provision::images::ImageError) -> Self {
        Self::new("image", e)
    }
}

impl From<boardit_provision::disks::DiskError> for UiError {
    fn from(e: boardit_provision::disks::DiskError) -> Self {
        let kind = match e {
            boardit_provision::disks::DiskError::Permission(_) => "permission",
            _ => "disk",
        };
        Self::new(kind, e)
    }
}

impl From<boardit_provision::ConfigureError> for UiError {
    fn from(e: boardit_provision::ConfigureError) -> Self {
        Self::new("configure", e)
    }
}

pub type UiResult<T> = Result<T, UiError>;
