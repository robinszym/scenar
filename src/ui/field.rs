//! Text fields bound to a text of the shared story. What the reader types
//! goes to the document as the edit it is, against the text as they saw
//! it; what the others type comes in without moving the reader's caret or
//! selection.

use leptos::prelude::*;
use scenar::shared::{Field, Splice};
use wasm_bindgen::JsCast;

use super::typing::{self, Typing};
use crate::link::{byte_of, unit_of};
use crate::state::State;

/// What a text input and a text area share.
pub(super) trait Editable: JsCast + Clone {
    fn text(&self) -> String;
    fn set_text(&self, text: &str);
    fn selection(&self) -> Option<(u32, u32)>;
    fn select(&self, start: u32, end: u32);
}

macro_rules! editable {
    ($t:ty) => {
        impl Editable for $t {
            fn text(&self) -> String {
                self.value()
            }
            fn set_text(&self, text: &str) {
                self.set_value(text)
            }
            fn selection(&self) -> Option<(u32, u32)> {
                Some((self.selection_start().ok()??, self.selection_end().ok()??))
            }
            fn select(&self, start: u32, end: u32) {
                _ = self.set_selection_range(start, end);
            }
        }
    };
}
editable!(web_sys::HtmlTextAreaElement);
editable!(web_sys::HtmlInputElement);

/// The text `field` stands for, as the story holds it now.
pub fn text_of(st: State, field: Field) -> String {
    st.story.with(|s| match field {
        Field::StoryTitle => s.title.clone(),
        Field::Title(id) => s.find(id).map(|n| n.title.clone()).unwrap_or_default(),
        Field::Text(id) => s.find(id).map(|n| n.text.clone()).unwrap_or_default(),
    })
}

/// Shows `text` in `el`; when the reader is in it, their selection keeps
/// to the same letters.
fn show<E: Editable>(el: &E, text: &str) {
    let old = el.text();
    if old == text {
        return;
    }
    let focused = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.active_element())
        .is_some_and(|a| a.is_same_node(Some(el.unchecked_ref())));
    let selection = el.selection().filter(|_| focused);
    el.set_text(text);
    if let Some((start, end)) = selection {
        let change = Splice::between(&old, text);
        let keep = |unit: u32| unit_of(text, change.map(byte_of(&old, unit)));
        el.select(keep(start), keep(end));
    }
}

/// Binds `el`, once mounted, to `field`: returns what to do on input.
fn bind<E: Editable + 'static>(
    st: State,
    field: Field,
    node: impl Fn() -> Option<E> + Copy + 'static,
) -> impl Fn() + Copy {
    let seen = StoredValue::new(String::new());
    Effect::new(move |_| {
        let text = text_of(st, field);
        if let Some(el) = node() {
            show(&el, &text);
        }
        seen.set_value(text);
    });
    move || {
        let Some(el) = node() else { return };
        let typed = el.text();
        let old = seen.get_value();
        let edit = Splice::between(&old, &typed);
        if !edit.is_empty() {
            seen.set_value(typed);
            st.splice(field, &old, &edit);
        }
    }
}

/// A one-line field for a title.
pub fn line(st: State, field: Field, class: &'static str, label: &'static str) -> impl IntoView {
    let node = NodeRef::<leptos::html::Input>::new();
    let typed = bind(st, field, move || node.get());
    view! { <input class=class aria-label=label node_ref=node prop:readOnly=st.reader on:input=move |_| typed()/> }
}

/// The heading of the scene `id`, finished as it is typed.
pub fn heading(st: State, id: u64) -> impl IntoView {
    let node = NodeRef::<leptos::html::Input>::new();
    let typed = bind(st, Field::Title(id), move || node.get());
    let t = expect_context::<Typing>();
    let refresh = move || {
        if !st.reader {
            typing::refresh_heading(st, t, id);
        }
    };
    view! {
        <input class="title scene-title" aria-label="Titre de la scène" placeholder="INT. LIEU - MOMENT" autocomplete="off"
            node_ref=node prop:readOnly=st.reader
            on:input=move |_| { typed(); refresh(); }
            on:focus=move |_| refresh()
            on:blur=move |ev| if !typing::still(&ev) { t.leave() }
            on:keydown=move |ev| typing::on_heading_key(st, t, id, &ev)/>
        {typing::menu(st, t, Field::Title(id), String::new)}
    }
}

/// The text area of a beat.
pub fn area(st: State, id: u64) -> impl IntoView {
    let node = NodeRef::<leptos::html::Textarea>::new();
    let typed = bind(st, Field::Text(id), move || node.get());
    let t = expect_context::<Typing>();
    let refresh = move || {
        if !st.reader {
            typing::refresh(st, t, id);
        }
    };
    view! {
        <textarea
            rows="1"
            aria-label="Texte du beat"
            placeholder=move || match (st.reader, t.naming(id)) {
                (true, _) => "",
                (_, true) => "Qui parle ?",
                _ => "Écris, ou Entrée pour choisir",
            }
            data-beat=id.to_string()
            prop:readOnly=st.reader
            node_ref=node
            on:input=move |_| { typed(); refresh(); }
            on:focus=move |_| refresh()
            on:blur=move |ev| if !typing::still(&ev) { t.leave() }
            on:keyup=move |ev| if typing::moved(t, &ev) { refresh() }
            on:keydown=move |ev| {
                typing::on_key(st, t, id, &ev);
                let back = ev.key() == "Backspace";
                if (back || ev.key() == "Delete") && !st.reader && node.get().is_some_and(|el| el.value().is_empty()) {
                    ev.prevent_default();
                    drop_empty(st, id, back);
                }
            }
            on:click=move |_| {
                refresh();
                if let Some(el) = node.get()
                    && let Some((start, end)) = el.selection()
                    && start == end
                {
                    st.pick_word(id, byte_of(&el.value(), start));
                }
            }
        ></textarea>
    }
}

/// Removes the empty beat `id`, then puts the caret at the end of the beat
/// before it (`back`) or at the start of the one after.
fn drop_empty(st: State, id: u64, back: bool) {
    let next = st.beats.with_untracked(|b| {
        let i = b.iter().position(|&x| x == id)?;
        if back { i.checked_sub(1).and_then(|j| b.get(j)) } else { b.get(i + 1) }.copied()
    });
    st.edit(|s| {
        s.remove(id);
    });
    let Some(next) = next else { return };
    st.select(next);
    if let Some(el) = super::tools::area(next) {
        _ = el.focus();
        let at = if back { el.value().encode_utf16().count() as u32 } else { 0 };
        _ = el.set_selection_range(at, at);
    }
}
