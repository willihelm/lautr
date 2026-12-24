//! Connection to eMotion LV1: OSC over TCP, the protocol of Waves' MyFOH / MyMon apps.
//!
//! Handshake and framing ported from bitfocus/companion-module-waves-lv1 (src/osc-tcp.ts), MIT,
//! (c) 2026 Miguel Lourenço. See THIRD_PARTY_LICENSE-companion-module-waves-lv1.txt.

use crate::app::{App, Ev};
use crate::desk::Key;
use crate::discover::{discover, on_this_computer};
use crate::osc::{Arg, Msg, drain_frames, frame};
use anyhow::{Result, bail};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep, timeout};

pub struct Target {
    pub host: Option<String>,
    pub port: Option<u16>,
}

fn uuid() -> String {
    let b: [u8; 16] = rand::random();
    let h: String = b.iter().map(|b| format!("{b:02X}")).collect();
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

async fn write(s: &mut TcpStream, msgs: &[Msg]) -> Result<()> {
    let mut b = vec![];
    msgs.iter().for_each(|m| frame(m, &mut b));
    timeout(Duration::from_secs(4), s.write_all(&b)).await??;
    Ok(())
}

async fn dial(addr: &str) -> Result<TcpStream> {
    let s = timeout(Duration::from_millis(1500), TcpStream::connect(addr)).await??;
    s.set_nodelay(true)?;
    Ok(s)
}

async fn locate(t: &Target) -> Result<Option<(String, Vec<String>)>> {
    if let (Some(h), Some(p)) = (&t.host, t.port) {
        return Ok(Some((h.clone(), vec![format!("{h}:{p}")])));
    }
    if t.host.is_none() {
        let ports = tokio::task::spawn_blocking(on_this_computer).await?;
        if !ports.is_empty() {
            return Ok(Some(("this computer".into(), ports.iter().map(|p| format!("127.0.0.1:{p}")).collect())));
        }
    }
    let want = t.host.clone();
    let found = tokio::task::spawn_blocking(move || discover(want.as_deref(), Duration::from_secs(4))).await??;
    Ok(found.map(|f| {
        let addrs = f.addresses.iter().map(|a| SocketAddr::from((*a, f.port)).to_string());
        (f.host, addrs.collect())
    }))
}

/// Address of the desk we are connected to, for the second connection.
type Current = Arc<Mutex<Option<String>>>;

/// Runs forever: find the desk, connect, stay connected, start over.
pub async fn run(app: Arc<App>, target: Target, mut out: mpsc::UnboundedReceiver<Vec<Msg>>, probes: mpsc::Receiver<Key>) {
    let current: Current = Arc::default();
    tokio::spawn(probe_loop(app.clone(), current.clone(), probes));
    let mut quiet = false;
    loop {
        match locate(&target).await {
            Ok(Some((host, addrs))) => {
                for a in addrs {
                    let Ok(sock) = dial(&a).await else { continue };
                    *current.lock().unwrap() = Some(a.clone());
                    let Err(e) = session(&app, sock, &host, &mut out).await;
                    tracing::warn!("connection to {host} ({a}) ended: {e}");
                    *current.lock().unwrap() = None;
                    quiet = false;
                    let was_connected = app.desk().connected;
                    app.desk().disconnected();
                    app.emit(Ev::World);
                    if was_connected {
                        break; // the port may be another one by now
                    }
                }
            }
            Ok(None) if !quiet => {
                tracing::info!("no eMotion LV1 found yet, still looking");
                quiet = true;
            }
            Ok(None) => {}
            Err(e) => {
                tracing::warn!("search for LV1 failed: {e}");
                sleep(Duration::from_secs(3)).await;
            }
        }
        sleep(Duration::from_millis(800)).await;
    }
}

async fn session(app: &App, mut s: TcpStream, host: &str, out: &mut mpsc::UnboundedReceiver<Vec<Msg>>) -> Result<std::convert::Infallible> {
    let hello = [
        Msg::new("/handshake", vec![Arg::I(1), Arg::I(-1), Arg::I(1)]),
        Msg::new("/device_name", vec![Arg::S("MonRecall".into()), Arg::S(uuid())]),
    ];
    write(&mut s, &hello).await?; // both in one write, the desk insists on it
    while out.try_recv().is_ok() {} // nothing from before may reach the desk now
    let mut rx = Vec::with_capacity(256 * 1024);
    let mut buf = vec![0u8; 64 * 1024];
    let mut last = Instant::now();
    let started = Instant::now();
    let mut ready = false;
    loop {
        tokio::select! {
            n = s.read(&mut buf) => {
                let n = n?;
                if n == 0 {
                    bail!("closed by the desk");
                }
                last = Instant::now();
                rx.extend_from_slice(&buf[..n]);
                for m in drain_frames(&mut rx) {
                    match m.addr.as_str() {
                        "/ping" => write(&mut s, &[Msg::new("/pong", m.args)]).await?,
                        "/handshake" if !ready && m.int(0) == Some(1) => {
                            ready = true;
                            {
                                let mut d = app.desk();
                                d.connected = true;
                                d.host = host.into();
                            }
                            tracing::info!("connected to {host}");
                            app.emit(Ev::World);
                            write(&mut s, &[Msg::new("/Get/Aux/Tracks", vec![])]).await?;
                        }
                        _ => app.on_desk(&m),
                    }
                }
            }
            Some(first) = out.recv() => {
                let mut msgs = first;
                while msgs.len() < 200 {
                    match out.try_recv() {
                        Ok(more) => msgs.extend(more),
                        Err(_) => break,
                    }
                }
                write(&mut s, &msgs).await?;
            }
            _ = sleep(Duration::from_secs(1)) => {
                if !ready && started.elapsed() > Duration::from_secs(4) {
                    bail!("no answer to the handshake, is MyRemote enabled in eMotion LV1?");
                }
                if last.elapsed() > Duration::from_secs(6) {
                    bail!("the desk went silent");
                }
            }
        }
    }
}

/// Master and EQ of an aux and the channels hidden for MyMon only come over a MyMon-style connection that focuses this aux.
/// It is opened for the question and closed again; nothing is written on it.
async fn probe_loop(app: Arc<App>, current: Current, mut probes: mpsc::Receiver<Key>) {
    while let Some(aux) = probes.recv().await {
        let addr = current.lock().unwrap().clone();
        let index = app.desk().aux_index(aux);
        if let (Some(addr), Some(i)) = (addr, index)
            && let Err(e) = probe(&app, &addr, i).await
        {
            tracing::warn!("could not read the EQ of aux {}: {e}", i + 1);
        }
    }
}

async fn probe(app: &App, addr: &str, aux: i32) -> Result<()> {
    let mut s = dial(addr).await?;
    let ip = s.local_addr()?.ip().to_string();
    write(&mut s, &[Msg::new("/Get/Aux/Tracks", vec![]), Msg::new("/YourHostIP", vec![Arg::S(ip)])]).await?;
    let mut rx = vec![];
    let mut buf = vec![0u8; 32 * 1024];
    let until = Instant::now() + Duration::from_secs(4);
    let (mut got_mute, mut got_hidden) = (false, false);
    while Instant::now() < until && !(got_mute && got_hidden) {
        // The hidden channels follow right after the mute. An older desk may not know them.
        let wait = Duration::from_millis(if got_mute { 300 } else { 3000 });
        let n = match timeout(wait, s.read(&mut buf)).await {
            Err(_) if got_mute => break,
            n => n??,
        };
        if n == 0 {
            bail!("closed by the desk");
        }
        rx.extend_from_slice(&buf[..n]);
        for m in drain_frames(&mut rx) {
            match m.addr.as_str() {
                "/ping" => write(&mut s, &[Msg::new("/pong", m.args)]).await?,
                "/Notify/CurrentSessionID" => write(&mut s, &[Msg::new("/handshake", vec![Arg::I(1), Arg::I(-1), Arg::I(0)])]).await?,
                "/handshake" if m.int(0) == Some(1) => {
                    let name = Msg::new("/device_name", vec![Arg::S("MonRecall".into()), Arg::S(uuid())]);
                    write(&mut s, &[name, Msg::new("/Set/AuxId", vec![Arg::I(aux)])]).await?;
                }
                "/Notify/Track/Out/Gain" => app.on_desk(&m),
                "/Notify/Track/Out/Mute" => {
                    app.on_desk(&m);
                    got_mute |= m.int(0) != Some(13); // 13 = mute groups
                }
                "/CP/UpdateHiddenChannels" => {
                    app.on_desk(&m);
                    got_hidden = true;
                }
                a if a.starts_with("/Notify/EQ/Band/") => app.on_desk(&m),
                _ => {}
            }
        }
    }
    Ok(())
}
