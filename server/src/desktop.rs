//! The window of the server, for everybody who does not want a terminal: how it is going, the QR code for the phones,
//! the PIN after the first start. The engineer view has a window of its own, which opens by itself.
//!
//! The server is the same as in a terminal. It runs on its own thread and can be started again with the pretend desk.
//! The window belongs to the main thread, as macOS wants it. Its page is `desktop.html`; it gets everything from
//! `state` twice a second and sends back single words, see `Ui::word`.
//!
//! Closing the window by accident must not take the mixes away from the band, so that asks first.

use crate::app::App;
use crate::{Args, End, Up, api, serve, setup_pin, update};
use anyhow::{Context, Result, anyhow};
use serde_json::{Value, json};
use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget};
use tao::platform::run_return::EventLoopExtRunReturn;
use tao::window::{Window, WindowBuilder};
use tokio::sync::oneshot;
use wry::http::{Request, Response, header::CONTENT_TYPE};
use wry::{NewWindowResponse, WebContext, WebView, WebViewBuilder};

const NAME: &str = "LV1 Mon Recall";
const GROUND: (u8, u8, u8, u8) = (0x20, 0x26, 0x2e, 0xff);
const TICK: Duration = Duration::from_millis(500);
/// A server that ends brings back what somebody has pulled down for a moment. The desk gets this long for it.
const LAST_WORDS: Duration = Duration::from_secs(8);
/// The log starts anew when it is larger than this.
const LOG_SIZE: u64 = 5 * 1024 * 1024;

/// The app on a Mac, and a double click on Windows. In a terminal nothing has changed.
pub fn wanted(args: &Args) -> bool {
    args.window || (!args.terminal && system::opened_as_app())
}

enum Ev {
    Up(Up),
    Ended(Result<End, Failed>),
    /// A word from the page.
    Page(String),
    /// From the menu.
    #[cfg(target_os = "macos")]
    Quit,
}

struct Failed {
    /// What the page has a text for: "ours" (it is running already), "port" or "other".
    kind: &'static str,
    text: String,
}

type Proxy = EventLoopProxy<Ev>;

/// False: there is no window on this computer, for example without WebView2 on an older Windows.
pub fn main(args: Args) -> bool {
    let demo = Arc::new(Mutex::new(args.demo));
    let e = match run(args.clone(), demo.clone()) {
        Ok(None) => return false,
        Ok(Some(End::Stopped)) => return true,
        Ok(Some(End::Updated)) => match update::restart(*demo.lock().unwrap()) {
            Ok(()) => return true,
            Err(e) => e.context("the new version does not start"),
        },
        Err(e) => e,
    };
    tracing::error!("{e:#}");
    eprintln!("\n  {e:#}\n");
    std::process::exit(1);
}

fn run(args: Args, demo: Arc<Mutex<bool>>) -> Result<Option<End>> {
    let dir = crate::data_dir(&args)?;
    let mut events = EventLoopBuilder::<Ev>::with_user_event().build();
    let proxy = events.create_proxy();
    let mut web = WebContext::new(Some(dir.join("window")));
    let (window, view) = match main_window(&events, &proxy, &mut web, args.background) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("\n  There is no window: {e:#}");
            return Ok(None);
        }
    };
    // From here on nobody sees the terminal.
    let log = dir.join("server.log");
    write_log(&log)?;
    system::ready();

    let server = start(args.clone(), proxy.clone());
    let told = proxy.clone();
    std::thread::spawn(move || {
        if let Ok(rt) = tokio::runtime::Runtime::new() {
            rt.block_on(crate::stopped());
            let _ = told.send_event(Ev::Page("quit".into()));
        }
    });
    let open_tech = !args.background;
    let mut ui = Ui { de: false, open_tech, view, window, tech: None, web, args, demo, proxy, log, server, phase: Phase::Starting, pin: None, switching: false, asked: false, shown: String::new(), menu: None };
    let mut end = End::Stopped;
    let mut next = Instant::now();
    events.run_return(|event, target, flow| {
        if *flow != ControlFlow::Exit {
            // Not "from now on": the engineer view causes events all the time and would put it off for ever.
            if Instant::now() >= next {
                next = Instant::now() + TICK;
                ui.show();
            }
            *flow = ControlFlow::WaitUntil(next);
        }
        match event {
            Event::UserEvent(Ev::Ended(Ok(End::Updated))) => {
                end = End::Updated;
                *flow = ControlFlow::Exit;
            }
            Event::UserEvent(e) => {
                if ui.on(e, target) {
                    *flow = ControlFlow::Exit;
                }
            }
            Event::WindowEvent { window_id, event: WindowEvent::CloseRequested, .. } => {
                if ui.tech.as_ref().is_some_and(|(_, w)| w.id() == window_id) {
                    ui.tech = None;
                } else if ui.close() {
                    *flow = ControlFlow::Exit;
                }
            }
            #[cfg(target_os = "macos")]
            Event::Reopen { .. } => ui.front(),
            // Also when the user logs out or the computer is shut down: nothing comes after this.
            Event::LoopDestroyed => ui.server.stop_and_wait(),
            _ => {}
        }
    });
    Ok(Some(end))
}

// ─── The server on its thread ───────────────────────────────────────────────

struct Server {
    stop: Option<oneshot::Sender<()>>,
    /// Closed when it has ended.
    ended: mpsc::Receiver<()>,
}
impl Server {
    fn stop(&mut self) {
        self.stop = None;
    }
    fn stop_and_wait(&mut self) {
        self.stop();
        let _ = self.ended.recv_timeout(LAST_WORDS);
    }
}

fn start(args: Args, proxy: Proxy) -> Server {
    let (stop, stopped) = oneshot::channel::<()>();
    let (running, ended) = mpsc::channel::<()>();
    std::thread::spawn(move || {
        let up = |up| drop(proxy.send_event(Ev::Up(up)));
        let run = || -> Result<End> {
            let rt = tokio::runtime::Runtime::new()?;
            // The other end is dropped to stop it.
            let end = rt.block_on(serve(&args, true, up, async { drop(stopped.await) }));
            rt.shutdown_timeout(Duration::from_secs(1)); // a search for the desk may still be going on
            end
        };
        let end = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).unwrap_or_else(|_| Err(anyhow!("the server has crashed")));
        let end = end.map_err(|e| {
            tracing::error!("{e:#}");
            let taken = e.chain().filter_map(|c| c.downcast_ref::<std::io::Error>()).any(|c| c.kind() == std::io::ErrorKind::AddrInUse);
            let kind = if !taken { "other" } else if is_ours(args.port) { "ours" } else { "port" };
            Failed { kind, text: format!("{e:#}") }
        });
        let _ = proxy.send_event(Ev::Ended(end));
        drop(running);
    });
    Server { stop: Some(stop), ended }
}

/// Is it us who is using the port?
fn is_ours(port: u16) -> bool {
    let page = update::fetch(&format!("http://127.0.0.1:{port}/manifest.webmanifest"), Duration::from_secs(2));
    page.is_ok_and(|p| String::from_utf8_lossy(&p).contains("\"Mon Mix\""))
}

fn write_log(file: &PathBuf) -> Result<()> {
    let fresh = std::fs::metadata(file).is_ok_and(|m| m.len() > LOG_SIZE);
    if fresh {
        let _ = std::fs::remove_file(file);
    }
    let f = std::fs::OpenOptions::new().create(true).append(true).open(file).with_context(|| format!("cannot write {}", file.display()))?;
    tracing_subscriber::fmt().with_env_filter(crate::log_filter()).with_target(false).with_ansi(false).with_writer(Mutex::new(f)).init();
    std::panic::set_hook(Box::new(|p| tracing::error!("{p}")));
    Ok(())
}

// ─── The windows ────────────────────────────────────────────────────────────

fn main_window(target: &EventLoopWindowTarget<Ev>, proxy: &Proxy, web: &mut WebContext, background: bool) -> Result<(Window, WebView)> {
    let window = system::icon(WindowBuilder::new())
        .with_title(NAME)
        .with_inner_size(LogicalSize::new(840.0, 580.0))
        .with_min_inner_size(LogicalSize::new(680.0, 520.0))
        .with_background_color(GROUND)
        .with_focused(!background)
        .build(target)?;
    if background {
        window.set_minimized(true);
    }
    let to_us = proxy.clone();
    let view = WebViewBuilder::new_with_web_context(web)
        .with_background_color(GROUND)
        .with_custom_protocol("monmix".into(), |_, r| page(&r))
        .with_ipc_handler(move |r| drop(to_us.send_event(Ev::Page(r.into_body()))))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_url("monmix://localhost/")
        .build(&window)?;
    Ok((window, view))
}

/// The page of the window and what it needs, all of it from this program.
fn page(r: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let path = r.uri().path().trim_start_matches('/');
    let answer = |mime: &str, body| Response::builder().header(CONTENT_TYPE, mime).body(body).unwrap_or_default();
    if path.is_empty() {
        return answer("text/html; charset=utf-8", Cow::Borrowed(include_bytes!("desktop.html").as_slice()));
    }
    // The web app has the font, under a name with a hash.
    let name = match path.strip_prefix("font/") {
        Some(weight) => api::Web::iter().find(|f| f.contains(&format!("latin-{weight}-normal")) && f.ends_with(".woff2")),
        None => Some(path.to_string().into()),
    };
    match name.and_then(|n| api::Web::get(&n).map(|f| (n, f))) {
        Some((n, f)) => answer(mime_guess::from_path(n.as_ref()).first_or_octet_stream().as_ref(), f.data),
        None => Response::builder().status(404).body(Cow::Borrowed(&[][..])).unwrap_or_default(),
    }
}

enum Phase {
    Starting,
    Up(Arc<App>),
    Failed(Failed),
}

/// The views come before their windows, that is the order they go in.
struct Ui {
    view: WebView,
    window: Window,
    /// The user speaks German, says the page.
    de: bool,
    /// Open the engineer view as soon as the server runs and the new PIN has been read.
    open_tech: bool,
    /// The engineer view.
    tech: Option<(WebView, Window)>,
    web: WebContext,
    args: Args,
    /// `args.demo`, for the restart after an update.
    demo: Arc<Mutex<bool>>,
    proxy: Proxy,
    log: PathBuf,
    server: Server,
    phase: Phase,
    pin: Option<String>,
    /// It has been stopped to start again.
    switching: bool,
    /// The question whether to quit is on the screen.
    asked: bool,
    /// What the page knows.
    shown: String,
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    menu: Option<system::Menu>,
}

impl Ui {
    fn state(&self) -> Value {
        let mut s = json!({ "phase": "starting", "version": update::VERSION, "demo": self.args.demo, "port": self.args.port, "pin": self.pin, "misplaced": system::misplaced() });
        let more = match &self.phase {
            Phase::Starting => json!({}),
            Phase::Failed(f) => json!({ "phase": "failed", "kind": f.kind, "error": f.text }),
            Phase::Up(app) => {
                // Without our own engineer view.
                let own = app.db.setting(api::WINDOW).ok().flatten().and_then(|t| app.db.device(&t).ok().flatten()).map(|d| d.id);
                let clients: Vec<_> = app.clients.lock().unwrap().values().filter(|c| Some(c.device) != own).map(|c| (c.person.clone(), c.aux)).collect();
                let d = app.desk();
                let mut people: Vec<_> = clients.iter().map(|(p, aux)| json!({ "name": p, "aux": aux.map(|a| d.track_name(a)) })).collect();
                people.sort_by_key(|p| p["name"].as_str().map(str::to_lowercase));
                json!({
                    "phase": "up", "connected": d.connected, "host": d.host, "scene": d.scene, "people": people,
                    "codes": api::codes(&app.join_urls.read().unwrap()),
                    "autostart": app.autostart.as_ref().map(|a| a.is_on()),
                    "update": app.updates.found().map(|u| u.version),
                })
            }
        };
        if let (Some(s), Value::Object(more)) = (s.as_object_mut(), more) {
            s.extend(more);
        }
        s
    }
    fn show(&mut self) {
        let now = self.state().to_string();
        if now != self.shown && self.view.evaluate_script(&format!("show({now})")).is_ok() {
            self.shown = now;
        }
    }
    fn front(&self) {
        self.window.set_minimized(false);
        self.window.set_focus();
    }
    /// True: quit now. With nothing to lose, or when somebody insists, there is no question.
    fn close(&mut self) -> bool {
        if self.asked || !matches!(self.phase, Phase::Up(_)) || self.view.evaluate_script("askQuit()").is_err() {
            return true;
        }
        self.asked = true;
        self.front();
        false
    }

    /// True: quit.
    fn on(&mut self, e: Ev, target: &EventLoopWindowTarget<Ev>) -> bool {
        match e {
            Ev::Up(up) => {
                self.args.admin_pin = None; // it is set, not again with the next start
                self.pin = up.new_pin;
                self.phase = Phase::Up(up.app);
                if let Some((view, _)) = &self.tech {
                    let _ = view.load_url(&self.tech_address()); // the pretend desk knows it as another device
                }
            }
            Ev::Ended(_) if self.switching => {
                self.switching = false;
                self.server = start(self.args.clone(), self.proxy.clone());
            }
            Ev::Ended(Err(f)) => self.phase = Phase::Failed(f),
            Ev::Ended(Ok(_)) => return true,
            #[cfg(target_os = "macos")]
            Ev::Quit => return self.close(),
            Ev::Page(word) => return self.word(&word, target),
        }
        self.first_tech(target);
        self.show();
        false
    }
    fn first_tech(&mut self, target: &EventLoopWindowTarget<Ev>) {
        if self.open_tech && self.pin.is_none() && matches!(self.phase, Phase::Up(_)) {
            self.open_tech = false;
            self.tech_or_browser(target);
        }
    }
    fn tech_or_browser(&mut self, target: &EventLoopWindowTarget<Ev>) {
        if let Err(e) = self.open_tech(target) {
            tracing::warn!("no window for the engineer view: {e:#}");
            system::open(&self.tech_address());
        }
    }
    /// Without the PIN if it is our own server.
    fn tech_address(&self) -> String {
        let here = format!("http://localhost:{}/", self.args.port);
        match &self.phase {
            Phase::Up(app) => format!("{here}api/window/{}", app.window_key),
            _ => format!("{here}#/admin"),
        }
    }

    /// What the page sends when somebody taps something. True: quit.
    fn word(&mut self, word: &str, target: &EventLoopWindowTarget<Ev>) -> bool {
        let app = if let Phase::Up(app) = &self.phase { Some(app.clone()) } else { None };
        let here = format!("http://localhost:{}/", self.args.port);
        match word {
            "ready de" | "ready en" => {
                self.de = word.ends_with("de");
                #[cfg(target_os = "macos")]
                if self.menu.is_none() {
                    let proxy = Mutex::new(self.proxy.clone());
                    self.menu = system::menu(NAME, self.de, move || drop(proxy.lock().unwrap().send_event(Ev::Quit)));
                }
                self.shown.clear();
            }
            "tech" => self.tech_or_browser(target),
            "browser" => system::open(&here),
            "log" => system::open(&self.log.to_string_lossy()),
            "autostart on" | "autostart off" => {
                if let Some(Err(e)) = app.and_then(|a| a.autostart.as_ref().map(|a| a.set(word.ends_with("on")))) {
                    tracing::warn!("start with the computer: {e:#}");
                }
                self.shown.clear(); // the switch may have to go back
            }
            "demo on" | "demo off" if !self.switching => {
                self.args.demo = word.ends_with("on");
                *self.demo.lock().unwrap() = self.args.demo;
                self.again();
            }
            "retry" if matches!(self.phase, Phase::Failed(_)) => self.again(),
            "new pin" => {
                if let Some(app) = app {
                    match setup_pin(&app.db, Some(&crate::random_pin())) {
                        Ok(pin) => self.pin = pin,
                        Err(e) => tracing::error!("no new PIN: {e:#}"),
                    }
                    app.emit(crate::app::Ev::World);
                }
            }
            "pin seen" => {
                self.pin = None;
                self.first_tech(target);
            }
            "stay" => self.asked = false,
            "background" => {
                self.asked = false;
                self.window.set_minimized(true);
            }
            "quit" => return true,
            _ => {}
        }
        self.show();
        false
    }

    /// Starts the server again, with what is in `args` now.
    fn again(&mut self) {
        let was_running = !matches!(self.phase, Phase::Failed(_));
        (self.phase, self.pin) = (Phase::Starting, None);
        if was_running {
            self.switching = true; // goes on when it has ended
            self.server.stop();
        } else {
            self.server = start(self.args.clone(), self.proxy.clone());
        }
    }

    fn open_tech(&mut self, target: &EventLoopWindowTarget<Ev>) -> Result<()> {
        if let Some((_, w)) = &self.tech {
            w.set_minimized(false);
            w.set_focus();
            return Ok(());
        }
        let window = system::icon(WindowBuilder::new())
            .with_title(format!("{NAME} · {}", if self.de { "Technik" } else { "Engineer" }))
            .with_inner_size(LogicalSize::new(1180.0, 800.0))
            .with_min_inner_size(LogicalSize::new(360.0, 480.0))
            .with_background_color(GROUND)
            .build(target)?;
        // Only our own pages, everything else belongs into the browser.
        let here = format!("http://localhost:{}/", self.args.port);
        let start = self.tech_address();
        let view = WebViewBuilder::new_with_web_context(&mut self.web)
            .with_background_color(GROUND)
            .with_navigation_handler(move |url| {
                let ours = url.starts_with(&here);
                if !ours {
                    system::open_web(&url);
                }
                ours
            })
            .with_new_window_req_handler(|url, _| {
                system::open_web(&url);
                NewWindowResponse::Deny
            })
            .with_url(start)
            .build(&window)?;
        self.tech = Some((view, window));
        Ok(())
    }
}

// ─── What is different on the two systems ───────────────────────────────────

#[cfg(target_os = "macos")]
mod system {
    use super::*;
    use muda::accelerator::{Accelerator, Code, Modifiers};
    use muda::{MenuEvent, MenuItem, PredefinedMenuItem as Item, Submenu};
    use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};
    pub use muda::Menu;

    pub fn opened_as_app() -> bool {
        std::env::current_exe().is_ok_and(|p| p.to_string_lossy().contains(".app/Contents/MacOS/"))
    }
    /// Opened in the image or among the downloads: macOS runs it from a place that is gone next time, where it can
    /// neither be updated nor started with the computer.
    pub fn misplaced() -> bool {
        std::env::current_exe().is_ok_and(|p| p.starts_with("/Volumes") || p.to_string_lossy().contains("/AppTranslocation/"))
    }
    /// macOS puts apps nobody looks at to sleep. This one has a band behind it.
    pub fn ready() {
        let why = NSString::from_str("The band is mixing");
        let awake = NSProcessInfo::processInfo().beginActivityWithOptions_reason(NSActivityOptions::UserInitiatedAllowingIdleSystemSleep | NSActivityOptions::LatencyCritical, &why);
        std::mem::forget(awake); // for as long as we run
    }
    pub fn icon(w: WindowBuilder) -> WindowBuilder {
        w // it belongs to the app
    }
    /// A file or an address, with the program that is there for it.
    pub fn open(what: &str) {
        if let Err(e) = std::process::Command::new("/usr/bin/open").arg(what).status() {
            tracing::warn!("cannot open {what}: {e}");
        }
    }
    pub fn open_web(url: &str) {
        if url.starts_with("https://") || url.starts_with("http://") {
            open(url);
        }
    }
    /// Without a menu there is no Cmd+Q and no Cmd+C.
    pub fn menu(name: &str, de: bool, quit: impl Fn() + Send + Sync + 'static) -> Option<Menu> {
        let t = |d: &str, e: &str| if de { d.to_string() } else { e.to_string() };
        let end = MenuItem::with_id("quit", t(&format!("{name} beenden"), &format!("Quit {name}")), true, Some(Accelerator::new(Modifiers::META, Code::KeyQ)));
        let build = || -> muda::Result<Menu> {
            let app = Submenu::with_items(name, true, &[
                &Item::hide(Some(&t(&format!("{name} ausblenden"), &format!("Hide {name}")))),
                &Item::hide_others(Some(&t("Andere ausblenden", "Hide Others"))),
                &Item::show_all(Some(&t("Alle einblenden", "Show All"))),
                &Item::separator(),
                &end,
            ])?;
            let edit = Submenu::with_items(t("Bearbeiten", "Edit"), true, &[
                &Item::undo(Some(&t("Widerrufen", "Undo"))),
                &Item::redo(Some(&t("Wiederholen", "Redo"))),
                &Item::separator(),
                &Item::cut(Some(&t("Ausschneiden", "Cut"))),
                &Item::copy(Some(&t("Kopieren", "Copy"))),
                &Item::paste(Some(&t("Einsetzen", "Paste"))),
                &Item::select_all(Some(&t("Alles auswählen", "Select All"))),
            ])?;
            let window = Submenu::with_items(t("Fenster", "Window"), true, &[
                &Item::minimize(Some(&t("Im Dock ablegen", "Minimize"))),
                &Item::fullscreen(Some(&t("Vollbild", "Full Screen"))),
                &Item::close_window(Some(&t("Schließen", "Close"))),
            ])?;
            let menu = Menu::with_items(&[&app, &edit, &window])?;
            menu.init_for_nsapp();
            window.set_as_windows_menu_for_nsapp();
            Ok(menu)
        };
        MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
            if e.id() == "quit" {
                quit();
            }
        })));
        build().inspect_err(|e| tracing::warn!("no menu: {e}")).ok()
    }
}

#[cfg(windows)]
mod system {
    use super::*;
    use std::io::IsTerminal;
    use tao::platform::windows::IconExtWindows;
    use windows_sys::Win32::System::Console::{FreeConsole, GetConsoleProcessList};

    pub type Menu = ();

    /// Windows opens a console for a double click and for the start with the computer. Nobody else is in it then.
    pub fn opened_as_app() -> bool {
        let mut ids = [0u32; 2];
        std::io::stdout().is_terminal() && unsafe { GetConsoleProcessList(ids.as_mut_ptr(), 2) } == 1
    }
    pub fn misplaced() -> bool {
        false
    }
    /// The window is there, the console can go. Until then it would have shown what went wrong.
    pub fn ready() {
        if opened_as_app() {
            unsafe { FreeConsole() };
        }
    }
    pub fn icon(w: WindowBuilder) -> WindowBuilder {
        w.with_window_icon(tao::window::Icon::from_resource(1, None).ok()) // windows/app.rc
    }
    pub fn open(what: &str) {
        if let Err(e) = std::process::Command::new("rundll32").arg("url.dll,FileProtocolHandler").arg(what).status() {
            tracing::warn!("cannot open {what}: {e}");
        }
    }
    pub fn open_web(url: &str) {
        if url.starts_with("https://") || url.starts_with("http://") {
            open(url);
        }
    }
}
