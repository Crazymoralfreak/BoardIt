//! First-boot configuration written to the card's boot partition (FR 3.3.4).
//!
//! * Trixie and newer: cloud-init NoCloud seed (`user-data`, `network-config`,
//!   `meta-data`), as Raspberry Pi Imager 2 writes it.
//! * Bookworm: `custom.toml`, read by `raspberrypi-sys-mods` `init_config`.
//!
//! Every user-supplied string is emitted JSON-quoted, which is a valid YAML and TOML
//! string literal, so no value can break out of its field.

use serde::Serialize;

use crate::settings::{BoardSettings, hash_password, wpa_psk};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    CloudInit,
    CustomToml,
}

/// A file to put on the boot partition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BootFile {
    pub name: &'static str,
    pub contents: String,
}

fn q(s: &str) -> String {
    serde_json::to_string(s).expect("string serializes")
}

/// Groups the first user gets on Raspberry Pi OS (same as the default image user).
const GROUPS: &str =
    "users,adm,dialout,audio,netdev,video,plugdev,cdrom,games,input,gpio,spi,i2c,render,sudo";

/// Password hash for the user: the chosen one, or a random unguessable one when the
/// user wants key-only login (sudo still works: the first user gets NOPASSWD).
fn password_hash(s: &BoardSettings) -> (String, bool) {
    match s.password.as_deref().filter(|p| !p.is_empty()) {
        Some(p) => (hash_password(p), true),
        None => {
            let random: [u8; 24] = rand::random();
            (hash_password(&hex::encode(random)), false)
        }
    }
}

pub fn render(format: Format, s: &BoardSettings) -> Vec<BootFile> {
    match format {
        Format::CloudInit => cloud_init(s),
        Format::CustomToml => vec![custom_toml(s)],
    }
}

fn cloud_init(s: &BoardSettings) -> Vec<BootFile> {
    let (hash, has_password) = password_hash(s);
    let mut u = String::from("#cloud-config\n# Written by BoardIt\n");
    u += &format!("hostname: {}\nmanage_etc_hosts: true\n", q(&s.hostname));
    if let Some(tz) = &s.timezone {
        u += &format!("timezone: {}\n", q(tz));
    }
    if let Some(k) = &s.keymap {
        u += &format!("keyboard:\n  model: pc105\n  layout: {}\n", q(k));
    }
    u += "users:\n";
    u += &format!("  - name: {}\n", q(&s.username));
    u += &format!("    groups: {}\n", q(GROUPS));
    u += "    shell: /bin/bash\n";
    u += "    sudo: \"ALL=(ALL) NOPASSWD:ALL\"\n";
    u += &format!("    lock_passwd: {}\n", !has_password);
    u += &format!("    passwd: {}\n", q(&hash));
    if !s.ssh_keys.is_empty() {
        u += "    ssh_authorized_keys:\n";
        for k in &s.ssh_keys {
            u += &format!("      - {}\n", q(k.trim()));
        }
    }
    u += "enable_ssh: true\n";
    u += &format!("ssh_pwauth: {}\n", s.ssh_password_auth);
    if let Some(w) = &s.wifi {
        // Sets the regulatory domain and unblocks rfkill, as Imager does.
        u += &format!(
            "runcmd:\n  - [raspi-config, nonint, do_wifi_country, {}]\n",
            q(&w.country.to_uppercase())
        );
    }

    let mut n = String::from("# Written by BoardIt\nnetwork:\n  version: 2\n");
    if let Some(w) = &s.wifi {
        n += "  wifis:\n    renderer: NetworkManager\n    wlan0:\n      dhcp4: true\n      optional: true\n";
        n += &format!(
            "      regulatory-domain: {}\n",
            q(&w.country.to_uppercase())
        );
        n += "      access-points:\n";
        n += &format!("        {}:\n", q(&w.ssid));
        n += &format!(
            "          password: {}\n",
            q(&wpa_psk(&w.ssid, &w.password))
        );
        if w.hidden {
            n += "          hidden: true\n";
        }
    }
    n += "  ethernets:\n    eth0:\n      dhcp4: true\n      optional: true\n";

    // A fresh instance id makes cloud-init treat the card as a new machine.
    let id: [u8; 8] = rand::random();
    let m = format!(
        "# Written by BoardIt\ndsmode: local\ninstance_id: boardit-{}\n",
        hex::encode(id)
    );

    vec![
        BootFile {
            name: "user-data",
            contents: u,
        },
        BootFile {
            name: "network-config",
            contents: n,
        },
        BootFile {
            name: "meta-data",
            contents: m,
        },
    ]
}

fn custom_toml(s: &BoardSettings) -> BootFile {
    let (hash, _) = password_hash(s);
    let mut t = String::from("# Written by BoardIt\nconfig_version = 1\n\n[system]\n");
    t += &format!(
        "hostname = {}\n\n[user]\nname = {}\npassword = {}\npassword_encrypted = true\n\n",
        q(&s.hostname),
        q(&s.username),
        q(&hash)
    );
    t += &format!(
        "[ssh]\nenabled = true\npassword_authentication = {}\n",
        s.ssh_password_auth
    );
    if !s.ssh_keys.is_empty() {
        let keys: Vec<String> = s.ssh_keys.iter().map(|k| q(k.trim())).collect();
        t += &format!("authorized_keys = [ {} ]\n", keys.join(", "));
    }
    if let Some(w) = &s.wifi {
        t += &format!(
            "\n[wlan]\nssid = {}\npassword = {}\npassword_encrypted = true\nhidden = {}\ncountry = {}\n",
            q(&w.ssid),
            q(&wpa_psk(&w.ssid, &w.password)),
            w.hidden,
            q(&w.country.to_uppercase())
        );
    }
    if s.timezone.is_some() || s.keymap.is_some() {
        t += "\n[locale]\n";
        if let Some(k) = &s.keymap {
            t += &format!("keymap = {}\n", q(k));
        }
        if let Some(tz) = &s.timezone {
            t += &format!("timezone = {}\n", q(tz));
        }
    }
    BootFile {
        name: "custom.toml",
        contents: t,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Wifi;

    fn settings() -> BoardSettings {
        BoardSettings {
            hostname: "pi-lab".into(),
            username: "alice".into(),
            password: None,
            ssh_keys: vec!["ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIExample boardit@pc".into()],
            ssh_password_auth: false,
            wifi: Some(Wifi {
                ssid: "Home \"Net\": 5G".into(),
                password: "correct horse".into(),
                hidden: true,
                country: "ru".into(),
            }),
            timezone: Some("Europe/Moscow".into()),
            keymap: Some("us".into()),
            usb_gadget: false,
        }
    }

    #[test]
    fn cloud_init_files() {
        let files = render(Format::CloudInit, &settings());
        let names: Vec<_> = files.iter().map(|f| f.name).collect();
        assert_eq!(names, ["user-data", "network-config", "meta-data"]);
        let u = &files[0].contents;
        assert!(u.starts_with("#cloud-config\n"));
        assert!(u.contains("hostname: \"pi-lab\""));
        assert!(u.contains("enable_ssh: true"));
        assert!(u.contains("ssh_pwauth: false"));
        assert!(
            u.contains("lock_passwd: true"),
            "key-only user has a locked password"
        );
        assert!(u.contains("passwd: \"$6$"));
        assert!(u.contains("- \"ssh-ed25519 AAAA"));
        let n = &files[1].contents;
        // The tricky SSID stays one quoted key; the plain passphrase never appears.
        assert!(n.contains(r#""Home \"Net\": 5G":"#), "{n}");
        assert!(!n.contains("correct horse"));
        assert!(n.contains("regulatory-domain: \"RU\""));
        assert!(n.contains("hidden: true"));
    }

    #[test]
    fn custom_toml_file() {
        let mut s = settings();
        s.password = Some("s3cret-pass".into());
        let f = &render(Format::CustomToml, &s)[0];
        assert_eq!(f.name, "custom.toml");
        let t = &f.contents;
        assert!(t.contains("[user]\nname = \"alice\"\npassword = \"$6$"));
        assert!(t.contains("password_encrypted = true"));
        assert!(!t.contains("s3cret-pass"));
        assert!(!t.contains("correct horse"));
        assert!(t.contains("authorized_keys = [ \"ssh-ed25519"));
        assert!(t.contains("country = \"RU\""));
    }

    #[test]
    fn instance_id_is_fresh() {
        let a = render(Format::CloudInit, &settings());
        let b = render(Format::CloudInit, &settings());
        assert_ne!(a[2].contents, b[2].contents);
    }
}
