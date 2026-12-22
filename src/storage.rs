//! The browser's side of saving: the draft and the copies of shared links
//! in localStorage, the links this browser opened, the name and colour it
//! shows the others, the JSON file a story is exported to and imported
//! from, and the theme.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use scenar::model::Story;
use serde::{Deserialize, Serialize};
use wasm_bindgen::{JsCast, JsValue};

const STORY_KEY: &str = "scenar.story";
const THEME_KEY: &str = "scenar.theme";
const LINKS_KEY: &str = "scenar.links";
const NAME_KEY: &str = "scenar.name";
const COLOR_KEY: &str = "scenar.color";
const PER_PARAGRAPH_KEY: &str = "scenar.per-paragraph";

/// The colours a reader's cursor may take: distinct, and none the red of
/// warnings.
const COLORS: [&str; 8] = ["#2f64b0", "#2e8b57", "#d2691e", "#7b4fb3", "#00838f", "#8d6e63", "#c2185b", "#558b2f"];

fn window() -> web_sys::Window {
    web_sys::window().expect("a browser window")
}

fn local() -> Option<web_sys::Storage> {
    window().local_storage().ok().flatten()
}

/// The story saved in this browser, if a readable one is there.
pub fn load() -> Option<Story> {
    Story::from_json(&local()?.get_item(STORY_KEY).ok()??).ok()
}

/// Keeps the draft, making room if need be; says so, once, when the
/// browser has none left for it.
pub fn save(story: &Story) {
    thread_local! {
        static WARNED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    let json = story.to_json();
    let kept = set(STORY_KEY, &json) || {
        drop_copies("");
        set(STORY_KEY, &json)
    };
    if !kept && !WARNED.replace(true) {
        alert(
            "Le brouillon n'a pas pu être enregistré dans ce navigateur : il n'y a plus de place. Sauve-le sur un lien (Fichier) ou exporte-le pour ne pas le perdre.",
        );
    }
}

fn get(key: &str) -> Option<String> {
    local()?.get_item(key).ok().flatten()
}

/// Stores `value` under `key`; whether it fit.
fn set(key: &str, value: &str) -> bool {
    local().is_some_and(|s| s.set_item(key, value).is_ok())
}

/// This browser's copy of the shared story `id`, as the update that
/// recreates it.
pub fn copy_of(id: &str) -> Option<Vec<u8>> {
    STANDARD.decode(get(&format!("{COPY_PREFIX}{id}"))?).ok()
}

/// Whether the story `id` was to be saved to the account once signed in;
/// asked once.
pub fn take_claim(id: &str) -> bool {
    let wanted = get(CLAIM_KEY).as_deref() == Some(id);
    if wanted && let Some(s) = local() {
        _ = s.remove_item(CLAIM_KEY);
    }
    wanted
}

/// Saves the story `id` to the account once signed in.
pub fn claim_after_sign_in(id: &str) {
    set(CLAIM_KEY, id);
}

const CLAIM_KEY: &str = "scenar.claim";

pub fn keep_copy(id: &str, update: &[u8]) {
    let (key, value) = (format!("{COPY_PREFIX}{id}"), STANDARD.encode(update));
    if !set(&key, &value) {
        drop_copies(id);
        set(&key, &value);
    }
}

const COPY_PREFIX: &str = "scenar.link.";
/// How many of the latest links keep a copy here: the others are on the server.
const COPIES: usize = 10;

/// Forgets the copies of all but the latest links and `id`, so that they
/// leave room for the draft.
fn drop_copies(id: &str) {
    let Some(s) = local() else { return };
    let latest: Vec<String> = links().into_iter().take(COPIES).map(|l| l.id).collect();
    let keys: Vec<String> = (0..s.length().unwrap_or(0)).filter_map(|i| s.key(i).ok().flatten()).collect();
    for key in keys {
        if let Some(other) = key.strip_prefix(COPY_PREFIX)
            && other != id
            && !latest.iter().any(|l| l == other)
        {
            _ = s.remove_item(&key);
        }
    }
}

/// A shared link this browser opened, with the title its story had.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub id: String,
    pub title: String,
}

/// The links this browser opened, the latest first.
pub fn links() -> Vec<Link> {
    get(LINKS_KEY).and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default()
}

/// Records that the link `id` holds a story titled `title`, keeping its
/// place in the list unless it is new.
pub fn remember(id: &str, title: &str) {
    let mut links = links();
    match links.iter_mut().find(|l| l.id == id) {
        Some(l) if l.title == title => return,
        Some(l) => l.title = title.to_string(),
        None => {
            links.insert(0, Link { id: id.to_string(), title: title.to_string() });
            set(LINKS_KEY, &serde_json::to_string(&links).expect("links serialize"));
            drop_copies(id);
            return;
        }
    }
    set(LINKS_KEY, &serde_json::to_string(&links).expect("links serialize"));
}

/// The name this browser shows the others, empty when none was given.
pub fn name() -> String {
    get(NAME_KEY).unwrap_or_default()
}

pub fn set_name(name: &str) {
    set(NAME_KEY, name);
}

/// Whether a Fountain import makes each paragraph a beat, rather than
/// each scene.
pub fn per_paragraph() -> bool {
    get(PER_PARAGRAPH_KEY).as_deref() == Some("1")
}

pub fn set_per_paragraph(on: bool) {
    set(PER_PARAGRAPH_KEY, if on { "1" } else { "0" });
}

/// The colour of this browser's cursor, drawn once.
pub fn color() -> String {
    get(COLOR_KEY).unwrap_or_else(|| {
        let color = COLORS[fastrand::usize(..COLORS.len())].to_string();
        set(COLOR_KEY, &color);
        color
    })
}

/// The path of the page's address, such as `/` or `/k3PqZ8mWv2LxR7aT`.
pub fn path() -> String {
    window().location().pathname().unwrap_or_default()
}

/// The address of the page's server, such as `https://scenar.cheapmo.ch`.
pub fn origin() -> String {
    window().location().origin().unwrap_or_default()
}

/// Opens another page of the site.
fn fields() -> Option<web_sys::NodeList> {
    window().document()?.query_selector_all("input, textarea").ok()
}

/// Where one is typing: which field of the page, and the selection in it.
pub fn caret() -> Option<(u32, u32, u32)> {
    let el = window().document()?.active_element()?;
    let fields = fields()?;
    let at = (0..fields.length()).find(|&i| fields.item(i).is_some_and(|n| n.is_same_node(Some(&el))))?;
    let (from, to) = match el.dyn_ref::<web_sys::HtmlTextAreaElement>() {
        Some(el) => (el.selection_start(), el.selection_end()),
        None => {
            let el = el.dyn_ref::<web_sys::HtmlInputElement>()?;
            (el.selection_start(), el.selection_end())
        }
    };
    Some((at, from.ok()??, to.ok()??))
}

/// Puts the caret back where [caret] found it.
pub fn put_caret(caret: Option<(u32, u32, u32)>) {
    let Some((at, from, to)) = caret else { return };
    let Some(field) = fields().and_then(|f| f.item(at)) else { return };
    if let Some(el) = field.dyn_ref::<web_sys::HtmlElement>() {
        _ = el.focus();
    }
    if let Some(el) = field.dyn_ref::<web_sys::HtmlTextAreaElement>() {
        _ = el.set_selection_range(from, to);
    } else if let Some(el) = field.dyn_ref::<web_sys::HtmlInputElement>() {
        _ = el.set_selection_range(from, to);
    }
}

/// Gives the page the address `path` without loading it again.
pub fn move_to(path: &str) {
    if let Ok(history) = window().history() {
        _ = history.replace_state_with_url(&JsValue::NULL, "", Some(path));
    }
}

pub fn go(path: &str) {
    let _ = window().location().assign(path);
}

/// Whether the dark theme was chosen, or else is the system's.
/// Whether the drawer `key` was left open in this browser.
pub fn shown(key: &str) -> bool {
    local().and_then(|s| s.get_item(&format!("scenar.{key}")).ok().flatten()).as_deref() == Some("1")
}

pub fn set_shown(key: &str, open: bool) {
    if let Some(s) = local() {
        let _ = s.set_item(&format!("scenar.{key}"), if open { "1" } else { "0" });
    }
}

pub fn dark() -> bool {
    match local().and_then(|s| s.get_item(THEME_KEY).ok().flatten()).as_deref() {
        Some(theme) => theme == "dark",
        None => window().match_media("(prefers-color-scheme: dark)").ok().flatten().is_some_and(|m| m.matches()),
    }
}

pub fn set_dark(dark: bool) {
    if let Some(s) = local() {
        let _ = s.set_item(THEME_KEY, if dark { "dark" } else { "light" });
    }
    if let Some(root) = window().document().and_then(|d| d.document_element()) {
        let _ = root.class_list().toggle_with_force("dark", dark);
    }
}

/// Downloads the table of scenes, `<title>.csv`.
pub fn export_csv(title: &str, csv: &str) -> Result<(), JsValue> {
    download(csv, "text/csv", &format!("{}.csv", file_stem(title)))
}

/// Downloads the story as `<title>.scenar.json`.
pub fn export(story: &Story) -> Result<(), JsValue> {
    download(&story.to_json(), "application/json", &format!("{}.scenar.json", file_stem(&story.title)))
}

/// Downloads the story as a Fountain screenplay, `<title>.fountain`.
pub fn export_fountain(story: &Story) -> Result<(), JsValue> {
    let text = scenar::fountain::to_fountain(story);
    download(&text, "text/plain", &format!("{}.fountain", file_stem(&story.title)))
}

/// Downloads the script for Final Draft, `<title>.fdx`.
pub fn export_fdx(story: &Story) -> Result<(), JsValue> {
    download(&scenar::fdx::to_fdx(story), "application/xml", &format!("{}.fdx", file_stem(&story.title)))
}

/// Downloads the script as a PDF in the standard format, `<title>.pdf`,
/// `subtitle` under the title on its first page; for a `speaker`, their
/// lines highlighted, `<title>-<speaker>.pdf`.
pub fn export_pdf(
    story: &Story,
    subtitle: &str,
    revised: &std::collections::HashSet<u64>,
    speaker: Option<&str>,
) -> Result<(), JsValue> {
    let bytes = js_sys::Uint8Array::from(scenar::pdf::pdf(story, subtitle, revised, speaker).as_slice());
    let name = file_stem(&format!("{} {}", story.title, speaker.unwrap_or_default()));
    save_blob(&js_sys::Array::of1(&bytes).into(), "application/pdf", &format!("{name}.pdf"))
}

/// Has the browser save `text` as the file `name`.
fn download(text: &str, mime: &str, name: &str) -> Result<(), JsValue> {
    save_blob(&blob_parts(text), mime, name)
}

/// Has the browser save the blob made of `parts` as the file `name`.
fn save_blob(parts: &JsValue, mime: &str, name: &str) -> Result<(), JsValue> {
    let options = web_sys::BlobPropertyBag::new();
    options.set_type(mime);
    let blob = web_sys::Blob::new_with_buffer_source_sequence_and_options(parts, &options)?;
    let url = web_sys::Url::create_object_url_with_blob(&blob)?;
    let a: web_sys::HtmlAnchorElement = window().document().expect("a document").create_element("a")?.dyn_into()?;
    a.set_href(&url);
    a.set_download(name);
    a.click();
    web_sys::Url::revoke_object_url(&url)
}

/// The parts of a blob holding `text` alone.
fn blob_parts(text: &str) -> JsValue {
    let array = js_sys::Array::new();
    array.push(&JsValue::from_str(text));
    array.into()
}

/// A title as a file name: its words in lowercase, joined by hyphens.
fn file_stem(title: &str) -> String {
    let stem: Vec<String> =
        title.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
    if stem.is_empty() { "scenario".into() } else { stem.join("-") }
}

/// The name and text of the file picked in `input`.
pub async fn picked_text(input: &web_sys::HtmlInputElement) -> Option<(String, String)> {
    let file = input.files()?.get(0)?;
    let text = wasm_bindgen_futures::JsFuture::from(file.text()).await.ok()?;
    Some((file.name(), text.as_string()?))
}

pub fn confirm(message: &str) -> bool {
    window().confirm_with_message(message).unwrap_or(false)
}

pub fn alert(message: &str) {
    let _ = window().alert_with_message(message);
}

/// The id of the element that shows the block `id` in the script.
pub fn dom_id(id: u64) -> String {
    format!("block-{id}")
}

/// Scrolls the script to the block `id`: to its start, or for a beat to the
/// middle of the view, across pages as well as down.
pub fn reveal(id: u64) {
    let Some(el) = window().document().and_then(|d| d.get_element_by_id(&dom_id(id))) else {
        return;
    };
    let options = web_sys::ScrollIntoViewOptions::new();
    options.set_behavior(web_sys::ScrollBehavior::Smooth);
    let beat = el.class_list().contains("beat");
    options.set_block(if beat {
        web_sys::ScrollLogicalPosition::Center
    } else {
        web_sys::ScrollLogicalPosition::Start
    });
    options.set_inline(web_sys::ScrollLogicalPosition::Nearest);
    el.scroll_into_view_with_scroll_into_view_options(&options);
}

/// The width and height of the window.
pub fn viewport() -> (f64, f64) {
    let w = window();
    let size = |v: Result<JsValue, JsValue>| v.ok().and_then(|v| v.as_f64()).unwrap_or(0.0);
    (size(w.inner_width()), size(w.inner_height()))
}
