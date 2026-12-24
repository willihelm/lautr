mod api;
mod app;
mod config;
mod db;
mod desk;
mod discover;
#[cfg(test)]
mod e2e;
mod link;
mod mix;
mod osc;
mod recall;
mod sim;
mod ws;

use anyhow::{Context, Result};
use app::App;
use clap::Parser;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

/// Personal in-ear mixing for Waves eMotion LV1, in the browser of every musician.
#[derive(Parser)]
#[command(version)]
struct Args {
    /// Port of the web app
    #[arg(long, default_value_t = 8080)]
    port: u16,
    /// Folder of the database [default: the application data folder of this user]
    #[arg(long)]
    data_dir: Option<PathBuf>,
    /// Only connect to the desk with this name or address
    #[arg(long)]
    desk_host: Option<String>,
    /// Control port of the desk, skips the search (needs --desk-host)
    #[arg(long, requires = "desk_host")]
    desk_port: Option<u16>,
    /// Use a pretend desk instead of a real one, with its own database
    #[arg(long, conflicts_with_all = ["desk_host", "desk_port"])]
    demo: bool,
    /// Set a new admin PIN (4 to 32 characters)
    #[arg(long)]
    admin_pin: Option<String>,
    /// Name in the network: http://<name>.local
    #[arg(long, default_value = "monmix")]
    name: String,
    /// Do not announce the name in the network
    #[arg(long)]
    no_mdns: bool,
}

fn addresses() -> Vec<IpAddr> {
    let all = if_addrs::get_if_addrs().unwrap_or_default().into_iter().map(|i| i.ip());
    let mut v: Vec<_> = all.filter(|ip| matches!(ip, IpAddr::V4(a) if !a.is_loopback() && !a.is_link_local())).collect();
    v.sort_by_key(|ip| !ip.to_string().starts_with("192.168."));
    v.dedup();
    v
}

/// Announces http://<name>.local, so that the address stays the same when the IP changes
/// (the phones recognise the server, and we recognise them, by this address).
fn announce(name: &str, port: u16, ips: &[IpAddr]) -> Result<mdns_sd::ServiceDaemon> {
    let d = mdns_sd::ServiceDaemon::new()?;
    let props: [(&str, &str); 1] = [("path", "/")];
    d.register(mdns_sd::ServiceInfo::new("_http._tcp.local.", "Mon Mix", &format!("{name}.local."), ips, port, &props[..])?)?;
    Ok(d)
}

fn setup_pin(db: &db::Db, wanted: Option<&str>) -> Result<Option<String>> {
    let pin = match wanted {
        Some(p) => {
            anyhow::ensure!((4..=32).contains(&p.chars().count()), "the PIN needs 4 to 32 characters");
            p.to_string()
        }
        None if db.setting("pin")?.is_some() => return Ok(None),
        None => format!("{:06}", rand::random::<u32>() % 1_000_000),
    };
    db.set_setting("pin", &api::hash_pin(&pin)?)?;
    db.revoke_admins()?;
    Ok(Some(pin))
}

fn main() {
    let Err(e) = run() else { return };
    eprintln!("\n  {e:#}\n");
    if cfg!(windows) {
        // Started by double click the window would close before anyone can read this.
        eprintln!("  Press Enter to close.");
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    std::process::exit(1);
}

#[tokio::main]
async fn run() -> Result<()> {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,mdns_sd=off".into());
    tracing_subscriber::fmt().with_env_filter(filter).with_target(false).with_ansi(std::io::IsTerminal::is_terminal(&std::io::stdout())).init();
    let args = Args::parse();

    let dir = match &args.data_dir {
        Some(d) => d.clone(),
        None => directories::ProjectDirs::from("", "", "MonRecall").context("no home folder, use --data-dir")?.data_dir().to_path_buf(),
    };
    std::fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;
    let file = dir.join(if args.demo { "demo.db" } else { "mixes.db" });
    let db = db::Db::open(Some(&file)).with_context(|| format!("cannot open {}", file.display()))?;
    db.forget_unused_devices()?;

    let listener = tokio::net::TcpListener::bind(SocketAddr::from(([0, 0, 0, 0], args.port)))
        .await
        .with_context(|| format!("port {} is not free, choose another one with --port", args.port))?;
    // Only now: a PIN that nobody gets to see would lock the engineer out.
    let new_pin = setup_pin(&db, args.admin_pin.as_deref())?;

    let ips = addresses();
    let port = if args.port == 80 { String::new() } else { format!(":{}", args.port) };
    let mut urls: Vec<String> = vec![];
    let mut mdns = None;
    if !args.no_mdns && !ips.is_empty() {
        match announce(&args.name, args.port, &ips) {
            Ok(d) => {
                mdns = Some(d);
                urls.push(format!("http://{}.local{port}", args.name));
            }
            Err(e) => tracing::warn!("could not announce {}.local: {e}", args.name),
        }
    }
    urls.extend(ips.iter().map(|ip| format!("http://{ip}{port}")));

    println!("\n  Mon Mix is running\n");
    println!("  Database        {}", file.display());
    println!("  This computer   http://localhost{port}");
    urls.iter().for_each(|u| println!("  Phones          {u}"));
    if let Some(p) = &new_pin {
        println!("\n  Admin PIN: {p}   (shown only once, change it in the admin view or with --admin-pin)");
    }
    println!();

    let (to_desk, from_app) = mpsc::unbounded_channel();
    let (probe, probes) = mpsc::channel(16);
    let app = App::new(db, to_desk, probe, urls, args.demo)?;
    let target = match args.demo {
        true => link::Target { host: Some("127.0.0.1".into()), port: Some(sim::start().await?) },
        false => link::Target { host: args.desk_host, port: args.desk_port },
    };
    tokio::spawn(link::run(app.clone(), target, from_app, probes));
    tokio::spawn(housekeeping(app.clone()));

    let stop = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    tokio::select! {
        r = axum::serve(listener, api::router(app.clone())) => r?,
        _ = stop => {}
    }
    app.autosave(Duration::ZERO); // do not lose what was changed a moment ago
    if let Some(d) = mdns {
        let _ = d.shutdown();
    }
    Ok(())
}

/// Runs all the time, four times a second.
async fn housekeeping(app: Arc<App>) {
    let mut t = tokio::time::interval(Duration::from_millis(250));
    for n in 0u64.. {
        t.tick().await;
        app.settle_scene();
        if n % 20 == 0 {
            app.autosave(Duration::from_secs(20));
        }
        // Safety net in case the desk changed something without telling us.
        if n % 120 == 119 {
            app.reread_open();
        }
    }
}
