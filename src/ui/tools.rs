//! The writing tools, tabs of the panel: the screenplay elements to insert,
//! each on Final Draft's shortcut (⌘1 to ⌘6, with ⌥ since the browser keeps
//! ⌘1–9 for its tabs; Ctrl+Shift off a Mac, where Ctrl+Alt is AltGr and
//! types `@`), the comment on the passage selected, the characters who
//! speak, the length of the story, and the Fountain export.

use std::time::Duration;

use leptos::prelude::*;
use scenar::fountain::{self, LINES_PER_PAGE};
use scenar::model::Level;
use wasm_bindgen::JsCast;

use super::field::Editable;
use super::typing::Typing;
use crate::state::{Over, State};
use crate::storage;

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Scene,
    Action,
    Character,
    Parenthetical,
    Dialogue,
    Transition,
    Comment,
    Export,
}

const INSERT: [Tool; 6] =
    [Tool::Scene, Tool::Action, Tool::Character, Tool::Parenthetical, Tool::Dialogue, Tool::Transition];
const ALL: [Tool; 8] = [
    Tool::Scene,
    Tool::Action,
    Tool::Character,
    Tool::Parenthetical,
    Tool::Dialogue,
    Tool::Transition,
    Tool::Comment,
    Tool::Export,
];

impl Tool {
    fn label(self) -> &'static str {
        match self {
            Tool::Scene => "En-tête de scène",
            Tool::Action => "Action",
            Tool::Character => "Personnage",
            Tool::Parenthetical => "Didascalie",
            Tool::Dialogue => "Réplique",
            Tool::Transition => "Transition",
            Tool::Comment => "Commenter",
            Tool::Export => "Exporter en .fountain",
        }
    }

    /// The key, as `KeyboardEvent.code` names it and as it is shown.
    fn key(self) -> (&'static str, &'static str) {
        match self {
            Tool::Scene => ("Digit1", "1"),
            Tool::Action => ("Digit2", "2"),
            Tool::Character => ("Digit3", "3"),
            Tool::Parenthetical => ("Digit4", "4"),
            Tool::Dialogue => ("Digit5", "5"),
            Tool::Transition => ("Digit6", "6"),
            // Google Docs' shortcut.
            Tool::Comment => ("KeyM", "M"),
            Tool::Export => ("KeyE", "E"),
        }
    }

    fn shortcut(self) -> String {
        let key = self.key().1;
        if is_mac() { format!("⌘⌥{key}") } else { format!("Ctrl+Shift+{key}") }
    }
}

/// The shortcut of the comment tool, as shown.
pub(super) fn comment_shortcut() -> String {
    Tool::Comment.shortcut()
}

fn is_mac() -> bool {
    web_sys::window().and_then(|w| w.navigator().platform().ok()).is_some_and(|p| p.contains("Mac"))
}

/// Runs the tool a key press asks for, if any.
pub fn on_key(st: State, t: Typing, ev: &web_sys::KeyboardEvent) {
    let held = if is_mac() {
        ev.meta_key() && ev.alt_key() && !ev.ctrl_key()
    } else {
        ev.ctrl_key() && ev.shift_key() && !ev.alt_key()
    };
    if !held {
        return;
    }
    let code = ev.code();
    if let Some(&tool) = ALL.iter().find(|t| t.key().0 == code) {
        ev.prevent_default();
        run(st, t, tool);
    }
}

fn run(st: State, t: Typing, tool: Tool) {
    // What is inserted is typed in the script: the panel, when it opened
    // over it, steps aside.
    if INSERT.contains(&tool) {
        st.close_popup();
    }
    match tool {
        Tool::Scene => new_scene(st),
        Tool::Action | Tool::Character => {
            if let Some(id) = empty_beat(st) {
                super::typing::write_in(st, t, id, tool == Tool::Character);
            }
        }
        Tool::Transition => new_beat(st, "COUPE SUR :", 11),
        Tool::Parenthetical => in_beat(st, "\n()", 1),
        Tool::Dialogue => in_beat(st, "\n", 0),
        Tool::Comment => super::comments::start(st, false),
        Tool::Export => {
            if st.story.with_untracked(storage::export_fountain).is_err() {
                storage::alert("L'export a échoué.");
            }
        }
    }
}

/// The block of `level` the reader is in: the selection or what holds it.
pub(super) fn current(st: State, level: Level) -> Option<u64> {
    let path = st.path.get_untracked();
    st.live.with_untracked(|l| path.into_iter().find(|&id| l.iter().any(|n| n.id == id && n.level == level)))
}

pub(super) fn document() -> web_sys::Document {
    web_sys::window().and_then(|w| w.document()).expect("a document")
}

pub(super) fn area(id: u64) -> Option<web_sys::HtmlTextAreaElement> {
    document().query_selector(&format!("textarea[data-beat=\"{id}\"]")).ok()??.dyn_into().ok()
}

/// The heading of the scene `id`.
pub(super) fn title_input(id: u64) -> Option<web_sys::HtmlInputElement> {
    let title = document().query_selector(&format!("#{} input.scene-title", storage::dom_id(id)));
    title.ok()??.dyn_into().ok()
}

/// Types `text` where the caret of `el` is, as the reader would, so that the
/// shared story gets the edit and undo takes it back; then selects its last
/// `selected` UTF-16 units, or with `selected` 0 leaves the caret `back`
/// units before its end.
fn type_in(el: &impl Editable, text: &str, selected: u32, back: u32) {
    _ = el.unchecked_ref::<web_sys::HtmlElement>().focus();
    if let Ok(doc) = document().dyn_into::<web_sys::HtmlDocument>() {
        _ = doc.exec_command_with_show_ui_and_value("insertText", false, text);
    }
    let end = el.selection().map_or(0, |s| s.1);
    el.select(end - selected - back, end - back);
}

/// The same over the UTF-16 units `over`.
pub(super) fn type_over(el: &impl Editable, over: std::ops::Range<u32>, text: &str, selected: u32, back: u32) {
    el.select(over.start, over.end);
    type_in(el, text, selected, back);
}

/// A new scene after the one the reader is in, its heading ready to type.
fn new_scene(st: State) {
    let (act, scene) = (current(st, Level::Act), current(st, Level::Scene));
    let Some(id) = st.edit(|s| s.add(act, scene)) else { return };
    st.reveal(id);
    set_timeout(
        move || {
            if let Some(input) = title_input(id) {
                _ = input.focus();
                input.select();
            }
        },
        Duration::from_millis(60),
    );
}

/// The beat the reader is in if nothing is written there, else a new one after it.
fn empty_beat(st: State) -> Option<u64> {
    let (scene, beat) = (current(st, Level::Scene)?, current(st, Level::Beat));
    let blank = |id: &u64| st.story.with_untracked(|s| s.find(*id).is_some_and(|n| n.text.trim().is_empty()));
    beat.filter(blank).or_else(|| st.edit(|s| s.add(Some(scene), beat)))
}

/// A new beat after the one the reader is in, holding `text` with its last
/// `selected` characters selected, to type over.
fn new_beat(st: State, text: &'static str, selected: u32) {
    let Some(id) = empty_beat(st) else { return };
    st.reveal(id);
    set_timeout(
        move || {
            if let Some(el) = area(id) {
                _ = el.focus();
                type_in(&el, text, selected, 0);
            }
        },
        Duration::from_millis(60),
    );
}

/// Types `text` at the end of the line the caret is on, in the beat the
/// reader is in, stepping back `back` characters after it.
fn in_beat(st: State, text: &str, back: u32) {
    let Some(el) = current(st, Level::Beat).and_then(area) else { return };
    let units: Vec<u16> = el.value().encode_utf16().collect();
    let from = el.selection_end().ok().flatten().unwrap_or(units.len() as u32) as usize;
    let eol =
        units[from.min(units.len())..].iter().position(|&u| u == u16::from(b'\n')).map_or(units.len(), |i| from + i);
    _ = el.focus();
    _ = el.set_selection_range(eol as u32, eol as u32);
    type_in(&el, text, 0, back);
}

/// A new beat in which `name` speaks, the caret on its first line of dialogue.
fn speak(st: State, name: String) {
    st.close_popup();
    let Some(id) = empty_beat(st) else { return };
    st.reveal(id);
    set_timeout(
        move || {
            if let Some(el) = area(id) {
                type_in(&el, &format!("{name}\n"), 0, 0);
            }
        },
        Duration::from_millis(60),
    );
}

/// Screen time for `lines` of page, a page a minute: `2 min 05`.
fn duration(lines: usize) -> String {
    let seconds = lines * 60 / LINES_PER_PAGE;
    format!("{} min {:02}", seconds / 60, seconds % 60)
}

/// A button running `tool`, its shortcut beside it. It keeps the focus where
/// it is, so that what it inserts goes where the caret stands.
fn tool_button(st: State, t: Typing, tool: Tool) -> impl IntoView {
    view! {
        <button class="tool" on:mousedown=|ev| ev.prevent_default() on:click=move |_| run(st, t, tool)>
            <span>{tool.label()}</span>
            <kbd>{tool.shortcut()}</kbd>
        </button>
    }
}

#[component]
pub fn Insert() -> impl IntoView {
    let (st, t) = (expect_context::<State>(), expect_context::<Typing>());
    view! {
        {INSERT.map(|tool| tool_button(st, t, tool)).collect_view()}
        {tool_button(st, t, Tool::Comment)}
        <p class="hint">
            "En écrivant, "<kbd>"Entrée"</kbd>" passe à la suite et "<kbd>"Tab"</kbd>
            " donne la parole. Taper « int. » ou « ext. » ouvre une scène. "<kbd>"Maj+Entrée"</kbd>" va seulement à la ligne."
        </p>
    }
}

/// Who speaks, the most talkative first; a click highlights their lines in
/// the script, and `+` gives them the next one.
#[component]
pub fn Cast() -> impl IntoView {
    let st = expect_context::<State>();
    let cast = Memo::new(move |_| {
        st.story.with(|s| {
            st.live.with(|l| {
                let mut out: Vec<(String, usize, Vec<u64>)> = Vec::new();
                for n in l.iter().filter(|n| n.level == Level::Beat) {
                    let names = s.find(n.id).map(|b| fountain::characters(&b.text)).unwrap_or_default();
                    let scene = n.parent.unwrap_or_default();
                    for name in names {
                        match out.iter_mut().find(|c| c.0 == name) {
                            Some(c) => {
                                c.1 += 1;
                                if !c.2.contains(&scene) {
                                    c.2.push(scene);
                                }
                            }
                            None => out.push((name, 1, vec![scene])),
                        }
                    }
                }
                out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                out.into_iter().map(|(name, lines, scenes)| (name, lines, scenes.len())).collect::<Vec<_>>()
            })
        })
    });
    move || {
        let cast = cast.get();
        if cast.is_empty() {
            return view! { <p class="empty">"Personne ne parle encore."</p> }.into_any();
        }
        let table = view! {
            <div class="actions">
                <button class="btn" title="Qui est dans chaque scène" on:click=move |_| { st.uncover(); st.over.set(Some(Over::Table)); }>
                    "Tableau par scène"
                </button>
            </div>
        };
        let rows = cast
            .into_iter()
            .map(|(name, lines, scenes)| {
                let (who, next) = (name.clone(), name.clone());
                let on = {
                    let name = name.clone();
                    move || st.speaker.with(|s| s.as_ref() == Some(&name))
                };
                let follow = move |_| {
                    st.speaker.update(|s| *s = if s.as_ref() == Some(&who) { None } else { Some(who.clone()) })
                };
                let plural = |n: usize| if n > 1 { "s" } else { "" };
                view! {
                    <div class="speaker" class:on=on>
                        <button class="tool" title="Surligner ses répliques" on:click=follow>
                            <span class="name">{name}</span>
                            <span class="mute">
                                {format!("{lines} réplique{} · {scenes} scène{}", plural(lines), plural(scenes))}
                            </span>
                        </button>
                        {(!st.reader).then(|| view! {
                            <button class="at" title="Lui donner la réplique" aria-label="Lui donner la réplique"
                                on:mousedown=|ev| ev.prevent_default()
                                on:click=move |_| speak(st, next.clone())>"+"</button>
                        })}
                    </div>
                }
            })
            .collect_view();
        view! { {table} {rows} }.into_any()
    }
}

/// The length of the story, of each act and each scene, a page a minute.
#[component]
pub fn Length() -> impl IntoView {
    let st = expect_context::<State>();
    // (level, label, title, page lines) of each act and scene, and the
    // dialogue lines of the whole.
    let length = Memo::new(move |_| {
        st.story.with(|s| {
            st.live.with(|l| {
                let mut rows: Vec<(Level, String, String, usize)> = Vec::new();
                let mut dialogue = 0;
                // The rows of the act and the scene being walked through.
                let (mut act, mut scene) = (None, None);
                for n in l {
                    let node = s.find(n.id);
                    let lines = match n.level {
                        Level::Act => 0,
                        // The heading and the blank line after it.
                        Level::Scene => 2,
                        Level::Beat => {
                            let (all, talk) = node.map_or((0, 0), |b| fountain::lines(&b.text));
                            dialogue += talk;
                            all
                        }
                    };
                    match n.level {
                        Level::Act => act = Some(rows.len()),
                        Level::Scene => scene = Some(rows.len()),
                        Level::Beat => {}
                    }
                    if n.level != Level::Beat {
                        let title = node.map(|b| b.title.clone()).unwrap_or_default();
                        rows.push((n.level, n.label.clone(), title, 0));
                    }
                    // A scene's lines count in its row and its act's, a beat's
                    // in its scene's and its act's.
                    if n.level != Level::Act {
                        for i in [scene, act].into_iter().flatten() {
                            rows[i].3 += lines;
                        }
                    }
                }
                (rows, dialogue)
            })
        })
    });
    let summary = move || {
        length.with(|(rows, dialogue)| {
            let total: usize = rows.iter().filter(|r| r.0 == Level::Act).map(|r| r.3).sum();
            let pages = total as f64 / LINES_PER_PAGE as f64;
            let talk = (dialogue * 100).checked_div(total).unwrap_or(0);
            view! {
                <p class="total"><b>{format!("{pages:.1} pages")}</b>{format!(" ≈ {}", duration(total))}</p>
                <p class="mute">{format!("Dialogue {talk} % · action {} %", 100 - talk)}</p>
            }
        })
    };
    let rows = move || {
        length.with(|(rows, _)| {
            rows.iter()
                .map(|(level, label, title, lines)| {
                    let class = if *level == Level::Act { "len act" } else { "len" };
                    view! {
                        <li class=class>
                            <span class="mute">{label.clone()}</span>
                            <span class="name">{title.clone()}</span>
                            <span class="mute">{duration(*lines)}</span>
                        </li>
                    }
                })
                .collect_view()
        })
    };
    view! {
        {summary}
        <div class="actions">
            <button class="btn" title="À voix haute, depuis la scène où tu es" on:click=move |_| super::aloud::read(st, None)>
                "Écouter la scène et la suite"
            </button>
        </div>
        <ul class="lengths">{rows}</ul>
    }
}
