//! Finds LV1 desks: eMotion announces itself with an OSC "/zDNS" message on multicast
//! 225.1.1.1:13337. The control port changes on every eMotion start, so it has to be discovered.
//!
//! Condensed from bitfocus/companion-module-waves-lv1 (src/zdns-discover.ts), MIT,
//! (c) 2026 Miguel Lourenço. See THIRD_PARTY_LICENSE-companion-module-waves-lv1.txt.

use crate::osc::{Arg, decode};
use anyhow::Result;
use socket2::{Domain, Protocol, Socket, Type};
use std::net::{IpAddr, Ipv4Addr, SocketAddrV4};
use std::time::{Duration, Instant};

const GROUP: Ipv4Addr = Ipv4Addr::new(225, 1, 1, 1);
const PORT: u16 = 13337;
const SERVICE: &str = "_waveslv113._tcp";

#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub host: String,
    pub port: u16,
    pub addresses: Vec<Ipv4Addr>,
}

fn rank(ip: &Ipv4Addr) -> i32 {
    match ip.octets() {
        [127, ..] => -100,
        [169, 254, ..] => -50,
        [192, 168, ..] => 100,
        [10, ..] => 90,
        _ => 40,
    }
}

pub fn parse(buf: &[u8]) -> Option<Found> {
    let m = decode(buf).ok()?;
    if m.addr != "/zDNS" || m.str(0) != Some(SERVICE) {
        return None;
    }
    let (mut host, mut port, mut addresses) = (None, None, vec![]);
    for a in m.args.iter().skip(2) {
        match a {
            Arg::S(s) => {
                if let Ok(ip) = s.parse::<Ipv4Addr>() {
                    addresses.push(ip);
                } else if host.is_none() && !s.is_empty() && !s.contains(':') {
                    host = Some(s.clone());
                }
            }
            Arg::I(p) if port.is_none() && (1025..65536).contains(p) => port = Some(*p as u16),
            _ => {}
        }
    }
    addresses.sort_by_key(|ip| -rank(ip));
    Some(Found { host: host.unwrap_or_default(), port: port?, addresses })
}

/// Control ports of an eMotion LV1 on this computer, found by looking at its open ports. Works
/// without multicast, which macOS keeps from programs that may not use the local network.
pub fn on_this_computer() -> Vec<u16> {
    let all = listeners::get_all().unwrap_or_default();
    let emotion = |l: &&listeners::Listener| l.process.path.to_lowercase().contains("emotion") || l.process.name.to_lowercase().contains("emotion");
    let tcp = |l: &&listeners::Listener| l.protocol == listeners::Protocol::TCP && l.socket.port() > 1024;
    let mut ports: Vec<u16> = all.iter().filter(tcp).filter(emotion).map(|l| l.socket.port()).collect();
    ports.sort();
    ports.dedup();
    ports
}

/// Blocking: listens until a desk that matches `want` (host name or address) shows up.
pub fn discover(want: Option<&str>, timeout: Duration) -> Result<Option<Found>> {
    let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    s.set_reuse_address(true)?;
    #[cfg(unix)]
    s.set_reuse_port(true)?;
    s.bind(&SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, PORT).into())?;
    let mut joined = false;
    for i in if_addrs::get_if_addrs().unwrap_or_default() {
        if let IpAddr::V4(ip) = i.ip() {
            joined |= s.join_multicast_v4(&GROUP, &ip).is_ok();
        }
    }
    if !joined {
        s.join_multicast_v4(&GROUP, &Ipv4Addr::UNSPECIFIED)?;
    }
    s.set_read_timeout(Some(Duration::from_millis(250)))?;
    let sock: std::net::UdpSocket = s.into();
    let until = Instant::now() + timeout;
    let mut buf = [0u8; 9000];
    while Instant::now() < until {
        let Ok(n) = sock.recv(&mut buf) else { continue };
        let Some(f) = parse(&buf[..n]) else { continue };
        let fits = want.is_none_or(|w| f.host.eq_ignore_ascii_case(w) || f.addresses.iter().any(|a| a.to_string() == w));
        if fits {
            return Ok(Some(f));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::osc::{Msg, encode};

    #[test]
    fn parses_an_announcement() {
        let s = |v: &str| Arg::S(v.into());
        let b = encode(&Msg::new(
            "/zDNS",
            vec![s(SERVICE), Arg::I(1), s("macbook"), Arg::I(63111), s("169.254.1.2"), s("192.168.178.27")],
        ));
        let f = parse(&b).unwrap();
        assert_eq!((f.host.as_str(), f.port), ("macbook", 63111));
        assert_eq!(f.addresses[0].to_string(), "192.168.178.27");
        assert!(parse(b"/zDNS\0\0\0").is_none());
    }
}
