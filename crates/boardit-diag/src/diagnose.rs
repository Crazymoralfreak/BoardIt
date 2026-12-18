//! Facts → checks + diagnosis. Pure: every network situation is a table test.

use std::net::IpAddr;

use boardit_core::{MacAddr, SshStatus};
use boardit_discovery::net::LocalNet;
use serde::Serialize;

/// Everything the wizard found out, before interpretation.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Facts {
    pub target: String,
    pub networks: Vec<LocalNet>,
    pub gateway_reachable: Option<bool>,
    pub wifi_ssid: Option<String>,
    /// How the target name turned into addresses: `literal`, `mdns`, `os`, or none.
    pub resolved_via: Option<String>,
    pub target_ips: Vec<IpAddr>,
    /// Did *any* mDNS answer arrive (e.g. for another device)? `false` hints blocked multicast.
    pub mdns_any_answer: Option<bool>,
    pub target_mac: Option<MacAddr>,
    pub target_ping: Option<bool>,
    pub ssh_status: Option<SshStatus>,
    pub ssh_banner: Option<String>,
    /// Outcome of a key login attempt: `ok`, or an `SshError::kind()`.
    pub auth: Option<String>,
    /// Neighbours in the ARP table on the target's subnet, besides the gateway.
    pub arp_neighbors: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckStatus {
    Ok,
    Warn,
    Fail,
    Skip,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Check {
    pub id: &'static str,
    pub title: String,
    pub status: CheckStatus,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosisKind {
    Ok,
    NoNetwork,
    GatewayUnreachable,
    NameNotResolved,
    MulticastBlocked,
    DifferentSubnet,
    GuestNetwork,
    ApIsolation,
    BoardOffline,
    SshDisabled,
    SshFiltered,
    AuthFailed,
    HostKeyChanged,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Diagnosis {
    pub kind: DiagnosisKind,
    pub title: String,
    pub explanation: String,
    pub solutions: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub facts: Facts,
    pub checks: Vec<Check>,
    pub diagnosis: Diagnosis,
}

const GUEST_PATTERNS: &[&str] = &[
    "guest", "гост", "visitor", "public", "free", "open", "hotspot",
];

pub fn looks_like_guest_ssid(ssid: &str) -> bool {
    let s = ssid.to_lowercase();
    GUEST_PATTERNS.iter().any(|p| s.contains(p))
}

fn check(id: &'static str, title: &str, status: CheckStatus, detail: impl Into<String>) -> Check {
    Check {
        id,
        title: title.into(),
        status,
        detail: detail.into(),
    }
}

fn diag(kind: DiagnosisKind, title: &str, explanation: &str, solutions: &[&str]) -> Diagnosis {
    Diagnosis {
        kind,
        title: title.into(),
        explanation: explanation.into(),
        solutions: solutions.iter().map(|s| s.to_string()).collect(),
    }
}

fn target_v4(f: &Facts) -> Option<std::net::Ipv4Addr> {
    f.target_ips.iter().find_map(|ip| match ip {
        IpAddr::V4(v4) => Some(*v4),
        IpAddr::V6(_) => None,
    })
}

/// Build the step list and the single most likely diagnosis (FR 3.2.1).
pub fn diagnose(f: &Facts) -> (Vec<Check>, Diagnosis) {
    use CheckStatus::*;
    use DiagnosisKind as K;
    let mut checks = Vec::new();

    // 1. Our own network.
    let primary = LocalNet::pick(&f.networks, target_v4(f));
    let Some(net) = primary else {
        checks.push(check(
            "interface",
            "Сетевой интерфейс активен",
            Fail,
            "нет активных подключений с IPv4",
        ));
        return (
            checks,
            diag(
                K::NoNetwork,
                "Компьютер не подключён к сети",
                "Не найдено ни одного активного сетевого интерфейса с адресом IPv4.",
                &[
                    "Подключитесь к Wi-Fi или кабелю",
                    "Проверьте, что адаптер не отключён в настройках",
                ],
            ),
        );
    };
    checks.push(check(
        "interface",
        "Сетевой интерфейс активен",
        Ok,
        format!("{} · {}/{}", net.interface, net.addr, net.prefix_len),
    ));
    if let Some(ssid) = &f.wifi_ssid {
        let guest = looks_like_guest_ssid(ssid);
        checks.push(check(
            "ssid",
            "Сеть Wi-Fi",
            if guest { Warn } else { Ok },
            if guest {
                format!("«{ssid}» похожа на гостевую")
            } else {
                format!("«{ssid}»")
            },
        ));
    }

    // 2. Gateway.
    match (net.gateway, f.gateway_reachable) {
        (Some(gw), Some(true)) => {
            checks.push(check("gateway", "Шлюз отвечает", Ok, gw.to_string()))
        }
        (Some(gw), Some(false)) => {
            checks.push(check(
                "gateway",
                "Шлюз отвечает",
                Fail,
                format!("{gw} не отвечает на ping"),
            ));
            return (
                checks,
                diag(
                    K::GatewayUnreachable,
                    "Роутер не отвечает",
                    "Компьютер подключён, но шлюз сети недоступен. Сеть работает неправильно.",
                    &["Переподключитесь к сети", "Перезагрузите роутер"],
                ),
            );
        }
        _ => checks.push(check("gateway", "Шлюз отвечает", Skip, "шлюз не определён")),
    }

    // 3. Name resolution.
    let Some(ip) = target_v4(f) else {
        checks.push(check(
            "resolve",
            "Имя платы найдено",
            Fail,
            format!("«{}» не разрешается", f.target),
        ));
        if f.mdns_any_answer == Some(false) {
            return (
                checks,
                diag(
                    K::MulticastBlocked,
                    "mDNS заблокирован в этой сети",
                    "Ни одно устройство не ответило на multicast-запросы. Обычно так бывает в корпоративных и гостевых сетях: поиск по имени *.local не работает, хотя связь по IP может быть.",
                    &[
                        "Подключитесь по IP-адресу платы (его видно в роутере)",
                        "Используйте кабель или USB-gadget",
                        "Попросите администратора разрешить mDNS (UDP 5353)",
                    ],
                ),
            );
        }
        return (
            checks,
            diag(
                K::NameNotResolved,
                "Плата не найдена в сети",
                "Плата с таким именем не ответила. Скорее всего, она ещё не подключилась к этой сети, выключена или называется иначе.",
                &[
                    "Проверьте, что плата включена и индикатор активности мигает",
                    "Если плата новая, запустите мастер «Новая плата»",
                    "Подключите плату кабелем к роутеру",
                    "Проверьте имя: по умолчанию raspberrypi.local",
                ],
            ),
        );
    };
    let via = match f.resolved_via.as_deref() {
        Some("literal") => " (указан IP-адрес)".to_owned(),
        Some(v) => format!(" (через {v})"),
        None => String::new(),
    };
    checks.push(check(
        "resolve",
        "Имя платы найдено",
        Ok,
        format!("{ip}{via}"),
    ));

    // 4. Same subnet.
    let on_subnet = f.networks.iter().any(|n| n.contains(ip));
    if !on_subnet {
        checks.push(check(
            "subnet",
            "Плата в той же подсети",
            Warn,
            format!("{ip} вне {}/{}", net.addr, net.prefix_len),
        ));
    } else {
        checks.push(check(
            "subnet",
            "Плата в той же подсети",
            Ok,
            format!("{}/{}", net.addr, net.prefix_len),
        ));
    }

    // 5. Reachability.
    let reachable = f.target_ping == Some(true)
        || matches!(
            f.ssh_status,
            Some(SshStatus::Available | SshStatus::Disabled)
        )
        || f.target_mac.is_some();
    if !reachable {
        checks.push(check(
            "reach",
            "Плата отвечает",
            Fail,
            format!("{ip} не отвечает ни на ARP, ни на ping"),
        ));
        if !on_subnet {
            return (
                checks,
                diag(
                    K::DifferentSubnet,
                    "Плата в другой подсети",
                    &format!(
                        "Компьютер в {}/{}, а плата в {ip}. Трафик между подсетями (VLAN, гостевая сеть, второй роутер) не проходит.",
                        net.addr, net.prefix_len
                    ),
                    &[
                        "Подключите компьютер и плату к одной сети Wi-Fi",
                        "Отключите второй роутер в режиме роутера (переведите в режим точки доступа)",
                        "Подключите плату кабелем",
                    ],
                ),
            );
        }
        if f.wifi_ssid.as_deref().is_some_and(looks_like_guest_ssid) {
            return (
                checks,
                diag(
                    K::GuestNetwork,
                    "Гостевая сеть изолирует устройства",
                    "Вы в гостевой сети Wi-Fi: в ней устройства обычно не видят друг друга.",
                    &[
                        "Перейдите в основную сеть",
                        "Подключите плату кабелем или через USB-gadget",
                    ],
                ),
            );
        }
        if f.gateway_reachable == Some(true) && f.arp_neighbors == 0 {
            return (
                checks,
                diag(
                    K::ApIsolation,
                    "Вероятно, на роутере включена изоляция клиентов (AP isolation)",
                    "Шлюз отвечает, но ни одно другое устройство в сети не видно. Так выглядит изоляция клиентов: роутер не пропускает трафик между устройствами.",
                    &[
                        "Отключите «изоляцию клиентов» / «AP isolation» в настройках роутера",
                        "Перейдите в основную (не гостевую и не mesh-гостевую) сеть",
                        "Подключите плату кабелем",
                        "Используйте USB-gadget",
                    ],
                ),
            );
        }
        return (
            checks,
            diag(
                K::BoardOffline,
                "Плата не отвечает",
                "Адрес известен, но плата не отвечает. Возможно, она выключена, перезагружается или сменила адрес.",
                &[
                    "Подождите минуту: плата может загружаться",
                    "Проверьте питание",
                    "Найдите новый адрес платы через сканирование",
                ],
            ),
        );
    }
    checks.push(check(
        "reach",
        "Плата отвечает",
        Ok,
        f.target_mac
            .map(|m| format!("MAC {m}"))
            .unwrap_or_else(|| "отвечает".into()),
    ));

    // 6. SSH port.
    match f.ssh_status {
        Some(SshStatus::Available) => checks.push(check(
            "ssh",
            "SSH доступен",
            Ok,
            f.ssh_banner.clone().unwrap_or_default(),
        )),
        Some(SshStatus::Disabled) => {
            checks.push(check("ssh", "SSH доступен", Fail, "порт SSH закрыт"));
            return (
                checks,
                diag(
                    K::SshDisabled,
                    "На плате выключен SSH",
                    "Плата отвечает, но порт 22 закрыт. В Raspberry Pi OS SSH по умолчанию выключен.",
                    &[
                        "С монитором: sudo raspi-config → Interface Options → SSH → Enable",
                        "Или выполните на плате: sudo systemctl enable --now ssh",
                        "Для новой карты: мастер «Новая плата» включит SSH сам",
                    ],
                ),
            );
        }
        _ => {
            checks.push(check("ssh", "SSH доступен", Fail, "порт SSH не отвечает"));
            return (
                checks,
                diag(
                    K::SshFiltered,
                    "Порт SSH не отвечает",
                    "Плата видна в сети, но соединение с портом 22 не устанавливается: его блокирует файрвол или SSH ещё запускается.",
                    &[
                        "Подождите минуту после включения",
                        "Проверьте файрвол на плате (ufw/nftables)",
                    ],
                ),
            );
        }
    }

    // 7. Login.
    match f.auth.as_deref() {
        Some("ok") => checks.push(check("auth", "Вход по ключу", Ok, "ключ принят")),
        Some("host_key_changed") => {
            checks.push(check("auth", "Вход по ключу", Fail, "ключ хоста изменился"));
            return (
                checks,
                diag(
                    K::HostKeyChanged,
                    "Ключ хоста изменился",
                    "Плата представилась другим ключом, чем раньше. Так бывает после переустановки системы, но может означать и подмену устройства.",
                    &[
                        "Если вы переписывали карту, удалите старую запись в known_hosts",
                        "Если нет, не подключайтесь и проверьте сеть",
                    ],
                ),
            );
        }
        Some("auth_failed") => {
            checks.push(check(
                "auth",
                "Вход по ключу",
                Fail,
                "ни один ключ не принят",
            ));
            return (
                checks,
                diag(
                    K::AuthFailed,
                    "SSH работает, но вход невозможен",
                    "Сервер отвечает, но не принимает ни один ключ. Возможно, ключ не установлен на плату или пользователь ещё не создан (на новых образах нет пользователя pi).",
                    &[
                        "Подключитесь один раз по паролю и установите ключ BoardIt",
                        "Проверьте имя пользователя в профиле",
                        "Для новой карты используйте мастер «Новая плата»",
                    ],
                ),
            );
        }
        Some(other) => checks.push(check("auth", "Вход по ключу", Warn, other.to_string())),
        None => checks.push(check("auth", "Вход по ключу", Skip, "не проверялся")),
    }

    (
        checks,
        diag(
            K::Ok,
            "Всё в порядке",
            "Плата доступна, к ней можно подключиться.",
            &[],
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home_net() -> LocalNet {
        LocalNet {
            interface: "Wi-Fi".into(),
            addr: "192.168.1.10".parse().unwrap(),
            prefix_len: 24,
            gateway: Some("192.168.1.1".parse().unwrap()),
            is_default: true,
        }
    }

    fn base() -> Facts {
        Facts {
            target: "raspberrypi.local".into(),
            networks: vec![home_net()],
            gateway_reachable: Some(true),
            wifi_ssid: Some("HomeNet".into()),
            resolved_via: Some("mdns".into()),
            target_ips: vec!["192.168.1.42".parse().unwrap()],
            mdns_any_answer: Some(true),
            target_mac: Some("2c:cf:67:00:00:01".parse().unwrap()),
            target_ping: Some(true),
            ssh_status: Some(SshStatus::Available),
            ssh_banner: Some("SSH-2.0-OpenSSH_10.0".into()),
            auth: Some("ok".into()),
            arp_neighbors: 3,
        }
    }

    fn kind(f: Facts) -> DiagnosisKind {
        diagnose(&f).1.kind
    }

    #[test]
    fn table() {
        use DiagnosisKind as K;
        let cases: Vec<(&str, Facts, K)> = vec![
            ("healthy", base(), K::Ok),
            (
                "no network",
                Facts {
                    networks: vec![],
                    ..base()
                },
                K::NoNetwork,
            ),
            (
                "gateway down",
                Facts {
                    gateway_reachable: Some(false),
                    ..base()
                },
                K::GatewayUnreachable,
            ),
            (
                "name unknown",
                Facts {
                    target_ips: vec![],
                    ..base()
                },
                K::NameNotResolved,
            ),
            (
                "multicast blocked",
                Facts {
                    target_ips: vec![],
                    mdns_any_answer: Some(false),
                    ..base()
                },
                K::MulticastBlocked,
            ),
            (
                "other subnet",
                Facts {
                    target_ips: vec!["192.168.2.42".parse().unwrap()],
                    target_mac: None,
                    target_ping: Some(false),
                    ssh_status: Some(SshStatus::Unknown),
                    ..base()
                },
                K::DifferentSubnet,
            ),
            (
                "ap isolation",
                Facts {
                    target_mac: None,
                    target_ping: Some(false),
                    ssh_status: Some(SshStatus::Unknown),
                    arp_neighbors: 0,
                    ..base()
                },
                K::ApIsolation,
            ),
            (
                "guest wifi",
                Facts {
                    wifi_ssid: Some("Cafe Guest".into()),
                    target_mac: None,
                    target_ping: Some(false),
                    ssh_status: Some(SshStatus::Unknown),
                    ..base()
                },
                K::GuestNetwork,
            ),
            (
                "offline",
                Facts {
                    target_mac: None,
                    target_ping: Some(false),
                    ssh_status: Some(SshStatus::Unknown),
                    ..base()
                },
                K::BoardOffline,
            ),
            (
                "ssh off",
                Facts {
                    ssh_status: Some(SshStatus::Disabled),
                    auth: None,
                    ..base()
                },
                K::SshDisabled,
            ),
            (
                "ssh filtered",
                Facts {
                    ssh_status: Some(SshStatus::Unknown),
                    auth: None,
                    ..base()
                },
                K::SshFiltered,
            ),
            (
                "no user / key",
                Facts {
                    auth: Some("auth_failed".into()),
                    ..base()
                },
                K::AuthFailed,
            ),
            (
                "host key changed",
                Facts {
                    auth: Some("host_key_changed".into()),
                    ..base()
                },
                K::HostKeyChanged,
            ),
        ];
        for (name, facts, want) in cases {
            assert_eq!(kind(facts), want, "case: {name}");
        }
    }

    #[test]
    fn healthy_has_all_steps_ok() {
        let (checks, _) = diagnose(&base());
        assert!(
            checks.iter().all(|c| c.status == CheckStatus::Ok),
            "{checks:#?}"
        );
        assert_eq!(checks.len(), 8);
    }

    #[test]
    fn guest_patterns() {
        assert!(looks_like_guest_ssid("MyHome-Guest"));
        assert!(looks_like_guest_ssid("Гостевая"));
        assert!(!looks_like_guest_ssid("HomeNet"));
    }
}
