//! Bridge between saved profiles and SSH targets, including `~/.ssh/config` import.

use boardit_core::profiles::{Profile, ProfileSource, ProfileStore};

use crate::Target;
use crate::config::{self, HostEntry};

fn default_user() -> String {
    std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_else(|_| "pi".into())
}

fn target_from_entry(e: &HostEntry) -> Target {
    Target {
        host: e.hostname.clone(),
        port: e.port,
        user: e.user.clone().unwrap_or_else(default_user),
        identity_files: e.identity_files.clone(),
        host_key_alias: e.host_key_alias.clone(),
        addrs: Vec::new(),
    }
}

/// Target for a profile. Profiles imported from `~/.ssh/config` are re-resolved from the
/// file each time, so edits there apply without re-importing.
pub fn target_for_profile(p: &Profile) -> Target {
    if let (Some(alias), Some((text, home))) = (&p.ssh_alias, config::user_config()) {
        let e = config::resolve(&text, alias, Some(&home));
        let mut t = target_from_entry(&e);
        t.addrs = p.last_address.into_iter().collect();
        return t;
    }
    Target {
        host: p.host.clone(),
        port: p.port,
        user: p.user.clone(),
        identity_files: p.identity_files.clone(),
        host_key_alias: p.host_key_alias.clone(),
        addrs: p.last_address.into_iter().collect(),
    }
}

/// Target from what a user typed: a profile name/id, an ssh alias, or `[user@]host[:port]`.
pub fn target_for_input(store: &ProfileStore, input: &str) -> Target {
    if let Some(p) = store.find(input) {
        return target_for_profile(p);
    }
    let (user, rest) = match input.split_once('@') {
        Some((u, r)) => (Some(u.to_owned()), r),
        None => (None, input),
    };
    let (host, port) = match rest.rsplit_once(':') {
        Some((h, p)) if p.parse::<u16>().is_ok() && !h.contains(':') => (h, p.parse().ok()),
        _ => (rest, None),
    };
    let entry = match config::user_config() {
        Some((text, home)) => config::resolve(&text, host, Some(&home)),
        None => config::resolve("", host, None),
    };
    let mut t = target_from_entry(&entry);
    if let Some(u) = user {
        t.user = u;
    }
    if let Some(p) = port {
        t.port = p;
    }
    t
}

/// Add every concrete `Host` alias from `~/.ssh/config` that is not saved yet.
/// Returns how many profiles were added.
pub fn import_ssh_config(store: &mut ProfileStore) -> usize {
    let Some((text, home)) = config::user_config() else {
        return 0;
    };
    let mut added = 0;
    for e in config::concrete_hosts(&text, Some(&home)) {
        if store
            .profiles
            .iter()
            .any(|p| p.ssh_alias.as_deref() == Some(&e.alias))
        {
            continue;
        }
        let mut p = Profile::new(
            &e.alias,
            &e.hostname,
            e.user.clone().unwrap_or_else(default_user),
        );
        p.port = e.port;
        p.identity_files = e.identity_files.clone();
        p.host_key_alias = e.host_key_alias.clone();
        p.ssh_alias = Some(e.alias.clone());
        p.source = ProfileSource::SshConfig;
        store.upsert(p);
        added += 1;
    }
    added
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_profile_maps_to_target() {
        let mut p = Profile::new("pi", "10.0.0.5", "pi");
        p.port = 2222;
        let t = target_for_profile(&p);
        assert_eq!(
            (t.host.as_str(), t.port, t.user.as_str()),
            ("10.0.0.5", 2222, "pi")
        );
    }
}
