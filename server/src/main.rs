mod api;
mod app;
mod autostart;
mod backup;
mod config;
mod cue;
mod db;
mod desk;
#[cfg(any(target_os = "macos", windows))]
mod desktop;
mod discover;
#[cfg(test)]
mod e2e;
mod history;
mod link;
mod mix;
mod osc;
mod recall;
mod sim;
mod solo;
mod update;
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
#[derive(Parser, Clone)]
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
    #[arg(long, default_value = "lautr")]
    name: String,
    /// Do not announce the name in the network
    #[arg(long)]
    no_mdns: bool,
    /// Show a window, as the app on the Mac and a double click on Windows do
    #[arg(long, conflicts_with = "terminal")]
    window: bool,
    /// Never show a window
    #[arg(long)]
    terminal: bool,
    /// Start with the window minimized
    #[arg(long)]
    background: bool,
}

fn addresses() -> Vec<IpAddr> {
    let all = if_addrs::get_if_addrs().unwrap_or_default().into_iter().map(|i| i.ip());
    let mut v: Vec<_> = all.filter(|ip| matches!(ip, IpAddr::V4(a) if !a.is_loopback() && !a.is_link_local())).collect();
    v.sort_by_key(|ip| !ip.to_string().starts_with("192.168."));
    v.dedup();
    v
}

/// Where the phones find us. `http://<name>.local` is announced for that: it stays the same when the IP
/// changes (the phones recognise the server, and we recognise them, by this address).
struct Network {
    mdns: Option<mdns_sd::ServiceDaemon>,
    name: String,
    port: u16,
}
impl Network {
    fn urls(&self, ips: &[IpAddr]) -> Vec<String> {
        let port = if self.port == 80 { String::new() } else { format!(":{}", self.port) };
        let mut urls = vec![];
        if !ips.is_empty()
            && let Some(d) = &self.mdns
        {
            match self.announce(d, ips) {
                Ok(()) => urls.push(format!("http://{}.local{port}", self.name)),
                Err(e) => tracing::warn!("could not announce {}.local: {e}", self.name),
            }
        }
        urls.extend(ips.iter().map(|ip| format!("http://{ip}{port}")));
        urls
    }
    fn announce(&self, d: &mdns_sd::ServiceDaemon, ips: &[IpAddr]) -> Result<()> {
        let props: [(&str, &str); 1] = [("path", "/")];
        Ok(d.register(mdns_sd::ServiceInfo::new("_http._tcp.local.", "lautr", &format!("{}.local.", self.name), ips, self.port, &props[..])?)?)
    }
    /// Started together with the computer we are often faster than its network.
    async fn follow(self, app: Arc<App>, mut known: Vec<IpAddr>) {
        loop {
            tokio::time::sleep(Duration::from_secs(5)).await;
            let ips = addresses();
            if ips != known {
                let urls = self.urls(&ips);
                tracing::info!("the network has changed, phones: {}", if urls.is_empty() { "no network".into() } else { urls.join(", ") });
                *app.join_urls.write().unwrap() = urls;
                known = ips;
            }
        }
    }
}

/// Ctrl+C, or the computer is being shut down.
async fn stopped() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut term) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = term.recv() => {}
            }
            return;
        }
    }
    #[cfg(windows)]
    {
        use tokio::signal::windows::{ctrl_close, ctrl_shutdown};
        if let (Ok(mut close), Ok(mut shutdown)) = (ctrl_close(), ctrl_shutdown()) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = close.recv() => {}
                _ = shutdown.recv() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

fn random_pin() -> String {
    format!("{:06}", rand::random::<u32>() % 1_000_000)
}
fn setup_pin(db: &db::Db, wanted: Option<&str>) -> Result<Option<String>> {
    let pin = match wanted {
        Some(p) => {
            anyhow::ensure!((4..=32).contains(&p.chars().count()), "the PIN needs 4 to 32 characters");
            p.to_string()
        }
        None if db.setting("pin")?.is_some() => return Ok(None),
        None => random_pin(),
    };
    db.set_setting("pin", &api::hash_pin(&pin)?)?;
    db.revoke_admins()?;
    Ok(Some(pin))
}

/// A server that has just started, for whoever tells people about it.
struct Up {
    app: Arc<App>,
    database: PathBuf,
    /// Only if it has just been set: afterwards nobody can read it any more.
    new_pin: Option<String>,
}

/// Why the server has ended.
#[derive(PartialEq)]
enum End {
    Stopped,
    /// There is a new version in the place of this program.
    Updated,
}

fn main() {
    let args = Args::parse();
    #[cfg(any(target_os = "macos", windows))]
    if desktop::wanted(&args) && desktop::main(args.clone()) {
        return;
    }
    let e = match in_terminal(&args) {
        Ok(End::Stopped) => return,
        // Everything has ended, the port is free again.
        Ok(End::Updated) => match update::restart(args.demo) {
            Ok(()) => return,
            Err(e) => e.context("the new version does not start"),
        },
        Err(e) => e,
    };
    eprintln!("\n  {e:#}\n");
    if cfg!(windows) {
        // Started by double click the window would close before anyone can read this.
        eprintln!("  Press Enter to close.");
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    std::process::exit(1);
}

fn log_filter() -> tracing_subscriber::EnvFilter {
    tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,mdns_sd=off".into())
}

#[tokio::main]
async fn in_terminal(args: &Args) -> Result<End> {
    tracing_subscriber::fmt().with_env_filter(log_filter()).with_target(false).with_ansi(std::io::IsTerminal::is_terminal(&std::io::stdout())).init();
    let say = |up: Up| {
        println!("\n  lautr {} is running\n", update::VERSION);
        println!("  Database        {}", up.database.display());
        println!("  This computer   http://localhost:{}", args.port);
        up.app.join_urls.read().unwrap().iter().for_each(|u| println!("  Phones          {u}"));
        if let Some(p) = &up.new_pin {
            println!("\n  Admin PIN: {p}   (shown only once, change it in the admin view or with --admin-pin)");
        }
        println!();
    };
    serve(args, false, say, stopped()).await
}

fn data_dir(args: &Args) -> Result<PathBuf> {
    let dir = match &args.data_dir {
        Some(d) => d.clone(),
        None => {
            let of = |name| directories::ProjectDirs::from("", "", name).map(|d| d.data_dir().to_path_buf());
            let new = of("lautr").context("no home folder, use --data-dir")?;
            // The name of the program before. The mixes stay where they are.
            of("MonRecall").filter(|old| old.is_dir() && !new.exists()).unwrap_or(new)
        }
    };
    std::fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;
    Ok(dir)
}

/// The whole server, until `stop` or an update.
async fn serve(args: &Args, window: bool, up: impl FnOnce(Up), stop: impl Future<Output = ()>) -> Result<End> {
    let dir = data_dir(args)?;
    let file = dir.join(if args.demo { "demo.db" } else { "mixes.db" });
    let db = db::Db::open(Some(&file)).with_context(|| format!("cannot open {}", file.display()))?;
    db.forget_unused_devices()?;

    let listener = tokio::net::TcpListener::bind(SocketAddr::from(([0, 0, 0, 0], args.port)))
        .await
        .with_context(|| format!("port {} is not free, choose another one with --port", args.port))?;
    // Only now: a PIN that nobody gets to see would lock the engineer out.
    let new_pin = setup_pin(&db, args.admin_pin.as_deref())?;

    let mdns = match args.no_mdns {
        true => None,
        false => mdns_sd::ServiceDaemon::new().inspect_err(|e| tracing::warn!("could not announce {}.local: {e}", args.name)).ok(),
    };
    let net = Network { mdns: mdns.clone(), name: args.name.clone(), port: args.port };
    let ips = addresses();
    let urls = net.urls(&ips);

    let (to_desk, from_app) = mpsc::unbounded_channel();
    let (probe, probes) = mpsc::channel(16);
    let app = App::new(db, to_desk, probe, if args.demo { None } else { autostart::Autostart::new(&dir, window) }, &dir, args.demo)?;
    *app.join_urls.write().unwrap() = urls;
    if let Some(a) = &app.autostart {
        a.replace_old_name();
    }
    up(Up { app: app.clone(), database: file, new_pin });
    tokio::spawn(net.follow(app.clone(), ips));
    let target = match args.demo {
        true => link::Target { host: Some("127.0.0.1".into()), port: Some(sim::start().await?) },
        false => link::Target { host: args.desk_host.clone(), port: args.desk_port },
    };
    tokio::spawn(link::run(app.clone(), target, from_app, probes));
    tokio::spawn(housekeeping(app.clone()));
    tokio::spawn(app.clone().keep_backing_up());
    let a = app.clone();
    tokio::spawn(async move { a.updates.keep_looking().await });

    let end = tokio::select! {
        r = axum::serve(listener, api::router(app.clone())) => r.map(|()| End::Stopped)?,
        _ = stop => End::Stopped,
        _ = app.restart.notified() => End::Updated,
    };
    let _nobody_loads = if end == End::Updated { app.no_more_loading().await } else { None };
    app.autosave(Duration::ZERO); // do not lose what was changed a moment ago
    app.stop_cue().await;
    app.stop_solos().await;
    // The computer is often switched off right after the service. It does not wait long for us.
    let _ = tokio::time::timeout(Duration::from_secs(3), app.back_up(backup::When::Changed)).await;
    if let Some(d) = mdns {
        let _ = d.shutdown();
    }
    Ok(end)
}

/// Runs all the time, four times a second.
async fn housekeeping(app: Arc<App>) {
    let mut t = tokio::time::interval(Duration::from_millis(250));
    for n in 0u64.. {
        t.tick().await;
        app.settle_scene();
        app.settle_solos();
        app.settle_cue();
        if n % 20 == 0 {
            app.autosave(Duration::from_secs(20));
        }
        // Safety net in case the desk changed something without telling us.
        if n % 120 == 119 {
            app.reread_open();
        }
    }
}
