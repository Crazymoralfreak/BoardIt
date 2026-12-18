//! Cleaning text for a support bundle: secrets, addresses and names are cut out, so the
//! bundle can be attached to a public issue.

use std::sync::LazyLock;

use regex::Regex;

use crate::logging::redact;

static IPV4: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:25[0-5]|2[0-4]\d|1?\d?\d)(?:\.(?:25[0-5]|2[0-4]\d|1?\d?\d)){3}\b")
        .expect("re")
});
static IPV6: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:[0-9a-f]{1,4}:){2,7}[0-9a-f]{1,4}\b|(?i)\bfe80::[0-9a-f:%]+").expect("re")
});
static MAC: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b[0-9a-f]{2}(?:[:-][0-9a-f]{2}){5}\b").expect("re"));
static EMAIL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}\b").expect("re"));
static HOME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:[a-z]:\\users\\|/home/|/users/)[^\\/\s'\x22\[]+").expect("re")
});
static HOST_KEY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"SHA256:[A-Za-z0-9+/=]{20,}").expect("re"));

/// Replaces secrets, IP and MAC addresses, e-mails, home folders, and every given name
/// (board names, host names, user names, Wi-Fi networks) with placeholders.
pub struct Scrubber {
    names: Vec<(String, String)>,
}

impl Scrubber {
    /// `names`: (text to hide, what kind it is — "board", "user", "wifi"…).
    pub fn new(names: impl IntoIterator<Item = (String, &'static str)>) -> Self {
        let mut seen: Vec<(String, String)> = Vec::new();
        let mut count = std::collections::HashMap::<&str, usize>::new();
        for (n, kind) in names {
            let n = n.trim().to_owned();
            // Too short or too common to replace safely.
            if n.chars().count() < 3
                || ["pi", "root", "raspberrypi", "localhost"].contains(&n.to_lowercase().as_str())
            {
                continue;
            }
            if seen.iter().any(|(x, _)| x.eq_ignore_ascii_case(&n)) {
                continue;
            }
            let c = count.entry(kind).or_insert(0);
            *c += 1;
            seen.push((n, format!("[{kind}{c}]")));
        }
        // Longer names first, so "garden-pi-2" goes before "garden-pi".
        seen.sort_by_key(|(n, _)| std::cmp::Reverse(n.len()));
        Scrubber { names: seen }
    }

    pub fn clean(&self, text: &str) -> String {
        let mut s = redact(text).into_owned();
        // Names first: `user@board.local` must not be taken for an e-mail address.
        for (name, tag) in &self.names {
            let re = Regex::new(&format!(r"(?i){}", regex::escape(name))).expect("escaped");
            s = re.replace_all(&s, tag.as_str()).into_owned();
        }
        s = HOST_KEY.replace_all(&s, "[hostkey]").into_owned();
        s = EMAIL.replace_all(&s, "[email]").into_owned();
        s = MAC.replace_all(&s, "[mac]").into_owned();
        s = IPV6.replace_all(&s, "[ip6]").into_owned();
        s = IPV4
            .replace_all(&s, |c: &regex::Captures| {
                let ip = &c[0];
                // Keep the well-known ones: they say something and identify nobody.
                if ip == "127.0.0.1" || ip == "0.0.0.0" || ip.starts_with("255.") {
                    ip.to_owned()
                } else {
                    "[ip]".to_owned()
                }
            })
            .into_owned();
        HOME.replace_all(&s, "[home]").into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_addresses_names_and_secrets() {
        let sc = Scrubber::new([
            ("garden-pi".to_owned(), "board"),
            ("alice".to_owned(), "user"),
            ("HomeNet 5G".to_owned(), "wifi"),
            ("pi".to_owned(), "user"),
        ]);
        let input = "connect alice@garden-pi.local (192.168.1.50, fe80::1ff:fe23:4567:890a) \
mac dc:a6:32:01:02:03 wifi=HomeNet 5G password=hunter2 mail me@example.com \
log C:\\Users\\alice\\AppData /home/alice/x key SHA256:abcdefghijklmnopqrstuvwxyz0123456789 \
local 127.0.0.1 user pi";
        let out = sc.clean(input);
        for bad in [
            "alice",
            "garden",
            "192.168",
            "fe80",
            "dc:a6",
            "HomeNet",
            "hunter2",
            "example.com",
            "abcdefghij",
        ] {
            assert!(!out.contains(bad), "{bad} left in: {out}");
        }
        assert!(
            out.contains("[board1]") && out.contains("[user1]") && out.contains("[wifi1]"),
            "{out}"
        );
        assert!(out.contains("127.0.0.1"), "{out}");
        assert!(out.contains("user pi"), "short common names stay: {out}");
    }
}
