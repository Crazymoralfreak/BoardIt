//! Minimal OpenSSH client config (`~/.ssh/config`) reader.
//!
//! Supports what BoardIt needs to reuse a user's existing setup: `Host` blocks with
//! `HostName`, `User`, `Port`, `IdentityFile`, `HostKeyAlias`. Like OpenSSH, the first
//! value found for a key wins, and `Host *` blocks supply defaults. `Match` and
//! `Include` are not supported; such blocks are skipped.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// One `Host` alias (no wildcards) with its effective settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostEntry {
    pub alias: String,
    pub hostname: String,
    pub user: Option<String>,
    pub port: u16,
    pub identity_files: Vec<PathBuf>,
    pub host_key_alias: Option<String>,
}

#[derive(Default, Debug)]
struct Block {
    patterns: Vec<String>,
    hostname: Option<String>,
    user: Option<String>,
    port: Option<u16>,
    identity_files: Vec<String>,
    host_key_alias: Option<String>,
}

fn parse_blocks(text: &str) -> Vec<Block> {
    let mut blocks = vec![Block {
        patterns: vec!["*".into()],
        ..Default::default()
    }];
    let mut skipping = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = match line.split_once(|c: char| c.is_whitespace() || c == '=') {
            Some((k, v)) => (
                k.to_ascii_lowercase(),
                v.trim_start_matches(['=', ' ', '\t']).trim(),
            ),
            None => continue,
        };
        let value = value.trim_matches('"');
        match key.as_str() {
            "host" => {
                skipping = false;
                blocks.push(Block {
                    patterns: value.split_whitespace().map(str::to_owned).collect(),
                    ..Default::default()
                });
            }
            "match" => skipping = true,
            _ if skipping => {}
            _ => {
                let b = blocks.last_mut().expect("at least one block");
                match key.as_str() {
                    "hostname" if b.hostname.is_none() => b.hostname = Some(value.into()),
                    "user" if b.user.is_none() => b.user = Some(value.into()),
                    "port" if b.port.is_none() => b.port = value.parse().ok(),
                    "identityfile" => b.identity_files.push(value.into()),
                    "hostkeyalias" if b.host_key_alias.is_none() => {
                        b.host_key_alias = Some(value.into())
                    }
                    _ => {}
                }
            }
        }
    }
    blocks
}

/// Glob match for ssh patterns (`*`, `?`, leading `!` negation is treated as no-match).
fn pattern_matches(pattern: &str, host: &str) -> bool {
    if pattern.starts_with('!') {
        return false;
    }
    fn rec(p: &[u8], h: &[u8]) -> bool {
        match (p.first(), h.first()) {
            (None, None) => true,
            (Some(b'*'), _) => rec(&p[1..], h) || (!h.is_empty() && rec(p, &h[1..])),
            (Some(b'?'), Some(_)) => rec(&p[1..], &h[1..]),
            (Some(a), Some(b)) if a.eq_ignore_ascii_case(b) => rec(&p[1..], &h[1..]),
            _ => false,
        }
    }
    rec(pattern.as_bytes(), host.as_bytes())
}

fn expand_tilde(p: &str, home: Option<&Path>) -> PathBuf {
    match (p.strip_prefix("~/").or_else(|| p.strip_prefix("~\\")), home) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(p),
    }
}

/// Settings for `host` as `ssh host` would resolve them.
pub fn resolve(text: &str, host: &str, home: Option<&Path>) -> HostEntry {
    let blocks = parse_blocks(text);
    let mut e = HostEntry {
        alias: host.to_owned(),
        hostname: String::new(),
        user: None,
        port: 22,
        identity_files: Vec::new(),
        host_key_alias: None,
    };
    let mut hostname = None;
    let mut port = None;
    for b in blocks
        .iter()
        .filter(|b| b.patterns.iter().any(|p| pattern_matches(p, host)))
    {
        hostname = hostname.or(b.hostname.clone());
        e.user = e.user.take().or(b.user.clone());
        port = port.or(b.port);
        e.host_key_alias = e.host_key_alias.take().or(b.host_key_alias.clone());
        e.identity_files
            .extend(b.identity_files.iter().map(|p| expand_tilde(p, home)));
    }
    e.hostname = hostname.unwrap_or_else(|| host.to_owned());
    e.port = port.unwrap_or(22);
    e
}

/// Every concrete alias (no wildcards) in the config, resolved.
pub fn concrete_hosts(text: &str, home: Option<&Path>) -> Vec<HostEntry> {
    let mut out: Vec<HostEntry> = Vec::new();
    for b in parse_blocks(text) {
        for p in &b.patterns {
            if p.contains(['*', '?', '!']) || out.iter().any(|e| &e.alias == p) {
                continue;
            }
            out.push(resolve(text, p, home));
        }
    }
    out
}

/// `~/.ssh/config` of the current user, if present.
pub fn user_config() -> Option<(String, PathBuf)> {
    let home = std::env::home_dir()?;
    let text = std::fs::read_to_string(home.join(".ssh").join("config")).ok()?;
    Some((text, home))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CFG: &str = r#"
# comment
Host garden-pi
    HostName raspberrypi.local
    AddressFamily inet
    HostKeyAlias 192.168.1.50
    User alice
    IdentityFile ~/.ssh/garden_pi
    IdentitiesOnly yes

Host lab-*
    User pi
    Port 2222

Host lab-01
    HostName 10.0.0.5

Match host foo
    User ignored

Host *
    User fallback
    IdentityFile ~/.ssh/id_ed25519
"#;

    #[test]
    fn resolves_concrete_alias() {
        let home = Path::new("/home/u");
        let e = resolve(CFG, "garden-pi", Some(home));
        assert_eq!(e.hostname, "raspberrypi.local");
        assert_eq!(e.user.as_deref(), Some("alice"));
        assert_eq!(e.port, 22);
        assert_eq!(e.host_key_alias.as_deref(), Some("192.168.1.50"));
        assert_eq!(
            e.identity_files,
            vec![home.join(".ssh/garden_pi"), home.join(".ssh/id_ed25519")]
        );
    }

    #[test]
    fn first_value_wins_and_wildcards_apply() {
        let e = resolve(CFG, "lab-01", None);
        assert_eq!(e.hostname, "10.0.0.5");
        assert_eq!(e.user.as_deref(), Some("pi"));
        assert_eq!(e.port, 2222);
    }

    #[test]
    fn unknown_host_uses_defaults() {
        let e = resolve(CFG, "raspberrypi.local", None);
        assert_eq!(e.hostname, "raspberrypi.local");
        assert_eq!(e.user.as_deref(), Some("fallback"));
    }

    #[test]
    fn lists_only_concrete_hosts() {
        let names: Vec<_> = concrete_hosts(CFG, None)
            .into_iter()
            .map(|e| e.alias)
            .collect();
        assert_eq!(names, vec!["garden-pi", "lab-01"]);
    }

    #[test]
    fn glob() {
        assert!(pattern_matches("lab-*", "lab-01"));
        assert!(pattern_matches("pi?", "pi5"));
        assert!(!pattern_matches("lab-*", "lib-01"));
        assert!(!pattern_matches("!lab", "lab"));
    }
}
