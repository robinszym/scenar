//! scenar-server: the shared stories of scenar.cheapmo.ch.
//!
//! `POST /api/stories` keeps a new story, sent as a Yrs update, under a
//! fresh random id and answers that id. `GET /api/stories/{id}` says whether
//! it exists. `GET /api/stories/{id}/live` is a WebSocket on which the
//! browsers open on a story keep it in sync, by the Yjs sync protocol (see
//! [`room`]). `GET /api/stories/{id}/doc` answers the whole story as a Yrs
//! update, and `POST` to it merges one and passes it on to the browsers: the
//! way a tool without a WebSocket, such as the `scenar` command, edits it. Limits: 2 MiB a story, 20 new stories an hour from one
//! address, 100 versions a story; nothing expires.
//!
//! With `OIDC_CLIENT_SECRET` set, people sign in through login.cheapmo.ch
//! (see [`login`]): creating a story then needs it, the story is theirs,
//! and `GET /api/mine` lists their stories; `GET /api/me` says who signed
//! in. A story's link still opens it to whoever has it.
//!
//! It serves the listening socket systemd passes it (socket activation),
//! else `SCENAR_HOST:SCENAR_PORT`. Environment: `SCENAR_DATA`, the directory of
//! the stories, `SCENAR_HOST`, 127.0.0.1 by default (0.0.0.0 in a container),
//! `SCENAR_PORT`, 4010 by default, and `SCENAR_SITE`, the
//! directory of the built site (`trunk build`): when given, the server serves
//! it too, so that one process runs all of Scenar.

mod login;
mod room;

use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr};
use std::os::fd::{FromRawFd, OwnedFd};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::Bytes;
use axum::extract::ws::WebSocketUpgrade;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};

use room::Rooms;

/// The most a story may weigh, as the update that recreates it.
pub const MAX_BYTES: usize = 2 << 20;
/// The most versions a story keeps: each may weigh [`MAX_BYTES`].
const MAX_VERSIONS: usize = 100;
/// New stories from one address within [`WINDOW`].
const MAX_NEW: usize = 20;
const WINDOW: Duration = Duration::from_secs(3600);
/// The characters of an id, and how many it has: 16 of 62, about 95 bits.
const ALPHABET: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const ID_LEN: usize = 16;

#[derive(Clone)]
struct App {
    rooms: Rooms,
    data: Arc<PathBuf>,
    created: Arc<Mutex<HashMap<IpAddr, VecDeque<Instant>>>>,
    login: Option<Arc<login::Login>>,
}

#[tokio::main]
async fn main() {
    let data = PathBuf::from(std::env::var("SCENAR_DATA").unwrap_or_else(|_| "data".into()));
    std::fs::create_dir_all(&data).expect("the data directory can be made");
    let port: u16 = std::env::var("SCENAR_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(4010);
    let login = login::Login::from_env().map(Arc::new);
    let app = App { rooms: Rooms::new(data.clone()), data: Arc::new(data), created: Default::default(), login };
    tokio::spawn(app.rooms.clone().keep());
    let router = Router::new()
        .route("/api/stories", post(create))
        .route("/api/stories/{id}", get(exists))
        .route("/api/stories/{id}/live", get(live))
        .route("/api/stories/{id}/doc", get(doc).post(merge))
        .route("/api/stories/{id}/owner", get(owner).post(claim))
        .route("/api/stories/{id}/review", get(review_info).post(review_link).delete(review_unlink))
        .route("/api/stories/{id}/versions", get(versions).post(save_version))
        .route("/api/stories/{id}/versions/{n}", get(version))
        .route("/api/review/{token}", get(review_exists))
        .route("/api/review/{token}/live", get(review_live))
        .route("/api/review/{token}/versions", get(review_versions))
        .route("/api/review/{token}/versions/{m}", get(review_version))
        .route("/api/me", get(me))
        .route("/api/mine", get(mine))
        .route("/login/start", get(login_start))
        .route("/login/callback", get(login_callback))
        .route("/logout", get(logout))
        .fallback(site)
        .layer(DefaultBodyLimit::max(MAX_BYTES))
        .with_state(app.clone());
    println!("scenar-server: stories in {}", app.data.display());
    match inherited_listener() {
        Some(socket) => {
            socket.set_nonblocking(true).expect("the socket is usable");
            let listener = tokio::net::UnixListener::from_std(socket).expect("the socket is usable");
            println!("scenar-server on the socket systemd passed");
            axum::serve(listener, router).with_graceful_shutdown(stopped()).await
        }
        None => {
            let host: IpAddr =
                std::env::var("SCENAR_HOST").ok().and_then(|h| h.parse().ok()).unwrap_or(Ipv4Addr::LOCALHOST.into());
            let listener = tokio::net::TcpListener::bind((host, port)).await.expect("the port is free");
            println!("scenar-server on {host}:{port}");
            axum::serve(listener, router).with_graceful_shutdown(stopped()).await
        }
    }
    .expect("the server runs");
    app.rooms.flush_all().await;
}

/// The one listening socket systemd passes this process, by the protocol of
/// `sd_listen_fds`: `LISTEN_PID` names it, `LISTEN_FDS` counts the sockets,
/// which begin at descriptor 3. It comes back as a duplicate that closes on
/// exec, and descriptor 3 is closed, so no child could inherit the listener.
fn inherited_listener() -> Option<UnixListener> {
    let ours = std::env::var("LISTEN_PID").ok()?.parse::<u32>().ok()? == std::process::id();
    let one = std::env::var("LISTEN_FDS").ok()? == "1";
    if !(ours && one) {
        return None;
    }
    // SAFETY: by the protocol, descriptor 3 is a listening socket this process owns.
    let passed = unsafe { OwnedFd::from_raw_fd(3) };
    Some(UnixListener::from(passed.try_clone().expect("the socket can be duplicated")))
}

/// Resolves when the process is asked to stop: SIGINT, or SIGTERM, which
/// systemd and Podman send.
async fn stopped() {
    use tokio::signal::unix::{SignalKind, signal};
    let mut term = signal(SignalKind::terminate()).expect("SIGTERM can be awaited");
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = term.recv() => {}
    }
}

/// A fresh id, from the system's randomness, each character drawn evenly.
fn fresh_id() -> String {
    let mut id = String::with_capacity(ID_LEN);
    while id.len() < ID_LEN {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).expect("the system has randomness");
        // 248 = 4 × 62: bytes below it map evenly onto the alphabet.
        for b in bytes.into_iter().filter(|&b| b < 248).take(ID_LEN - id.len()) {
            id.push(ALPHABET[(b % 62) as usize] as char);
        }
    }
    id
}

pub fn valid_id(id: &str) -> bool {
    id.len() == ID_LEN && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// The address a request comes from, as Caddy forwards it. Only Caddy, or
/// a local client in development, reaches the server; without the header the
/// request is local.
fn client(headers: &HeaderMap) -> IpAddr {
    headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST))
}

async fn create(State(app): State<App>, headers: HeaderMap, body: Bytes) -> Response {
    let owner = app.login.as_ref().map(|l| l.user(&headers));
    if owner == Some(None) {
        return (StatusCode::UNAUTHORIZED, "sign in to create a story").into_response();
    }
    if body.len() > MAX_BYTES {
        return (StatusCode::PAYLOAD_TOO_LARGE, "story too large").into_response();
    }
    {
        let now = Instant::now();
        let mut created = app.created.lock().expect("not poisoned");
        created.retain(|_, times| {
            times.retain(|t| now.duration_since(*t) < WINDOW);
            !times.is_empty()
        });
        let times = created.entry(client(&headers)).or_default();
        if times.len() >= MAX_NEW {
            return (StatusCode::TOO_MANY_REQUESTS, "too many new stories this hour").into_response();
        }
        times.push_back(now);
    }
    let id = loop {
        let id = fresh_id();
        if !app.data.join(format!("{id}.ydoc")).exists() {
            break id;
        }
    };
    match room::create(&app.data, &id, &body).await {
        Ok(()) => {
            if let Some(Some(name)) = owner
                && let Err(e) = tokio::fs::write(app.data.join(format!("{id}.owner")), name).await
            {
                eprintln!("cannot record who owns {id}: {e}");
            }
            (StatusCode::CREATED, id).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, e).into_response(),
    }
}

async fn exists(State(app): State<App>, Path(id): Path<String>) -> StatusCode {
    if valid_id(&id) && app.data.join(format!("{id}.ydoc")).exists() {
        StatusCode::NO_CONTENT
    } else {
        StatusCode::NOT_FOUND
    }
}

/// A file of the site, or its page for any other path, such as a story's
/// link; nothing without `SCENAR_SITE`.
async fn site(uri: axum::http::Uri) -> Response {
    match std::env::var("SCENAR_SITE") {
        Ok(dir) => site_file(std::path::Path::new(&dir), uri.path()).await,
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

/// The file at `path` in `dir`, or its `index.html` when there is none or
/// the path would leave `dir` or show a hidden file.
async fn site_file(dir: &std::path::Path, path: &str) -> Response {
    let rel = path.trim_start_matches('/');
    let safe = !rel.is_empty() && !rel.split('/').any(|part| part == ".." || part.starts_with('.'));
    let file = match if safe { tokio::fs::read(dir.join(rel)).await.ok() } else { None } {
        Some(bytes) => Some((rel, bytes)),
        None => tokio::fs::read(dir.join("index.html")).await.ok().map(|b| ("index.html", b)),
    };
    let Some((name, bytes)) = file else { return StatusCode::NOT_FOUND.into_response() };
    let kind = match name.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript",
        Some("wasm") => "application/wasm",
        Some("css") => "text/css",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("ttf") => "font/ttf",
        _ => "application/octet-stream",
    };
    ([(axum::http::header::CONTENT_TYPE, kind)], bytes).into_response()
}

/// Who signed in, as `{"name": …}`; 401 if nobody, 404 without accounts.
async fn me(State(app): State<App>, headers: HeaderMap) -> Response {
    let Some(login) = &app.login else { return StatusCode::NOT_FOUND.into_response() };
    match login.user(&headers) {
        Some(name) => axum::Json(serde_json::json!({ "name": name })).into_response(),
        None => StatusCode::UNAUTHORIZED.into_response(),
    }
}

/// Who owns the story `id`, as `{"owner": name}`, `null` if nobody does:
/// made before accounts, or by a client not signed in.
async fn owner(State(app): State<App>, Path(id): Path<String>) -> Response {
    if !(valid_id(&id) && app.data.join(format!("{id}.ydoc")).exists()) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let owner = tokio::fs::read_to_string(app.data.join(format!("{id}.owner"))).await.ok();
    axum::Json(serde_json::json!({ "owner": owner })).into_response()
}

/// Makes who signed in the owner of the story `id`, if nobody is; it then
/// lists among theirs. 409 if someone else owns it.
async fn claim(State(app): State<App>, Path(id): Path<String>, headers: HeaderMap) -> Response {
    let Some(login) = &app.login else { return StatusCode::NOT_FOUND.into_response() };
    let Some(name) = login.user(&headers) else { return StatusCode::UNAUTHORIZED.into_response() };
    if !(valid_id(&id) && app.data.join(format!("{id}.ydoc")).exists()) {
        return StatusCode::NOT_FOUND.into_response();
    }
    match take(&app.data.join(format!("{id}.owner")), &name).await {
        Ok(true) => StatusCode::OK.into_response(),
        Ok(false) => StatusCode::CONFLICT.into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// Writes `name` in the owner file `path` if it has none. Whether `name`
/// owns it now. Of two taking it at once, one wins: the file is made new.
async fn take(path: &std::path::Path, name: &str) -> std::io::Result<bool> {
    use tokio::io::AsyncWriteExt;
    match tokio::fs::OpenOptions::new().write(true).create_new(true).open(path).await {
        Ok(mut file) => file.write_all(name.as_bytes()).await.map(|()| true),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(tokio::fs::read_to_string(path).await? == name),
        Err(e) => Err(e),
    }
}

/// The stories of who signed in, as `[{"id", "title"}]`, the latest first.
async fn mine(State(app): State<App>, headers: HeaderMap) -> Response {
    let Some(login) = &app.login else { return StatusCode::NOT_FOUND.into_response() };
    let Some(name) = login.user(&headers) else { return StatusCode::UNAUTHORIZED.into_response() };
    let mut found = Vec::new();
    let Ok(mut dir) = tokio::fs::read_dir(&*app.data).await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    while let Ok(Some(entry)) = dir.next_entry().await {
        let path = entry.path();
        let Some(id) = path.file_name().and_then(|f| f.to_str()).and_then(|f| f.strip_suffix(".owner")) else {
            continue;
        };
        if !valid_id(id) || tokio::fs::read_to_string(&path).await.ok().as_deref() != Some(name.as_str()) {
            continue;
        }
        let title = match app.rooms.open(id).await {
            Some(room) => room.lock().await.title(),
            None => continue,
        };
        let when = entry.metadata().await.and_then(|m| m.modified()).ok();
        found.push((when, id.to_string(), title));
    }
    found.sort_by_key(|f| std::cmp::Reverse(f.0));
    let list: Vec<_> =
        found.into_iter().map(|(_, id, title)| serde_json::json!({ "id": id, "title": title })).collect();
    axum::Json(list).into_response()
}

async fn login_start(
    State(app): State<App>,
    axum::extract::Query(q): axum::extract::Query<HashMap<String, String>>,
) -> Response {
    match &app.login {
        Some(login) => login.start(q.get("rd").map(String::as_str)),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn login_callback(
    State(app): State<App>,
    headers: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<HashMap<String, String>>,
) -> Response {
    match &app.login {
        Some(login) => login.callback(&headers, &q).await,
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn logout(State(app): State<App>, headers: HeaderMap) -> Response {
    match &app.login {
        Some(login) => login.logout(&headers),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn doc(State(app): State<App>, Path(id): Path<String>) -> Response {
    match if valid_id(&id) { app.rooms.open(&id).await } else { None } {
        Some(room) => room.lock().await.encode().into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn merge(State(app): State<App>, Path(id): Path<String>, body: Bytes) -> StatusCode {
    let Some(room) = (if valid_id(&id) { app.rooms.open(&id).await } else { None }) else {
        return StatusCode::NOT_FOUND;
    };
    match room.lock().await.apply(room::NOBODY, body.to_vec()) {
        Ok(()) => StatusCode::NO_CONTENT,
        Err(room::Refused::TooLarge) => StatusCode::PAYLOAD_TOO_LARGE,
        Err(room::Refused::NotAnUpdate) => StatusCode::BAD_REQUEST,
    }
}

async fn live(State(app): State<App>, Path(id): Path<String>, ws: WebSocketUpgrade) -> Response {
    let Some(room) = (if valid_id(&id) { app.rooms.open(&id).await } else { None }) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    ws.max_message_size(MAX_BYTES + 1024).on_upgrade(move |socket| room::serve(room, socket, false))
}

// Versions, as commits: a named copy of the whole story, kept for good.
// `data/<id>.versions` lists them, one JSON object a line ({n, name, at, by});
// `data/<id>.v<n>.ydoc` holds each.

/// The versions of `id`, oldest first, as a JSON array.
async fn versions(State(app): State<App>, Path(id): Path<String>) -> Response {
    if !valid_id(&id) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let lines = tokio::fs::read_to_string(app.data.join(format!("{id}.versions"))).await.unwrap_or_default();
    let list: Vec<serde_json::Value> = lines.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    axum::Json(list).into_response()
}

/// Keeps the story `id` as it stands now, under the name the body gives.
async fn save_version(State(app): State<App>, Path(id): Path<String>, headers: HeaderMap, body: Bytes) -> Response {
    let Some(room) = (if valid_id(&id) { app.rooms.open(&id).await } else { None }) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let name: String = String::from_utf8_lossy(&body).chars().filter(|c| !c.is_control()).take(200).collect();
    let by = app.login.as_ref().and_then(|l| l.user(&headers)).unwrap_or_default();
    // The room's lock keeps two saves from taking the same number.
    let room = room.lock().await;
    let list = app.data.join(format!("{id}.versions"));
    let n = tokio::fs::read_to_string(&list).await.map_or(0, |l| l.lines().count()) + 1;
    if n > MAX_VERSIONS {
        return (StatusCode::INSUFFICIENT_STORAGE, "too many versions").into_response();
    }
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    let line = serde_json::json!({ "n": n, "name": name.trim(), "at": at, "by": by }).to_string() + "\n";
    let kept = async {
        tokio::fs::write(app.data.join(format!("{id}.v{n}.ydoc")), room.encode()).await?;
        use tokio::io::AsyncWriteExt;
        tokio::fs::OpenOptions::new().create(true).append(true).open(&list).await?.write_all(line.as_bytes()).await
    };
    match kept.await {
        Ok(()) => (StatusCode::CREATED, n.to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// The version `n` of `id`, as an update that recreates it.
async fn version(State(app): State<App>, Path((id, n)): Path<(String, u32)>) -> Response {
    if !valid_id(&id) {
        return StatusCode::NOT_FOUND.into_response();
    }
    match tokio::fs::read(app.data.join(format!("{id}.v{n}.ydoc"))).await {
        Ok(bytes) => bytes.into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

// Review links, as on review.cheapmo.ch: /r/<token> opens a version of the
// story to read and comment, nothing else, without giving its link away.
// Producers read a draft that holds still: the version's own room, whose
// text no reader can change, keeps their comments. One link per story:
// `data/<id>.review` holds the token, `data/<token>.reviewof` the room it
// opens, `<id>.v<n>` (or `<id>`, the story as it is, for links made
// before). Whoever has the story's link makes, points or withdraws it.

/// The review link of `id` pointed at its version `n`, the body; made if
/// need be. Answers the token.
async fn review_link(State(app): State<App>, Path(id): Path<String>, body: Bytes) -> Response {
    let n: Option<u32> = std::str::from_utf8(&body).ok().and_then(|b| b.trim().parse().ok());
    let room = match n {
        Some(n) => format!("{id}.v{n}"),
        None => id.clone(),
    };
    if !(valid_id(&id) && app.data.join(format!("{room}.ydoc")).exists()) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let mine = app.data.join(format!("{id}.review"));
    let (token, made) = match tokio::fs::read_to_string(&mine).await {
        Ok(token) if valid_token(&token) => (token, false),
        _ => (fresh_id() + &fresh_id()[..8], true),
    };
    let kept = async {
        tokio::fs::write(app.data.join(format!("{token}.reviewof")), &room).await?;
        tokio::fs::write(&mine, &token).await
    };
    match kept.await {
        Ok(()) => (if made { StatusCode::CREATED } else { StatusCode::OK }, token).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// The review link of `id`, if it has one: its token and the version it
/// opens, `null` for the story as it is.
async fn review_info(State(app): State<App>, Path(id): Path<String>) -> Response {
    let token =
        if valid_id(&id) { tokio::fs::read_to_string(app.data.join(format!("{id}.review"))).await.ok() } else { None };
    let Some(token) = token.filter(|t| valid_token(t)) else { return StatusCode::NOT_FOUND.into_response() };
    let Some((_, version)) = reviewed(&app, &token).await else { return StatusCode::NOT_FOUND.into_response() };
    axum::Json(serde_json::json!({ "token": token, "version": version })).into_response()
}

/// Withdraws the review link of `id`: its token opens nothing any more.
async fn review_unlink(State(app): State<App>, Path(id): Path<String>) -> StatusCode {
    if !valid_id(&id) {
        return StatusCode::NOT_FOUND;
    }
    let mine = app.data.join(format!("{id}.review"));
    if let Ok(token) = tokio::fs::read_to_string(&mine).await
        && valid_token(&token)
    {
        _ = tokio::fs::remove_file(app.data.join(format!("{token}.reviewof"))).await;
    }
    _ = tokio::fs::remove_file(&mine).await;
    StatusCode::NO_CONTENT
}

fn valid_token(token: &str) -> bool {
    token.len() == ID_LEN + 8 && token.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// The room a review token opens, `<id>` or `<id>.v<n>`, and its version.
async fn reviewed(app: &App, token: &str) -> Option<(String, Option<u32>)> {
    if !valid_token(token) {
        return None;
    }
    let room = tokio::fs::read_to_string(app.data.join(format!("{token}.reviewof"))).await.ok()?;
    let (id, n) = match room.split_once(".v") {
        Some((id, n)) => (id, Some(n.parse().ok()?)),
        None => (room.as_str(), None),
    };
    valid_id(id).then_some((room.clone(), n))
}

/// What a review token opens: the version, with its name and date, from
/// the story's list; `null` for the story as it is.
async fn review_exists(State(app): State<App>, Path(token): Path<String>) -> Response {
    let Some((room, n)) = reviewed(&app, &token).await else { return StatusCode::NOT_FOUND.into_response() };
    let id = room.split('.').next().unwrap_or_default();
    let lines = tokio::fs::read_to_string(app.data.join(format!("{id}.versions"))).await.unwrap_or_default();
    let version = n.and_then(|n| {
        lines.lines().filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok()).find(|v| v["n"] == n)
    });
    axum::Json(serde_json::json!({ "version": version })).into_response()
}

/// The versions a reader may set the one they read against: those before
/// it, all of them on a link to the story as it is.
async fn review_versions(State(app): State<App>, Path(token): Path<String>) -> Response {
    let Some((room, n)) = reviewed(&app, &token).await else { return StatusCode::NOT_FOUND.into_response() };
    let id = room.split('.').next().unwrap_or_default();
    let lines = tokio::fs::read_to_string(app.data.join(format!("{id}.versions"))).await.unwrap_or_default();
    let list: Vec<serde_json::Value> = lines
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter(|v| n.is_none_or(|n| v["n"].as_u64().is_some_and(|m| m < u64::from(n))))
        .collect();
    axum::Json(list).into_response()
}

/// The version `m` of the story a reader reads, if it comes before theirs.
async fn review_version(State(app): State<App>, Path((token, m)): Path<(String, u32)>) -> Response {
    let Some((room, n)) = reviewed(&app, &token).await else { return StatusCode::NOT_FOUND.into_response() };
    if n.is_some_and(|n| m >= n) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let id = room.split('.').next().unwrap_or_default();
    match tokio::fs::read(app.data.join(format!("{id}.v{m}.ydoc"))).await {
        Ok(bytes) => bytes.into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn review_live(State(app): State<App>, Path(token): Path<String>, ws: WebSocketUpgrade) -> Response {
    let Some((room, _)) = reviewed(&app, &token).await else { return StatusCode::NOT_FOUND.into_response() };
    let Some(room) = app.rooms.open(&room).await else { return StatusCode::NOT_FOUND.into_response() };
    ws.max_message_size(MAX_BYTES + 1024).on_upgrade(move |socket| room::serve(room, socket, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_sixteen_alphanumerics_and_differ() {
        let (a, b) = (fresh_id(), fresh_id());
        assert!(valid_id(&a) && valid_id(&b) && a != b);
        assert!(!valid_id("../../etc/passwd") && !valid_id("abc"));
    }

    #[tokio::test]
    async fn a_story_without_owner_goes_to_who_takes_it_first() {
        let path = std::env::temp_dir().join(format!("scenar-owner-{}", std::process::id()));
        _ = std::fs::remove_file(&path);
        assert!(take(&path, "robin").await.unwrap());
        assert!(take(&path, "robin").await.unwrap(), "taking it again is fine");
        assert!(!take(&path, "mario").await.unwrap());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "robin");
        std::fs::remove_file(path).unwrap();
    }

    #[tokio::test]
    async fn a_review_token_opens_the_version_its_link_points_at() {
        let data = std::env::temp_dir().join(format!("scenar-review-{}", std::process::id()));
        std::fs::create_dir_all(&data).unwrap();
        let id = fresh_id();
        std::fs::write(data.join(format!("{id}.ydoc")), "").unwrap();
        std::fs::write(data.join(format!("{id}.v1.ydoc")), "").unwrap();
        let app = App {
            rooms: Rooms::new(data.clone()),
            data: Arc::new(data.clone()),
            created: Default::default(),
            login: None,
        };
        let point = |body: &'static str| {
            let app = app.clone();
            let id = id.clone();
            async move {
                let r = review_link(State(app), Path(id), Bytes::from(body)).await;
                let status = r.status();
                (status, String::from_utf8(axum::body::to_bytes(r.into_body(), 1024).await.unwrap().to_vec()).unwrap())
            }
        };
        let (status, token) = point("1").await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(reviewed(&app, &token).await, Some((format!("{id}.v1"), Some(1))));
        let (status, again) = point("").await;
        assert_eq!((status, &again), (StatusCode::OK, &token), "one link per story, repointed");
        assert_eq!(reviewed(&app, &token).await, Some((id.clone(), None)));
        assert_eq!(point("2").await.0, StatusCode::NOT_FOUND, "no such version");
        assert_eq!(review_unlink(State(app.clone()), Path(id.clone())).await, StatusCode::NO_CONTENT);
        assert_eq!(reviewed(&app, &token).await, None);
        std::fs::remove_dir_all(data).unwrap();
    }

    #[tokio::test]
    async fn the_site_never_serves_a_file_outside_its_directory() {
        let root = std::env::temp_dir().join(format!("scenar-site-{}", std::process::id()));
        let dir = root.join("site");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), "page").unwrap();
        std::fs::write(dir.join("app.wasm"), "wasm").unwrap();
        std::fs::write(dir.join(".env"), "hidden").unwrap();
        std::fs::write(root.join("secret"), "secret").unwrap();
        let body = |path: &'static str| {
            let dir = dir.clone();
            async move {
                let r = site_file(&dir, path).await;
                let kind = r.headers()["content-type"].to_str().unwrap().to_string();
                let bytes = axum::body::to_bytes(r.into_body(), 1024).await.unwrap();
                (kind, String::from_utf8(bytes.to_vec()).unwrap())
            }
        };
        assert_eq!(body("/app.wasm").await, ("application/wasm".into(), "wasm".into()));
        assert_eq!(body("/UW3qsB5GNpbZ6agt").await.1, "page");
        assert_eq!(body("/../secret").await.1, "page");
        assert_eq!(body("/.env").await.1, "page");
        std::fs::remove_dir_all(root).unwrap();
    }
}
