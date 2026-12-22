//! Finding words in the script and replacing them, a character's name
//! first of all; what a replacement did can be undone.

use leptos::prelude::*;
use scenar::model::Level;

use crate::state::State;
use crate::storage;

/// The passages listed at most.
const MOST: usize = 100;

#[component]
pub fn Find() -> impl IntoView {
    let st = expect_context::<State>();
    let with = RwSignal::new(String::new());
    let hits = Memo::new(move |_| {
        let (words, whole) = st.find.get();
        st.story.with(|s| s.find_all(&words, whole))
    });
    let count = move || hits.with(Vec::len);
    let replace = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let ((words, whole), with) = (st.find.get_untracked(), with.get_untracked());
        let n = hits.with_untracked(Vec::len);
        let cut = with.is_empty() && !storage::confirm(&format!("Effacer « {words} » aux {n} endroits ?"));
        if n > 0 && !cut {
            st.rewrite(format!("« {words} » → « {with} »"), |s| s.replace_all(&words, &with, whole));
        }
    };
    let rows = move || {
        hits.with(|hits| {
            hits.iter()
                .take(MOST)
                .filter_map(|(id, r)| {
                    let id = *id;
                    let n = st.live_node(id)?;
                    let text = st.story.with_untracked(|s| {
                        s.find(id).map(|b| if n.level == Level::Beat { b.text.clone() } else { b.title.clone() })
                    })?;
                    let around = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
                    let before: String = text.get(..r.start)?.chars().rev().take(24).collect();
                    let before: String = before.chars().rev().collect();
                    let after: String = text.get(r.end..)?.chars().take(40).collect();
                    let gap = |yes: bool| if yes { " " } else { "" };
                    Some(view! {
                        <button class="hit" on:click=move |_| st.reveal(id)>
                            <span class="mute">{n.label}</span>
                            <span>
                                {around(&before)}{gap(before.ends_with(char::is_whitespace))}
                                <b>{text.get(r.clone())?.to_string()}</b>
                                {gap(after.starts_with(char::is_whitespace))}{around(&after)}
                            </span>
                        </button>
                    })
                })
                .collect_view()
        })
    };
    view! {
        {undo(st)}
        <form class="find" on:submit=replace>
            <input class="line" aria-label="Chercher" placeholder="Chercher" autocomplete="off"
                prop:value=move || st.find.get().0
                on:input=move |ev| st.find.update(|f| f.0 = event_target_value(&ev))/>
            <label class="option">
                <input type="checkbox" prop:checked=move || st.find.get().1
                    on:change=move |ev| st.find.update(|f| f.1 = event_target_checked(&ev))/>
                " Mot entier"
            </label>
            {move || (!st.reader && count() > 0).then(|| view! {
                <input class="line" aria-label="Remplacer par" placeholder="Remplacer par" autocomplete="off"
                    prop:value=with on:input=move |ev| with.set(event_target_value(&ev))/>
                <button class="btn">{move || match count() {
                    1 => "Remplacer".to_string(),
                    n => format!("Remplacer les {n}"),
                }}</button>
            })}
        </form>
        {move || (!st.find.with(|f| f.0.trim().is_empty())).then(|| view! {
            <p class="mute">{match count() {
                0 => "Introuvable.".to_string(),
                1 => "1 passage".into(),
                n if n > MOST => format!("{n} passages, les {MOST} premiers ici"),
                n => format!("{n} passages"),
            }}</p>
        })}
        {rows}
    }
}

/// What the last replacement did, and the way back.
pub fn undo(st: State) -> impl IntoView {
    move || {
        st.rewritten.with(|r| r.as_ref().map(|(what, done)| (what.clone(), done.len()))).map(|(what, n)| {
            view! {
                <p class="undo" role="status">
                    <span>{what}<span class="mute">{format!(" · {n} texte{}", if n > 1 { "s" } else { "" })}</span></span>
                    <button class="btn" on:click=move |_| st.put_back()>"Annuler"</button>
                </p>
            }
        })
    }
}

/// Renames the character `name`, everywhere they are named.
pub fn rename(st: State, name: String) -> impl IntoView {
    let was = name.clone();
    let change = move |ev: leptos::ev::Event| {
        let new = event_target_value(&ev).trim().to_uppercase();
        if new.is_empty() || new == was {
            return;
        }
        let taken = st.story.with_untracked(|s| scenar::grid::grid(s).columns.contains(&new));
        if taken && !storage::confirm(&format!("{new} parle déjà. Donner aussi à {new} tout ce que dit {was} ?")) {
            return;
        }
        st.rewrite(format!("{was} → {new}"), |s| s.rename(&was, &title_case(&new)));
        st.speaker.set(Some(new));
    };
    view! {
        <label class="field">
            <span class="mute">"Renommer partout"</span>
            <input class="line" autocomplete="off" prop:value=name on:change=change/>
        </label>
    }
}

/// `JEAN-MARC` as an action line has it: `Jean-Marc`.
fn title_case(name: &str) -> String {
    let mut start = true;
    let letter = |c: char| {
        let out: Vec<char> = if std::mem::take(&mut start) { vec![c] } else { c.to_lowercase().collect() };
        start = !c.is_alphanumeric();
        out
    };
    name.chars().flat_map(letter).collect()
}
