//! The frieze: a thread across the page, act names over a thin line of
//! scenes, each scene as long as the text of its beats. The scene you are
//! in is red.

use std::collections::HashMap;

use leptos::prelude::*;
use scenar::model::Level;

use crate::state::State;

/// The width, in characters of text, below which no beat goes, so that a
/// short or empty one stays in sight and in reach.
const LEAST_WEIGHT: f64 = 60.0;

/// A block of the band, with what it holds.
#[derive(Clone, PartialEq)]
struct Block {
    id: u64,
    level: Level,
    label: String,
    inner: Vec<Block>,
}

#[component]
pub fn Frieze() -> impl IntoView {
    let st = expect_context::<State>();
    let band = Memo::new(move |_| {
        st.live.with(|l| {
            fn below(l: &[scenar::model::Live], parent: Option<u64>) -> Vec<Block> {
                l.iter()
                    .filter(|n| n.parent == parent)
                    .map(|n| Block { id: n.id, level: n.level, label: n.label.clone(), inner: below(l, Some(n.id)) })
                    .collect()
            }
            below(l, None)
        })
    });
    // Every block's width, in characters: a beat's text, at least the least
    // weight, and a block's what it holds, or the least weight when empty.
    let weights = Memo::new(move |_| {
        fn weigh(b: &Block, text: &dyn Fn(u64) -> usize, out: &mut HashMap<u64, f64>) -> f64 {
            let w = if b.level == Level::Beat {
                (text(b.id) as f64).max(LEAST_WEIGHT)
            } else {
                let sum: f64 = b.inner.iter().map(|c| weigh(c, text, out)).sum();
                if b.inner.is_empty() { LEAST_WEIGHT } else { sum }
            };
            out.insert(b.id, w);
            w
        }
        st.story.with(|s| {
            let text = |id: u64| s.find(id).map_or(0, |n| n.text.chars().count());
            let mut out = HashMap::new();
            band.with(|band| band.iter().for_each(|b| _ = weigh(b, &text, &mut out)));
            out
        })
    });
    let weight = move |id: u64| weights.with(|w| w.get(&id).copied().unwrap_or(LEAST_WEIGHT));
    view! {
        <div class="frieze">
            <div class="frieze-inner">
                <div class="band">{move || band.get().into_iter().map(|b| block(st, b, weight)).collect_view()}</div>
            </div>
        </div>
    }
}

/// One block of the band: a beat is a cell; an act or a scene a title over
/// the row of what it holds.
fn block(st: State, b: Block, weight: impl Fn(u64) -> f64 + Copy + Send + Sync + 'static) -> AnyView {
    let id = b.id;
    let grow = move || format!("flex-grow: {}", weight(id));
    let title = move || st.story.with(|s| s.label(id));
    // A scene is one cell, to click: its beats weigh in its width but show
    // no marks of their own.
    if b.level != Level::Act {
        let warns = move || st.scene_warns(id);
        return view! {
            <button
                class="cell scene-cell"
                class:colored=move || st.scene_color(id).is_some()
                style=move || format!("{}; --c: {}", grow(), st.scene_color(id).unwrap_or("transparent"))
                title=move || format!("{} {}", b.label, title())
                class:warns=warns
                class:sel=move || st.is_selected(id) || st.selected.get().is_some_and(|s| st.story.with(|t| t.parent(s) == Some(id)))
                class:hl=move || st.holds_lit(id)
                on:click=move |_| st.reveal(id)
            ></button>
        }
        .into_any();
    }
    let label = b.label.clone();
    let number =
        Signal::derive(
            move || {
                if scenar::model::restates(&label, &title()) { String::new() } else { format!("{label} — ") }
            },
        );
    view! {
        <div class="cell act-cell" style=grow class:sel=move || st.is_selected(id)>
            // Only acts are titled: a scene's title would not fit, and Plan lists them.
            <button class="cell-title" title=move || format!("{}{}", number.get(), title()) on:click=move |_| st.reveal(id)>
                <span class="number">{number}</span>
                {title}
            </button>
            <div class="row-of">{b.inner.into_iter().map(|c| block(st, c, weight)).collect_view()}</div>
        </div>
    }
    .into_any()
}
