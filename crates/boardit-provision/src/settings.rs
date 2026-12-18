//! What the user chose in the "New board" wizard, and the secret derivations
//! (password hash, Wi-Fi PSK) so plain secrets never reach the card (FR 3.3.10).

use serde::{Deserialize, Serialize};
use sha_crypt::{PasswordHasher, ShaCrypt};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Wifi {
    pub ssid: String,
    /// Plain passphrase as typed; only its PSK is written.
    pub password: String,
    #[serde(default)]
    pub hidden: bool,
    /// ISO 3166 code, e.g. `RU`. Required for Wi-Fi to come up on Raspberry Pi OS.
    pub country: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BoardSettings {
    pub hostname: String,
    pub username: String,
    /// Optional login password (hashed before writing). Without it, key-only login.
    #[serde(default)]
    pub password: Option<String>,
    /// OpenSSH public key lines (BoardIt's own key first).
    pub ssh_keys: Vec<String>,
    /// Allow password logins over SSH. Off by default: keys only.
    #[serde(default)]
    pub ssh_password_auth: bool,
    #[serde(default)]
    pub wifi: Option<Wifi>,
    #[serde(default)]
    pub timezone: Option<String>,
    #[serde(default)]
    pub keymap: Option<String>,
    /// Make the USB-C port a network adapter (USB gadget), so the board can be
    /// reached over one cable without Wi-Fi or a router.
    #[serde(default)]
    pub usb_gadget: bool,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SettingsError {
    #[error("hostname must be 1–63 letters, digits or '-', not starting or ending with '-'")]
    Hostname,
    #[error("username must start with a lowercase letter and contain only a-z, 0-9, '-', '_'")]
    Username,
    #[error("user name 'root' and existing system names are not allowed")]
    ReservedUser,
    #[error("Wi-Fi password must be 8–63 characters")]
    WifiPassword,
    #[error("Wi-Fi country must be a two-letter code")]
    WifiCountry,
    #[error("SSH key is not an OpenSSH public key line")]
    SshKey,
    #[error("without a password or an SSH key nobody could log in")]
    NoLogin,
    #[error("value contains a line break or control character")]
    Control,
}

fn valid_hostname(h: &str) -> bool {
    !h.is_empty()
        && h.len() <= 63
        && !h.starts_with('-')
        && !h.ends_with('-')
        && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn valid_username(u: &str) -> bool {
    let mut chars = u.chars();
    matches!(chars.next(), Some('a'..='z'))
        && u.len() <= 32
        && chars.all(|c| matches!(c, 'a'..='z' | '0'..='9' | '-' | '_'))
}

impl BoardSettings {
    pub fn validate(&self) -> Result<(), SettingsError> {
        if !valid_hostname(&self.hostname) {
            return Err(SettingsError::Hostname);
        }
        if !valid_username(&self.username) {
            return Err(SettingsError::Username);
        }
        if ["root", "daemon", "bin", "sys", "nobody"].contains(&self.username.as_str()) {
            return Err(SettingsError::ReservedUser);
        }
        for k in &self.ssh_keys {
            let parts: Vec<&str> = k.split_whitespace().collect();
            if parts.len() < 2
                || !(parts[0].starts_with("ssh-")
                    || parts[0].starts_with("ecdsa-")
                    || parts[0].starts_with("sk-"))
            {
                return Err(SettingsError::SshKey);
            }
        }
        if self.ssh_keys.is_empty() && self.password.as_deref().is_none_or(str::is_empty) {
            return Err(SettingsError::NoLogin);
        }
        if let Some(w) = &self.wifi {
            if !(8..=63).contains(&w.password.len()) {
                return Err(SettingsError::WifiPassword);
            }
            if w.country.len() != 2 || !w.country.chars().all(|c| c.is_ascii_alphabetic()) {
                return Err(SettingsError::WifiCountry);
            }
        }
        let texts = [
            Some(self.hostname.as_str()),
            Some(self.username.as_str()),
            self.timezone.as_deref(),
            self.keymap.as_deref(),
            self.wifi.as_ref().map(|w| w.ssid.as_str()),
        ];
        let keys = self.ssh_keys.iter().map(String::as_str);
        if texts
            .into_iter()
            .flatten()
            .chain(keys)
            .any(|t| t.chars().any(char::is_control))
        {
            return Err(SettingsError::Control);
        }
        Ok(())
    }
}

/// SHA-512-crypt (`$6$...`), the format `/etc/shadow` and cloud-init `passwd` expect.
pub fn hash_password(password: &str) -> String {
    let salt: [u8; 12] = rand::random();
    hash_password_with_salt(password, &salt)
}

pub(crate) fn hash_password_with_salt(password: &str, salt: &[u8]) -> String {
    ShaCrypt::SHA512
        .hash_password_with_salt(password.as_bytes(), salt)
        .expect("sha-crypt accepts any password")
        .to_string()
}

/// WPA2 pre-shared key: PBKDF2-HMAC-SHA1(passphrase, ssid, 4096, 32), as 64 hex digits.
/// NetworkManager and wpa_supplicant accept it in place of the passphrase.
pub fn wpa_psk(ssid: &str, passphrase: &str) -> String {
    let mut key = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<sha1::Sha1>(passphrase.as_bytes(), ssid.as_bytes(), 4096, &mut key);
    hex::encode(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok() -> BoardSettings {
        BoardSettings {
            hostname: "pi-field-01".into(),
            username: "alice".into(),
            password: None,
            ssh_keys: vec!["ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIExample boardit".into()],
            ssh_password_auth: false,
            wifi: Some(Wifi {
                ssid: "HomeNet".into(),
                password: "correct horse".into(),
                hidden: false,
                country: "RU".into(),
            }),
            timezone: Some("Europe/Moscow".into()),
            keymap: Some("us".into()),
            usb_gadget: false,
        }
    }

    #[test]
    fn validation() {
        assert_eq!(ok().validate(), Ok(()));
        let bad = |f: fn(&mut BoardSettings)| {
            let mut s = ok();
            f(&mut s);
            s.validate().unwrap_err()
        };
        assert_eq!(bad(|s| s.hostname = "-pi".into()), SettingsError::Hostname);
        assert_eq!(bad(|s| s.hostname = "pi_5".into()), SettingsError::Hostname);
        assert_eq!(bad(|s| s.username = "Pi".into()), SettingsError::Username);
        assert_eq!(
            bad(|s| s.username = "root".into()),
            SettingsError::ReservedUser
        );
        assert_eq!(
            bad(|s| s.ssh_keys = vec!["hello".into()]),
            SettingsError::SshKey
        );
        assert_eq!(bad(|s| s.ssh_keys.clear()), SettingsError::NoLogin);
        assert_eq!(
            bad(|s| s.wifi.as_mut().unwrap().password = "short".into()),
            SettingsError::WifiPassword
        );
        assert_eq!(
            bad(|s| s.wifi.as_mut().unwrap().country = "Russia".into()),
            SettingsError::WifiCountry
        );
        assert_eq!(
            bad(|s| s.wifi.as_mut().unwrap().ssid = "a\nb".into()),
            SettingsError::Control
        );
    }

    #[test]
    fn password_hash_matches_glibc_crypt() {
        // Reference from the real board: perl -e 'print crypt("boardit-test", "$6$abcdefgh12345678$")'.
        // crypt takes the salt as text; ours is raw bytes whose crypt-base64 is that text.
        use base64ct::{Base64ShaCrypt, Encoding};
        let salt = Base64ShaCrypt::decode_vec("abcdefgh12345678").unwrap();
        let got = hash_password_with_salt("boardit-test", &salt);
        let want = "$6$abcdefgh12345678$XKtswtUjt19405P5SToj1ewUo1L5zcG3lf7JfFQZurSCRBN7MjD22LZejOW1agAf07wsgfP/NNPUHKLQ4g8nY.";
        // sha-crypt may spell the default rounds explicitly; glibc treats both the same.
        assert_eq!(got.replace("$rounds=5000", ""), want);
        assert!(hash_password("x").starts_with("$6$"));
        assert_ne!(
            hash_password("x"),
            hash_password("x"),
            "salt must be random"
        );
    }

    #[test]
    fn psk_ieee_test_vector() {
        // IEEE 802.11i-2004 Annex H.4.
        assert_eq!(
            wpa_psk("IEEE", "password"),
            "f42c6fc52df0ebef9ebb4b90b38a5f902e83fe1b135a70e23aed762e9710a12e"
        );
    }
}
