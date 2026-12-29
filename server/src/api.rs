//! HTTP side: pages, who is this device, stored mixes, admin.

use crate::app::{App, Fail, Recalled};
use crate::backup::{Trouble, When};
use crate::config::{Config, suggest_slots};
use crate::db::{Device, Person};
use crate::desk::Key;
use crate::recall::{Load, Mix, Plan};
use argon2::password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash};
use argon2::Argon2;
use axum::extract::{FromRequestParts, Path, State, WebSocketUpgrade};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

type S = State<Arc<App>>;

/// An error the web app has a text for.
pub struct Err_(StatusCode, &'static str);
type R<T> = Result<T, Err_>;

impl IntoResponse for Err_ {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}
impl<E: Into<anyhow::Error>> From<E> for Err_ {
    fn from(e: E) -> Self {
        tracing::error!("request failed: {:#}", e.into());
        Err_(StatusCode::INTERNAL_SERVER_ERROR, "internal")
    }
}
fn fail(f: Fail) -> Err_ {
    match f {
        Fail::Offline => Err_(StatusCode::SERVICE_UNAVAILABLE, "offline"),
        Fail::NoAux => NO_AUX,
        Fail::Scene => Err_(StatusCode::CONFLICT, "scene"),
        Fail::Other(e) => e.into(),
    }
}
const DENIED: Err_ = Err_(StatusCode::FORBIDDEN, "denied");
const LOCKED: Err_ = Err_(StatusCode::FORBIDDEN, "locked");
const NO_AUX: Err_ = Err_(StatusCode::NOT_FOUND, "no_aux");
const NOT_FOUND: Err_ = Err_(StatusCode::NOT_FOUND, "not_found");
const BAD_NAME: Err_ = Err_(StatusCode::BAD_REQUEST, "bad_name");
const NAME_TAKEN: Err_ = Err_(StatusCode::CONFLICT, "name_taken");
const NOBODY: Err_ = Err_(StatusCode::UNAUTHORIZED, "nobody");

pub fn can_edit(app: &App, cfg: &Config, dev: &Device) -> bool {
    dev.admin || !(cfg.mix_locked || dev.locked || app.desk().locked)
}

// ─── Which device is this? A cookie set by the server lasts over a year, while anything a page
//     stores itself is thrown away by Safari after seven days, just before next Sunday. ─────────

/// The pretend desk has a database of its own. Under the same name it would make every phone that looks in forget who
/// it belongs to.
fn cookie_name(app: &App) -> &'static str {
    // Still with the old name of the program: otherwise every phone would have to say again who it is.
    if app.demo { "monrecall_demo" } else { "monrecall_device" }
}

/// Renewed on every visit; browsers allow 400 days at most.
fn cookie(app: &App, token: &str) -> String {
    format!("{}={token}; Path=/; Max-Age=34560000; HttpOnly; SameSite=Lax", cookie_name(app))
}
pub fn new_token() -> String {
    rand::random::<[u8; 16]>().iter().map(|b| format!("{b:02x}")).collect()
}

fn token(app: &App, h: &HeaderMap) -> Option<String> {
    let all = h.get_all(header::COOKIE);
    let pairs = all.iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';'));
    let t = pairs.filter_map(|p| p.trim().split_once('=')).find(|(k, _)| *k == cookie_name(app))?.1;
    (t.len() == 32 && t.bytes().all(|b| b.is_ascii_hexdigit())).then(|| t.to_string())
}

pub struct Dev(Device);
impl FromRequestParts<Arc<App>> for Dev {
    type Rejection = Err_;
    async fn from_request_parts(p: &mut Parts, app: &Arc<App>) -> R<Self> {
        let t = token(app, &p.headers).ok_or(NOBODY)?;
        app.db.device(&t)?.map(Dev).ok_or(NOBODY)
    }
}
impl Dev {
    fn person(&self) -> R<&Person> {
        self.0.person.as_ref().ok_or(NOBODY)
    }
}
pub struct Admin(Device);
impl FromRequestParts<Arc<App>> for Admin {
    type Rejection = Err_;
    async fn from_request_parts(p: &mut Parts, app: &Arc<App>) -> R<Self> {
        let Dev(d) = Dev::from_request_parts(p, app).await?;
        if d.admin { Ok(Admin(d)) } else { Err(DENIED) }
    }
}

fn label(h: &HeaderMap) -> &'static str {
    let ua = h.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or("");
    let kinds = [("iPhone", "iPhone"), ("iPad", "iPad"), ("Android", "Android"), ("Macintosh", "Mac"), ("Windows", "Windows"), ("Linux", "Linux")];
    kinds.iter().find(|(k, _)| ua.contains(k)).map_or("Browser", |(_, l)| l)
}

fn name(s: &str) -> R<String> {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.is_empty() || s.chars().count() > 40 { Err(BAD_NAME) } else { Ok(s) }
}
fn note(s: &str) -> String {
    s.trim().chars().take(200).collect()
}

pub fn router(app: Arc<App>) -> Router {
    Router::new()
        .route("/api/session", get(session))
        .route("/api/window/{key}", get(window))
        .route("/api/person", post(set_person))
        .route("/api/prefs", put(set_prefs))
        .route("/api/presets", get(presets).post(save))
        .route("/api/presets/others", get(others))
        .route("/api/presets/{id}", put(edit).delete(remove))
        .route("/api/preview", post(preview))
        .route("/api/recall", post(recall))
        .route("/api/undo", post(undo))
        .route("/api/history/{aux}", get(history))
        .route("/api/join", get(join))
        .route("/api/admin/login", post(login))
        .route("/api/admin/logout", post(logout))
        .route("/api/admin", get(admin))
        .route("/api/admin/config", put(set_config))
        .route("/api/admin/pin", put(change_pin))
        .route("/api/admin/autostart", put(set_autostart))
        .route("/api/admin/backup", get(backups).put(set_backup_folder).post(back_up))
        .route("/api/admin/backup/restore", post(restore_backup))
        .route("/api/admin/update", post(install_update))
        .route("/api/admin/update/check", post(check_update))
        .route("/api/admin/devices/{id}", put(edit_device).delete(remove_device))
        .route("/api/admin/people/{id}", put(rename_person).delete(remove_person))
        .route("/api/ws", get(live))
        .route("/api/{*rest}", delete(nothing).get(nothing).post(nothing).put(nothing))
        .fallback(page)
        .with_state(app)
}

async fn nothing() -> Err_ {
    NOT_FOUND
}

async fn session(State(app): S, uri: Uri, h: HeaderMap) -> R<Response> {
    let known = match token(&app, &h) {
        Some(t) => app.db.device(&t)?,
        None => None,
    };
    let dev = match known {
        Some(d) => d,
        None => {
            let t = new_token();
            // An iPad says that it is a Mac, only the touch screen gives it away.
            let label = match label(&h) {
                "Mac" if uri.query() == Some("touch") => "iPad",
                l => l,
            };
            app.db.add_device(&t, label)?
        }
    };
    let prefs = match &dev.person {
        Some(p) => app.db.prefs(p.id)?,
        None => json!({}),
    };
    let address = app.join_urls.read().unwrap().iter().find(|u| u.contains(".local")).cloned();
    let body = json!({ "address": address, "device": dev, "people": app.db.people()?, "prefs": prefs });
    Ok(([(header::SET_COOKIE, cookie(&app, &dev.token)), (header::CACHE_CONTROL, "no-store".into())], Json(body)).into_response())
}

/// The setting with the token of the device that `window` stands for.
pub const WINDOW: &str = "window";
/// The engineer view in the window of this program: always the same device, and always an engineer.
async fn window(State(app): S, Path(key): Path<String>) -> R<Response> {
    if key != app.window_key {
        return Err(DENIED);
    }
    let known = match app.db.setting(WINDOW)? {
        Some(t) => app.db.device(&t)?,
        None => None,
    };
    let dev = match known {
        Some(d) => d,
        None => {
            let t = new_token();
            app.db.set_setting(WINDOW, &t)?;
            app.db.add_device(&t, "App")?
        }
    };
    app.db.set_device_admin(dev.id, true)?;
    app.emit(crate::app::Ev::World);
    let to = [(header::SET_COOKIE, cookie(&app, &dev.token)), (header::CACHE_CONTROL, "no-store".into()), (header::LOCATION, "/#/admin".into())];
    Ok((StatusCode::SEE_OTHER, to).into_response())
}

#[derive(Deserialize)]
struct PersonIn {
    id: Option<i64>,
    name: Option<String>,
}
/// Choose a person, create one, or (both empty) forget who uses this device.
async fn set_person(State(app): S, Dev(d): Dev, Json(b): Json<PersonIn>) -> R<Json<Value>> {
    let id = match (b.id, b.name) {
        (Some(id), _) => Some(app.db.people()?.into_iter().find(|p| p.id == id).ok_or(NOT_FOUND)?.id),
        (None, Some(n)) => Some(app.db.person_by_name(&name(&n)?)?.id),
        (None, None) => None,
    };
    app.db.set_device_person(d.id, id)?;
    app.emit(crate::app::Ev::World);
    Ok(Json(json!({ "ok": true })))
}

async fn set_prefs(State(app): S, dev: Dev, Json(b): Json<Value>) -> R<Json<Value>> {
    if !b.is_object() || b.to_string().len() > 64 * 1024 {
        return Err(Err_(StatusCode::BAD_REQUEST, "bad_request"));
    }
    app.db.set_prefs(dev.person()?.id, &b)?;
    Ok(Json(json!({ "ok": true })))
}

// ─── Stored mixes ───────────────────────────────────────────────────────────

/// A musician may only touch the aux they have open, the engineer every one.
fn own_aux(app: &App, d: &Device, aux: Key) -> R<()> {
    let open = app.clients.lock().unwrap().values().any(|c| c.device == d.id && c.aux == Some(aux));
    if d.admin || open { Ok(()) } else { Err(DENIED) }
}
fn own_preset(app: &App, d: &Device, id: i64) -> R<(crate::db::Preset, Mix)> {
    let (p, m) = app.db.preset(id)?.ok_or(NOT_FOUND)?;
    let mine = d.person.as_ref().is_some_and(|me| p.person_id == Some(me.id));
    if d.admin || mine { Ok((p, m)) } else { Err(DENIED) }
}
fn may_recall(app: &App, d: &Device) -> R<()> {
    let cfg = app.config();
    if d.admin || (can_edit(app, &cfg, d) && !cfg.recall_locked) { Ok(()) } else { Err(LOCKED) }
}

async fn presets(State(app): S, dev: Dev) -> R<Json<Value>> {
    Ok(Json(json!(app.db.presets(dev.person()?.id)?)))
}

/// Everybody may copy from everybody, but not change what belongs to others.
async fn others(State(app): S, dev: Dev) -> R<Json<Value>> {
    Ok(Json(json!(app.db.presets_of_others(dev.person()?.id)?)))
}

#[derive(Deserialize)]
struct SaveIn {
    aux: Key,
    name: Option<String>,
    #[serde(default)]
    note: String,
    /// Overwrite this one instead of making a new one.
    id: Option<i64>,
    /// The engineer stores a mix for somebody else.
    person: Option<i64>,
}
async fn save(State(app): S, dev: Dev, Json(b): Json<SaveIn>) -> R<Json<Value>> {
    own_aux(&app, &dev.0, b.aux)?;
    let id = match b.id {
        Some(id) => {
            let (p, _) = own_preset(&app, &dev.0, id)?;
            if p.kind != "user" {
                return Err(DENIED);
            }
            let person = p.person_id.ok_or(NOT_FOUND)?;
            app.save(b.aux, person, &p.name, &p.note, Some(id)).await.map_err(fail)?
        }
        None => {
            let person = match b.person.filter(|_| dev.0.admin) {
                Some(p) => p,
                None => dev.person()?.id,
            };
            app.save(b.aux, person, &name(b.name.as_deref().unwrap_or(""))?, &note(&b.note), None).await.map_err(fail)?
        }
    };
    Ok(Json(json!({ "id": id })))
}

#[derive(Deserialize)]
struct EditIn {
    name: String,
    #[serde(default)]
    note: String,
}
async fn edit(State(app): S, dev: Dev, Path(id): Path<i64>, Json(b): Json<EditIn>) -> R<Json<Value>> {
    let (p, _) = own_preset(&app, &dev.0, id)?;
    app.db.edit_preset(id, &name(&b.name)?, &note(&b.note))?;
    p.person_id.into_iter().for_each(|p| app.emit(crate::app::Ev::Presets(p)));
    Ok(Json(json!({ "ok": true })))
}
async fn remove(State(app): S, dev: Dev, Path(id): Path<i64>) -> R<Json<Value>> {
    let (p, _) = own_preset(&app, &dev.0, id)?;
    app.db.delete_preset(id)?;
    p.person_id.into_iter().for_each(|p| app.emit(crate::app::Ev::Presets(p)));
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct RecallIn {
    aux: Key,
    #[serde(flatten)]
    from: From_,
    #[serde(default)]
    manual: BTreeMap<Key, Option<Key>>,
    /// The musician's own channels, they stay when a mix is copied.
    #[serde(default)]
    own: Vec<Key>,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum From_ {
    /// A mix of one's own.
    Preset(i64),
    /// A stored mix of somebody else.
    Copy(i64),
    /// The mix somebody else has right now, on this aux.
    Live(Key),
}
impl RecallIn {
    fn load(&self) -> Load<'_> {
        match self.from {
            From_::Preset(_) => Load::Own(&self.manual),
            From_::Copy(_) | From_::Live(_) => Load::Copy(&self.manual, &self.own),
        }
    }
    /// The mix, and whose backup it will be.
    async fn mix(&self, app: &App, d: &Device) -> R<(Option<i64>, Mix)> {
        let me = d.person.as_ref().map(|p| p.id);
        match self.from {
            From_::Preset(id) => own_preset(app, d, id).map(|(p, m)| (p.person_id, m)),
            From_::Copy(id) => {
                let (p, m) = app.db.preset(id)?.ok_or(NOT_FOUND)?;
                if me.is_none() || p.kind == "backup" { Err(DENIED) } else { Ok((me, m)) }
            }
            From_::Live(aux) => {
                let open = app.desk().aux(aux).is_some() && app.config().is_mix_aux(aux);
                if me.is_none() || !open {
                    return Err(DENIED);
                }
                // Only if needed: reading takes the faders out of the other one's hands for a moment.
                if !app.desk().aux(aux).is_some_and(|a| a.fresh) {
                    app.refresh(aux).await.map_err(fail)?;
                }
                Ok((me, app.capture(aux).ok_or(NO_AUX)?.0))
            }
        }
    }
}
async fn preview(State(app): S, dev: Dev, Json(b): Json<RecallIn>) -> R<Json<Plan>> {
    own_aux(&app, &dev.0, b.aux)?;
    let (_, mix) = b.mix(&app, &dev.0).await?;
    Ok(Json(app.preview(b.aux, &mix, b.load()).await.map_err(fail)?))
}
async fn recall(State(app): S, dev: Dev, Json(b): Json<RecallIn>) -> R<Json<Recalled>> {
    may_recall(&app, &dev.0)?;
    own_aux(&app, &dev.0, b.aux)?;
    let (person, mix) = b.mix(&app, &dev.0).await?;
    // In its own task: a phone that drops out must not stop a recall half way.
    let r = tokio::spawn(async move {
        let r = app.recall(b.aux, person, &mix, b.load()).await;
        if let (Ok(_), Some(p)) = (&r, &dev.0.person) {
            app.heard(p, b.aux);
        }
        r
    })
    .await?;
    Ok(Json(r.map_err(fail)?))
}

#[derive(Deserialize)]
struct AuxIn {
    aux: Key,
}
/// Back to how this aux was before the last recall.
async fn undo(State(app): S, dev: Dev, Json(b): Json<AuxIn>) -> R<Json<Recalled>> {
    may_recall(&app, &dev.0)?;
    own_aux(&app, &dev.0, b.aux)?;
    let session = app.desk().session.clone();
    let last = app.db.last_backup(&b.aux.to_string(), &session)?.ok_or(NOT_FOUND)?;
    let (_, mix) = app.db.preset(last.id)?.ok_or(NOT_FOUND)?;
    let r = tokio::spawn(async move {
        let r = app.recall(b.aux, None, &mix, Load::Undo).await;
        if r.is_ok() {
            let _ = app.db.delete_preset(last.id);
            if let Some(p) = &dev.0.person {
                app.heard(p, b.aux);
            }
        }
        r
    });
    Ok(Json(r.await?.map_err(fail)?))
}

/// Every step on this aux since the last scene, the oldest first.
async fn history(State(app): S, dev: Dev, Path(aux): Path<Key>) -> R<Json<Value>> {
    own_aux(&app, &dev.0, aux)?;
    Ok(Json(app.steps(aux)))
}

/// The addresses of this server with their QR codes: musicians pass them on as well.
async fn join(State(app): S, _: Dev) -> Json<Value> {
    Json(codes(&app.join_urls.read().unwrap()))
}
pub fn codes(urls: &[String]) -> Value {
    let qr = |u: &String| {
        let svg = qrcode::QrCode::new(u).map(|c| c.render::<qrcode::render::svg::Color>().min_dimensions(220, 220).build());
        json!({ "url": u, "svg": svg.unwrap_or_default() })
    };
    urls.iter().map(qr).collect()
}

// ─── Admin ──────────────────────────────────────────────────────────────────

pub fn hash_pin(pin: &str) -> anyhow::Result<String> {
    Ok(Argon2::default().hash_password(pin.as_bytes()).map_err(|e| anyhow::anyhow!("{e}"))?.to_string())
}

#[derive(Deserialize)]
struct PinIn {
    pin: String,
}
fn good_pin(p: &str) -> bool {
    (4..=32).contains(&p.chars().count())
}

async fn login(State(app): S, Dev(d): Dev, Json(b): Json<PinIn>) -> R<Json<Value>> {
    const WAIT: Err_ = Err_(StatusCode::TOO_MANY_REQUESTS, "wait");
    {
        let mut l = app.logins.lock().unwrap();
        if l.1.is_some_and(|until| until > Instant::now()) {
            return Err(WAIT);
        }
        // Counted before the check, so that parallel guesses do not slip through.
        l.0 += 1;
        if l.0 >= 5 {
            *l = (0, Some(Instant::now() + Duration::from_secs(60)));
        }
    }
    let stored = app.db.setting("pin")?.unwrap_or_default();
    let ok = PasswordHash::new(&stored).is_ok_and(|h| Argon2::default().verify_password(b.pin.as_bytes(), &h).is_ok());
    if !ok {
        return Err(Err_(StatusCode::FORBIDDEN, "wrong_pin"));
    }
    *app.logins.lock().unwrap() = (0, None);
    app.db.set_device_admin(d.id, true)?;
    app.emit(crate::app::Ev::World);
    Ok(Json(json!({ "ok": true })))
}
async fn logout(State(app): S, Admin(d): Admin) -> R<Json<Value>> {
    app.db.set_device_admin(d.id, false)?;
    app.emit(crate::app::Ev::World);
    Ok(Json(json!({ "ok": true })))
}
async fn change_pin(State(app): S, Admin(d): Admin, Json(b): Json<PinIn>) -> R<Json<Value>> {
    if !good_pin(&b.pin) {
        return Err(Err_(StatusCode::BAD_REQUEST, "bad_pin"));
    }
    app.db.set_setting("pin", &hash_pin(&b.pin)?)?;
    app.db.revoke_admins()?;
    app.db.set_device_admin(d.id, true)?;
    app.emit(crate::app::Ev::World);
    Ok(Json(json!({ "ok": true })))
}

async fn admin(State(app): S, _: Admin) -> R<Json<Value>> {
    let cfg = app.config();
    let suggested = suggest_slots(&app.desk(), &cfg);
    let online: Vec<_> = app.clients.lock().unwrap().values().map(|c| json!({ "device": c.device, "aux": c.aux })).collect();
    Ok(Json(json!({
        "suggested_slots": suggested,
        "devices": app.db.devices()?,
        "online": online,
        "people": app.db.people()?,
        "presets": app.db.all_presets()?,
        "autostart": app.autostart.as_ref().map(|a| a.is_on()),
        "updates": app.updates.possible(),
        "update": app.updates.found(),
        "backup": app.backups.info(),
    })))
}
async fn set_config(State(app): S, _: Admin, Json(c): Json<serde_json::Map<String, Value>>) -> R<Json<Value>> {
    app.patch_config(c).map_err(|e| {
        tracing::warn!("settings not taken: {e:#}");
        Err_(StatusCode::BAD_REQUEST, "bad_request")
    })?;
    app.request_tables(); // auxes that were hidden may be open now
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct AutostartIn {
    on: bool,
}
async fn set_autostart(State(app): S, _: Admin, Json(b): Json<AutostartIn>) -> R<Json<Value>> {
    app.autostart.as_ref().ok_or(NOT_FOUND)?.set(b.on).map_err(|e| {
        tracing::warn!("start with the computer: {e:#}");
        Err_(StatusCode::INTERNAL_SERVER_ERROR, "autostart")
    })?;
    Ok(Json(json!({ "ok": true })))
}

fn no_backup(Trouble(code, e): Trouble) -> Err_ {
    tracing::warn!("backup: {e:#}");
    Err_(if code == "not_found" { StatusCode::NOT_FOUND } else { StatusCode::INTERNAL_SERVER_ERROR }, code)
}
async fn backups(State(app): S, _: Admin) -> R<Json<Value>> {
    let (copies, folders) = app.backup_choices().await.map_err(no_backup)?;
    Ok(Json(json!({ "copies": copies, "folders": folders })))
}
#[derive(Deserialize)]
struct FolderIn {
    folder: String,
}
async fn set_backup_folder(State(app): S, _: Admin, Json(b): Json<FolderIn>) -> R<Json<Value>> {
    app.set_backup_folder(&b.folder).await.map_err(no_backup)?;
    Ok(Json(json!({ "ok": true })))
}
async fn back_up(State(app): S, _: Admin) -> R<Json<Value>> {
    app.autosave(Duration::ZERO);
    app.back_up(When::Now).await.map_err(no_backup)?;
    Ok(Json(json!({ "ok": true })))
}
#[derive(Deserialize)]
struct RestoreIn {
    file: String,
}
async fn restore_backup(State(app): S, _: Admin, Json(b): Json<RestoreIn>) -> R<Json<Value>> {
    app.restore_backup(b.file).await.map_err(no_backup)?;
    Ok(Json(json!({ "ok": true })))
}

async fn check_update(State(app): S, _: Admin) -> R<Json<Value>> {
    let update = app.updates.check().await.map_err(|e| {
        tracing::warn!("could not look for an update: {e:#}");
        Err_(StatusCode::BAD_GATEWAY, "update_check")
    })?;
    Ok(Json(json!({ "update": update })))
}
#[derive(Deserialize)]
struct UpdateIn {
    version: String,
}
/// Answers when the new version is in its place, then the server starts again.
async fn install_update(State(app): S, _: Admin, Json(b): Json<UpdateIn>) -> R<Json<Value>> {
    app.updates.install(&b.version).await.map_err(|e| {
        tracing::warn!("the update failed: {e:#}");
        Err_(StatusCode::INTERNAL_SERVER_ERROR, "update")
    })?;
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await; // the answer goes first
        app.restart.notify_one();
    });
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct DeviceIn {
    locked: bool,
}
async fn edit_device(State(app): S, _: Admin, Path(id): Path<i64>, Json(b): Json<DeviceIn>) -> R<Json<Value>> {
    app.db.set_device_locked(id, b.locked)?;
    app.emit(crate::app::Ev::World);
    Ok(Json(json!({ "ok": true })))
}
async fn remove_device(State(app): S, _: Admin, Path(id): Path<i64>) -> R<Json<Value>> {
    app.db.delete_device(id)?;
    app.emit(crate::app::Ev::World);
    Ok(Json(json!({ "ok": true })))
}
async fn rename_person(State(app): S, _: Admin, Path(id): Path<i64>, Json(b): Json<EditIn>) -> R<Json<Value>> {
    if !app.db.rename_person(id, &name(&b.name)?)? {
        return Err(NAME_TAKEN);
    }
    app.emit(crate::app::Ev::World);
    Ok(Json(json!({ "ok": true })))
}
async fn remove_person(State(app): S, _: Admin, Path(id): Path<i64>) -> R<Json<Value>> {
    app.db.delete_person(id)?;
    app.emit(crate::app::Ev::World);
    Ok(Json(json!({ "ok": true })))
}

// ─── Live connection and pages ──────────────────────────────────────────────

async fn live(State(app): S, Dev(d): Dev, h: HeaderMap, up: WebSocketUpgrade) -> R<Response> {
    // Only our own page may open it, not any website a phone happens to visit.
    let get = |k| h.get(k).and_then(|v: &header::HeaderValue| v.to_str().ok());
    let origin = get(header::ORIGIN).and_then(|o| o.split_once("://")).map(|(_, h)| h);
    if origin.is_some() && origin != get(header::HOST) {
        return Err(DENIED);
    }
    Ok(up.max_message_size(256 * 1024).on_upgrade(move |ws| crate::ws::serve(app, d, ws)))
}

#[derive(rust_embed::RustEmbed)]
#[folder = "../web/dist"]
#[allow_missing = true]
pub struct Web;

async fn page(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let (path, file) = match Web::get(path).filter(|_| !path.is_empty()) {
        Some(f) => (path, f),
        None => match Web::get("index.html") {
            Some(f) => ("index.html", f),
            None => return (StatusCode::NOT_FOUND, "The web app was not built: run npm run build in web/").into_response(),
        },
    };
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    // File names in assets/ contain a hash of their content.
    let cache = if path.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
    ([(header::CONTENT_TYPE, mime.as_ref()), (header::CACHE_CONTROL, cache), (header::X_CONTENT_TYPE_OPTIONS, "nosniff")], file.data).into_response()
}
