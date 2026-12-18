//! Wake-on-LAN: the magic packet to the LAN broadcast.

/// Parse `aa:bb:cc:dd:ee:ff` (or with dashes).
pub fn parse_mac(mac: &str) -> Option<[u8; 6]> {
    let parts: Vec<&str> = mac.split([':', '-']).collect();
    if parts.len() != 6 {
        return None;
    }
    let mut out = [0u8; 6];
    for (o, p) in out.iter_mut().zip(parts) {
        if p.len() != 2 {
            return None;
        }
        *o = u8::from_str_radix(p, 16).ok()?;
    }
    Some(out)
}

pub fn magic_packet(mac: [u8; 6]) -> Vec<u8> {
    let mut p = vec![0xFF; 6];
    for _ in 0..16 {
        p.extend_from_slice(&mac);
    }
    p
}

/// Send the packet to 255.255.255.255, ports 9 and 7.
pub fn wake(mac: &str) -> std::io::Result<()> {
    let m = parse_mac(mac)
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "bad MAC address"))?;
    let sock = std::net::UdpSocket::bind("0.0.0.0:0")?;
    sock.set_broadcast(true)?;
    let pkt = magic_packet(m);
    for port in [9, 7] {
        sock.send_to(&pkt, ("255.255.255.255", port))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magic_packet_is_102_bytes() {
        let m = parse_mac("2c:cf:67:aa:bb:c3").unwrap();
        let p = magic_packet(m);
        assert_eq!(p.len(), 102);
        assert_eq!(&p[..6], &[0xFF; 6]);
        assert_eq!(&p[6..12], &m);
        assert_eq!(&p[96..], &m);
        assert!(parse_mac("2c:cf:67:aa:bb").is_none());
        assert!(parse_mac("zz:cf:67:b7:56:a3").is_none());
    }
}
