//! The keyboard in the script: Enter and Tab as screenwriting tools have
//! them (see [`scenar::typing`]), what could finish the line offered under
//! it, and in the footer, what the two keys do where one is: whoever comes
//! for the first time reads it there, whoever knows never needs to look.

use leptos::prelude::*;
use scenar::fountain;
use scenar::model::Level;
use scenar::shared::Field;
use scenar::typing::{self, Press};
use wasm_bindgen::JsCast;

use super::tools::{area, document, title_input, type_over};
use crate::link::{byte_of, unit_of};
use crate::state::State;

/// The kinds of line Enter offers on an empty one, each with what it is for.
const KINDS: [(&str, &str); 4] = [
    ("Action", "ce qu'on voit"),
    ("Personnage", "qui parle"),
    ("Transition", "COUPE SUR :"),
    ("Scène", "INT. ou EXT."),
];

/// At most this many are offered: one types a letter more rather than read on.
const MOST: usize = 7;

#[derive(Clone, PartialEq)]
struct Menu {
    field: Field,
    /// The byte its line starts at.
    at: usize,
    /// Whether it offers [`KINDS`], not ways to finish the line.
    kinds: bool,
    options: Vec<String>,
    on: usize,
}

/// What the keyboard is at: one for the page, as there is one caret.
#[derive(Clone, Copy)]
pub struct Typing {
    menu: RwSignal<Option<Menu>>,
    /// The line made a name before it reads as one: its beat, the byte it starts at.
    cue: RwSignal<Option<(u64, usize)>>,
    hint: RwSignal<Option<[&'static str; 3]>>,
}

impl Typing {
    pub fn new() -> Typing {
        Typing { menu: RwSignal::new(None), cue: RwSignal::new(None), hint: RwSignal::new(None) }
    }

    /// The caret left the field.
    pub fn leave(&self) {
        self.menu.set(None);
        self.cue.set(None);
        self.hint.set(None);
    }

    /// Whether a name is awaited in the beat `id`.
    pub fn naming(&self, id: u64) -> bool {
        self.cue.with(|c| c.is_some_and(|c| c.0 == id))
    }

    fn open(&self, field: Field) -> Option<Menu> {
        self.menu.get_untracked().filter(|m| m.field == field)
    }

    fn offer(&self, field: Field, at: usize, mut options: Vec<String>) {
        options.truncate(MOST);
        self.menu.set((!options.is_empty()).then_some(Menu { field, at, kinds: false, options, on: 0 }));
    }
}

/// The text of `el` and the byte its caret is at; `None` with a selection.
fn caret(el: &web_sys::HtmlTextAreaElement) -> Option<(String, usize)> {
    let (start, end) = (el.selection_start().ok()??, el.selection_end().ok()??);
    let text = el.value();
    let at = byte_of(&text, start);
    (start == end).then_some((text, at))
}

/// The headings of the other scenes, the nearest above first.
fn headings(st: State, scene: Option<u64>) -> Vec<String> {
    let scenes: Vec<u64> =
        st.live.with_untracked(|l| l.iter().filter(|n| n.level == Level::Scene).map(|n| n.id).collect());
    let here = scenes.iter().position(|&s| Some(s) == scene).unwrap_or(scenes.len());
    let title = |id: &u64| st.story.with_untracked(|s| s.find(*id).map(|n| n.title.clone()));
    let after = scenes.get(here + 1..).unwrap_or_default();
    scenes[..here].iter().rev().chain(after).filter_map(title).collect()
}

/// Who may speak at `start` of the beat `id`, the likeliest first.
fn speakers(st: State, id: u64, before: &str) -> Vec<String> {
    let scene = st.story.with_untracked(|s| s.parent(id));
    let (mut said, mut cast) = (Vec::new(), Vec::new());
    let mut here = true;
    st.live.with_untracked(|l| {
        for n in l.iter().filter(|n| n.level == Level::Beat) {
            let names = st.story.with_untracked(|s| s.find(n.id).map(|b| fountain::characters(&b.text)));
            if n.id == id {
                said.extend(fountain::characters(before));
                here = false;
            } else if here && n.parent == scene {
                said.extend(names.iter().flatten().cloned());
            }
            cast.extend(names.unwrap_or_default());
        }
    });
    typing::next_speakers(&said, &cast)
}

/// Reads again what the line is and what could finish it.
pub fn refresh(st: State, t: Typing, id: u64) {
    let Some((text, at)) = area(id).as_ref().and_then(caret) else { return t.leave() };
    let line = typing::line(&text, at);
    let cue = t.cue.get_untracked() == Some((id, line.start));
    if !cue {
        t.cue.set(None);
    }
    let hint = typing::hint(&text, at, cue);
    t.hint.set(hint);
    let first = matches!(hint, Some(["Personnage" | "En-tête" | "Action", ..]))
        && (line.start == 0 || text[..line.start].ends_with("\n\n"));
    let options = if first {
        let scene = st.story.with_untracked(|s| s.parent(id));
        typing::offers(&text[line.clone()], cue, &speakers(st, id, &text[..line.start]), &headings(st, scene))
    } else {
        Vec::new()
    };
    t.offer(Field::Text(id), line.start, options);
}

/// The same in the heading of the scene `id`.
pub fn refresh_heading(st: State, t: Typing, id: u64) {
    let Some(el) = title_input(id) else { return };
    t.hint.set(Some(["En-tête : INT. ou EXT. LIEU - MOMENT", "écrire la scène", ""]));
    t.offer(Field::Title(id), 0, typing::heading_offers(&el.value(), &headings(st, Some(id))));
}

/// A key the menu takes, if it is open on `field`: whether it did.
fn in_menu(st: State, t: Typing, field: Field, ev: &web_sys::KeyboardEvent) -> bool {
    let Some(menu) = t.open(field) else { return false };
    let n = menu.options.len();
    let step = |by: usize| t.menu.update(|m| m.iter_mut().for_each(|m| m.on = (m.on + by) % n));
    match ev.key().as_str() {
        "ArrowDown" => step(1),
        "ArrowUp" => step(n - 1),
        "Escape" => {
            // The panel stays: this Escape was for the menu.
            ev.stop_propagation();
            t.menu.set(None);
        }
        "Enter" | "Tab" => choose(st, t, menu.on),
        _ => return false,
    }
    ev.prevent_default();
    true
}

/// Whether the key is one of ours to look at: alone, and not part of an
/// accent or a word being composed.
fn plain(st: State, ev: &web_sys::KeyboardEvent) -> bool {
    !(st.reader || ev.is_composing() || ev.shift_key() || ev.ctrl_key() || ev.meta_key() || ev.alt_key())
}

/// A key pressed in the beat `id`.
pub fn on_key(st: State, t: Typing, id: u64, ev: &web_sys::KeyboardEvent) {
    if !plain(st, ev) || in_menu(st, t, Field::Text(id), ev) {
        return;
    }
    let does = match ev.key().as_str() {
        "Enter" => typing::enter,
        "Tab" => typing::tab,
        _ => return,
    };
    let Some((text, at)) = area(id).as_ref().and_then(caret) else { return };
    let cue = t.cue.get_untracked() == Some((id, typing::line(&text, at).start));
    if let Some(press) = does(&text, at, cue) {
        ev.prevent_default();
        run(st, t, id, &text, at, press);
    }
}

/// A key pressed in the heading of the scene `id`: Enter goes on to its text.
pub fn on_heading_key(st: State, t: Typing, id: u64, ev: &web_sys::KeyboardEvent) {
    if !plain(st, ev) || in_menu(st, t, Field::Title(id), ev) || ev.key() != "Enter" {
        return;
    }
    ev.prevent_default();
    let first = st.live.with_untracked(|l| l.iter().find(|n| n.parent == Some(id)).map(|n| n.id));
    if let Some(beat) = first.or_else(|| st.edit(|s| s.add(Some(id), None))) {
        write_in(st, t, beat, false);
    }
}

/// Puts the caret at the start of the beat `id` as soon as the page has
/// it: within the key press, so that no letter typed after it is lost.
pub(super) fn write_in(st: State, t: Typing, id: u64, cue: bool) {
    when_there(
        move || area(id),
        move |el| {
            _ = el.focus();
            _ = el.set_selection_range(0, 0);
            t.cue.set(cue.then_some((id, 0)));
            refresh(st, t, id);
        },
    );
}

fn when_there<E: 'static>(find: impl Fn() -> Option<E> + 'static, then: impl FnOnce(E) + 'static) {
    leptos::task::spawn_local(async move {
        for _ in 0..50 {
            if let Some(el) = find() {
                return then(el);
            }
            leptos::task::tick().await;
        }
    });
}

fn run(st: State, t: Typing, id: u64, text: &str, at: usize, press: Press) {
    let line = typing::line(text, at);
    let make_cue = move |start: usize, on: bool| {
        t.cue.set(on.then_some((id, start)));
        refresh(st, t, id);
    };
    match press {
        Press::Type { over, text: typed, back } => {
            if let Some(el) = area(id) {
                type_over(&el, unit_of(text, over.start)..unit_of(text, over.end), &typed, 0, back);
            }
        }
        // A beat that holds one paragraph gives the next its own; one that
        // holds several, as a scene written in one go, keeps them together.
        Press::Next { cue } if text[line.end..].trim().is_empty() && !text.trim().contains("\n\n") => {
            let new = st.edit(|s| s.add(s.parent(id), Some(id)));
            if let Some(new) = new {
                write_in(st, t, new, cue);
            }
        }
        Press::Next { cue } => {
            if let Some(el) = area(id) {
                let end = unit_of(text, line.end);
                type_over(&el, end..end, "\n\n", 0, 0);
                make_cue(line.end + 2, cue);
            }
        }
        Press::Cue(on) => make_cue(line.start, on),
        Press::Choose => {
            let options = KINDS.map(|k| k.0.to_string()).into();
            t.menu.set(Some(Menu { field: Field::Text(id), at: line.start, kinds: true, options, on: 0 }));
        }
        Press::Scene(heading) => {
            if let Some(first) = st.edit(|s| s.scene_from(id, heading)) {
                write_in(st, t, first, false);
            }
        }
    }
}

/// Takes the option `i` of the menu open.
fn choose(st: State, t: Typing, i: usize) {
    let Some(menu) = t.menu.get_untracked() else { return };
    t.menu.set(None);
    let option = &menu.options[i];
    let id = match menu.field {
        Field::Text(id) => id,
        Field::Title(id) => {
            if let Some(el) = title_input(id) {
                type_over(&el, 0..unit_of(&el.value(), usize::MAX), option, 0, 0);
            }
            return;
        }
        Field::StoryTitle => return,
    };
    let Some(el) = area(id) else { return };
    let Some((text, at)) = caret(&el) else { return };
    let line = typing::line(&text, at);
    let over = unit_of(&text, line.start)..unit_of(&text, line.end);
    match (menu.kinds, i) {
        (true, 0) => run(st, t, id, &text, at, Press::Cue(false)),
        (true, 1) => run(st, t, id, &text, at, Press::Cue(true)),
        (true, 2) => type_over(&el, over, KINDS[2].1, 0, 0),
        (true, _) => {
            let Some(first) = st.edit(|s| s.scene_from(id, line)) else { return };
            let Some(scene) = st.story.with_untracked(|s| s.parent(first)) else { return };
            when_there(move || title_input(scene), |el| _ = el.focus());
        }
        (false, _) => {
            type_over(&el, over, option, 0, 0);
            // A name is whole: on to what they say.
            if let Some((text, at)) = caret(&el)
                && typing::hint(&text, at, false).is_some_and(|h| h[0] == "Personnage")
                && let Some(press) = typing::enter(&text, at, false)
            {
                run(st, t, id, &text, at, press);
            }
        }
    }
}

/// The menu, where it is open on `field`: `text` is what stands above its
/// line in a beat, laid unseen so that the list falls under the line.
pub fn menu(st: State, t: Typing, field: Field, text: impl Fn() -> String + Copy + Send + 'static) -> impl IntoView {
    let shown = Memo::new(move |_| t.menu.with(|m| m.as_ref().filter(|m| m.field == field).cloned()));
    let list = NodeRef::<leptos::html::Span>::new();
    Effect::new(move |_| {
        if let Some(el) = list.get() {
            let options = web_sys::ScrollIntoViewOptions::new();
            options.set_block(web_sys::ScrollLogicalPosition::Nearest);
            el.scroll_into_view_with_scroll_into_view_options(&options);
        }
    });
    move || {
        let m = shown.get()?;
        let above = text().get(..m.at).unwrap_or_default().to_string();
        let options = m.options.into_iter().enumerate().map(|(i, option)| {
            let about = m.kinds.then(|| KINDS[i].1);
            view! {
                <span class="offer" class:on=i == m.on role="option" aria-selected=(i == m.on).to_string()
                    on:mousedown=|ev| ev.prevent_default()
                    on:click=move |ev| { ev.stop_propagation(); choose(st, t, i); }>
                    {option}
                    {about.map(|a| view! { <span class="mute">{a}</span> })}
                </span>
            }
        });
        Some(view! {
            <div class="mirror offering">
                {above}<span class="offers" role="listbox" aria-label="Propositions" node_ref=list>{options.collect_view()}</span>
            </div>
        })
    }
}

/// What the line is and what Enter and Tab do there, for the footer.
pub fn keys(t: Typing) -> impl IntoView {
    let key = |name: &'static str, does: &'static str| {
        (!does.is_empty()).then(|| view! { <span class="key"><kbd>{name}</kbd>" : "{does}</span> })
    };
    move || {
        let [what, enter, tab] = t.hint.get()?;
        let choosing = t.menu.with(Option::is_some);
        Some(view! {
            <span class="keys" aria-live="polite">
                <b>{what}</b>
                {if choosing { key("Entrée", "valider") } else { key("Entrée", enter) }}
                {if choosing { key("Échap", "ignorer") } else { key("Tab", tab) }}
            </span>
        })
    }
}

/// Whether the key let go moved the caret, which changes the line.
pub fn moved(t: Typing, ev: &web_sys::KeyboardEvent) -> bool {
    match ev.key().as_str() {
        "ArrowLeft" | "ArrowRight" | "Home" | "End" => true,
        "ArrowUp" | "ArrowDown" => t.menu.with_untracked(Option::is_none),
        _ => false,
    }
}

/// Whether the focus is still in the beat or heading left: the window lost it.
pub fn still(ev: &web_sys::FocusEvent) -> bool {
    let left = ev.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok());
    left.is_some() && document().active_element() == left
}
