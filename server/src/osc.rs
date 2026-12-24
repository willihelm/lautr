//! Minimal OSC 1.0 codec for the LV1 MyRemote protocol.
//!
//! Ported from bitfocus/companion-module-waves-lv1 (src/osc.ts), MIT, (c) 2026 Miguel Lourenço.
//! See THIRD_PARTY_LICENSE-companion-module-waves-lv1.txt.

use anyhow::{Result, bail};

#[derive(Debug, Clone, PartialEq)]
pub enum Arg {
    I(i32),
    F(f32),
    H(i64),
    D(f64),
    S(String),
    B(Vec<u8>),
    T,
    Fa,
    N,
    Inf,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Msg {
    pub addr: String,
    pub args: Vec<Arg>,
}

impl Msg {
    pub fn new(addr: &str, args: Vec<Arg>) -> Self {
        Self { addr: addr.into(), args }
    }
    /// Any numeric argument as f64.
    pub fn num(&self, i: usize) -> Option<f64> {
        match self.args.get(i)? {
            Arg::I(v) => Some(*v as f64),
            Arg::F(v) => Some(*v as f64),
            Arg::D(v) => Some(*v),
            _ => None,
        }
        .filter(|v| v.is_finite())
    }
    pub fn int(&self, i: usize) -> Option<i32> {
        match self.args.get(i)? {
            Arg::I(v) => Some(*v),
            _ => None,
        }
    }
    pub fn str(&self, i: usize) -> Option<&str> {
        match self.args.get(i)? {
            Arg::S(s) => Some(s),
            _ => None,
        }
    }
    pub fn bool(&self, i: usize) -> Option<bool> {
        match self.args.get(i)? {
            Arg::T => Some(true),
            Arg::Fa => Some(false),
            Arg::I(v) => Some(*v != 0),
            _ => None,
        }
    }
}

fn pad(buf: &mut Vec<u8>) {
    while buf.len() % 4 != 0 {
        buf.push(0);
    }
}

fn put_str(buf: &mut Vec<u8>, s: &str) {
    buf.extend_from_slice(s.as_bytes());
    buf.push(0);
    pad(buf);
}

pub fn encode(m: &Msg) -> Vec<u8> {
    let mut b = Vec::with_capacity(64);
    put_str(&mut b, &m.addr);
    let mut tag = String::from(",");
    for a in &m.args {
        tag.push(match a {
            Arg::I(_) => 'i',
            Arg::F(_) => 'f',
            Arg::H(_) => 'h',
            Arg::D(_) => 'd',
            Arg::S(_) => 's',
            Arg::B(_) => 'b',
            Arg::T => 'T',
            Arg::Fa => 'F',
            Arg::N => 'N',
            Arg::Inf => 'I',
        });
    }
    put_str(&mut b, &tag);
    for a in &m.args {
        match a {
            Arg::I(v) => b.extend_from_slice(&v.to_be_bytes()),
            Arg::F(v) => b.extend_from_slice(&v.to_be_bytes()),
            Arg::H(v) => b.extend_from_slice(&v.to_be_bytes()),
            Arg::D(v) => b.extend_from_slice(&v.to_be_bytes()),
            Arg::S(s) => put_str(&mut b, s),
            Arg::B(d) => {
                b.extend_from_slice(&(d.len() as i32).to_be_bytes());
                b.extend_from_slice(d);
                pad(&mut b);
            }
            Arg::T | Arg::Fa | Arg::N | Arg::Inf => {}
        }
    }
    b
}

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8]> {
        let end = self.at.checked_add(n).filter(|e| *e <= self.b.len());
        let Some(end) = end else { bail!("OSC message is cut off") };
        let s = &self.b[self.at..end];
        self.at = end;
        Ok(s)
    }
    fn arr<const N: usize>(&mut self) -> Result<[u8; N]> {
        Ok(self.take(N)?.try_into()?)
    }
    fn string(&mut self) -> Result<String> {
        let rest = &self.b[self.at.min(self.b.len())..];
        let Some(len) = rest.iter().position(|c| *c == 0) else { bail!("OSC string has no end") };
        let s = String::from_utf8_lossy(&rest[..len]).into_owned();
        self.at = (self.at + (len + 4) / 4 * 4).min(self.b.len());
        Ok(s)
    }
}

pub fn decode(buf: &[u8]) -> Result<Msg> {
    let mut r = Reader { b: buf, at: 0 };
    let addr = r.string()?;
    let mut args = vec![];
    if r.at >= buf.len() {
        return Ok(Msg { addr, args });
    }
    let tag = r.string()?;
    for t in tag.chars().skip(1) {
        args.push(match t {
            'i' => Arg::I(i32::from_be_bytes(r.arr()?)),
            'f' => Arg::F(f32::from_be_bytes(r.arr()?)),
            'h' => Arg::H(i64::from_be_bytes(r.arr()?)),
            'd' => Arg::D(f64::from_be_bytes(r.arr()?)),
            's' => Arg::S(r.string()?),
            'b' => {
                let n = i32::from_be_bytes(r.arr()?);
                if n < 0 {
                    bail!("OSC blob has a negative length");
                }
                let d = r.take(n as usize)?.to_vec();
                r.take((4 - n as usize % 4) % 4)?;
                Arg::B(d)
            }
            'T' => Arg::T,
            'F' => Arg::Fa,
            'N' => Arg::N,
            'I' => Arg::Inf,
            other => bail!("unknown OSC type '{other}' in {addr}"),
        });
    }
    Ok(Msg { addr, args })
}

// ─── TCP framing: [u32 BE length][00 00 00 02 00 00 00 00][OSC] ─────────────

const HEADER: [u8; 8] = [0, 0, 0, 2, 0, 0, 0, 0];

pub fn frame(m: &Msg, out: &mut Vec<u8>) {
    let p = encode(m);
    out.extend_from_slice(&(p.len() as u32).to_be_bytes());
    out.extend_from_slice(&HEADER);
    out.extend_from_slice(&p);
}

/// Takes the complete frames off the front of `rx`. Undecodable messages are skipped.
pub fn drain_frames(rx: &mut Vec<u8>) -> Vec<Msg> {
    let mut out = vec![];
    let mut at = 0;
    while rx.len() - at >= 12 {
        let size = u32::from_be_bytes(rx[at..at + 4].try_into().unwrap()) as usize;
        if size == 0 || size > 16 * 1024 * 1024 {
            at += 1; // resync
            continue;
        }
        if rx.len() - at < 12 + size {
            break;
        }
        match decode(&rx[at + 12..at + 12 + size]) {
            Ok(m) => out.push(m),
            Err(e) => tracing::debug!("skipped a message: {e}"),
        }
        at += 12 + size;
    }
    rx.drain(..at);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_in_pieces() {
        let m = Msg::new(
            "/Notify/Aux/Send/Gain",
            vec![Arg::I(0), Arg::D(-1.3), Arg::S("Größe".into()), Arg::B(vec![1, 2, 3]), Arg::H(243367885967416), Arg::T, Arg::Fa, Arg::F(0.5)],
        );
        let mut bytes = vec![];
        frame(&m, &mut bytes);
        frame(&Msg::new("/ping", vec![]), &mut bytes);
        let mut rx = vec![];
        let mut got = vec![];
        for b in bytes {
            rx.push(b);
            got.extend(drain_frames(&mut rx));
        }
        assert_eq!(got, vec![m, Msg::new("/ping", vec![])]);
        assert!(rx.is_empty());
    }

    #[test]
    fn broken_input_is_an_error_not_a_panic() {
        let good = encode(&Msg::new("/x", vec![Arg::S("abc".into()), Arg::D(1.0), Arg::B(vec![1; 9])]));
        for n in 0..good.len() {
            let _ = decode(&good[..n]);
        }
        assert!(decode(b"/x\0\0,b\0\0\xff\xff\xff\xff").is_err());
    }
}
