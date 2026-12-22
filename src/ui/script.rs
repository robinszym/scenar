//! The script: the whole story in one flow, act by act and scene by scene,
//! each beat a text field numbered in the left margin and annotated in the
//! right one with its elements and where they come back. A click selects
//! the block it lands in, unmarked: ⋯ and the Plan act on it.

use leptos::prelude::*;
use scenar::fountain;
use scenar::model::Level;
use scenar::shared::Field;

use super::{comments, field, more};
use crate::dnd;
use crate::state::{Over, Popup, State};
use crate::storage::dom_id;

/// The living children of `id`, or the acts for `None`.
fn children(st: State, id: Option<u64>, level: Level) -> Memo<Vec<u64>> {
    Memo::new(move |_| {
        st.live.with(|l| l.iter().filter(|n| n.level == level && n.parent == id).map(|n| n.id).collect())
    })
}

#[component]
pub fn Script() -> impl IntoView {
    let st = expect_context::<State>();
    let acts = children(st, None, Level::Act);
    let add_act = move |_| {
        if let Some(act) = st.edit(|s| s.add(None, None)) {
            st.reveal(act);
        }
    };
    // A box that scrolls only across, as pages do, scrolls across with the wheel too.
    let wheel = move |ev: web_sys::WheelEvent| {
        let Some(root) = st.script.get_untracked() else {
            return;
        };
        if root.scroll_width() > root.client_width() && root.scroll_height() <= root.client_height() {
            root.set_scroll_left(root.scroll_left() + ev.delta_y() as i32);
            ev.prevent_default();
        }
    };
    view! {
        <main class="script">
            {super::versions::tab_bar(st)}
            {comments::bar(st)}
            {move || st.open_version.get().map(|n| view! { <super::versions::Opened n=n/> })}
            {move || st.over.get().filter(|_| st.open_version.get().is_none()).map(|over| match over {
                Over::Circle => view! { <super::circle::Circle/> }.into_any(),
                Over::Table => view! { <super::table::Table/> }.into_any(),
            })}
            <div
                class="pages"
                class:hidden=move || st.open_version.get().is_some() || st.over.get().is_some()
                node_ref=st.script
                on:scroll=move |_| {
                    st.spy();
                    if st.popup.with_untracked(|p| matches!(p, Some((Popup::Menu(_), _)))) {
                        st.close_popup();
                    }
                }
                on:wheel=wheel
            >
                // The sheets: a black frame, cut by each page break.
                <div class="paper">
                    <For each=move || acts.get() key=|id| *id let:act>
                        <Act id=act/>
                    </For>
                    {gone(st, None)}
                    <button class="btn add" on:click=add_act>"+ acte"</button>
                </div>
            </div>
        </main>
    }
}

#[component]
fn Act(id: u64) -> impl IntoView {
    let st = expect_context::<State>();
    let scenes = children(st, Some(id), Level::Scene);
    let label = move || {
        let n = st.live_node(id)?;
        let title = st.story.with(|s| s.find(id).map(|a| a.title.clone()))?;
        (!scenar::model::restates(&n.label, &title)).then(|| format!("Acte {} —", n.label))
    };
    view! {
        <div class="act" class:sel=move || st.is_selected(id) id=dom_id(id)>
        <div
            class=move || format!("act-head{}", dnd::class(st, id))
            on:click=move |_| st.select(id)
            on:dragover=move |ev| dnd::over(st, id, &ev)
            on:drop=move |ev| dnd::drop(st, &ev)
        >
            <span class="grip" draggable="true" title="Glisser pour déplacer"
                on:dragstart=move |ev| dnd::start(st, id, &ev) on:dragend=move |_| dnd::end(st)>
                {label}
            </span>
            {field::line(st, Field::Title(id), "title act-title", "Titre de l'acte")}
            {more(st, id)}
        </div>
        <For each=move || scenes.get() key=|id| *id let:scene>
            <Scene id=scene/>
        </For>
        </div>
    }
}

/// Where a page of the screenplay starts, its number on the right as a
/// script prints it: `2.`.
fn page_break(st: State, id: u64) -> impl IntoView {
    move || {
        let page = st.pages.with(|p| p.iter().find(|s| s.block == id && s.row == 0).map(|s| s.number.clone()))?;
        Some(
            view! { <div class="page-break" aria-label=format!("Page {page}")><span>{format!("{page}.")}</span></div> },
        )
    }
}

/// Where a page starts within the beat `id`: a mark across it, as far down
/// as the page is cut, for a text field cannot be.
fn cuts(st: State, id: u64) -> impl IntoView {
    move || {
        let cuts = st.pages.with(|p| p.iter().filter(|s| s.block == id && s.row > 0).cloned().collect::<Vec<_>>());
        cuts.into_iter()
            .map(|c| {
                let top = 100 * c.row / c.of.max(1);
                view! { <div class="cut" style=format!("top: {top}%") aria-label=format!("Page {}", c.number)>{format!("{}.", c.number)}</div> }
            })
            .collect_view()
    }
}

/// The scenes gone since their numbers were locked, over the scene that
/// came after them, or at the end.
fn gone(st: State, scene: Option<u64>) -> impl IntoView {
    move || {
        let gone = st.numbers.with(|n| n.iter().find(|n| n.scene == scene).map(|n| n.gone.clone())).unwrap_or_default();
        gone.into_iter().map(|n| view! { <p class="gone-scene"><span>{n}</span>" Scène supprimée"</p> }).collect_view()
    }
}

#[component]
fn Scene(id: u64) -> impl IntoView {
    let st = expect_context::<State>();
    let beats = children(st, Some(id), Level::Beat);
    let label = move || st.live_node(id).map(|n| n.label);
    let add = move |_| {
        if let Some(new) = st.edit(|s| s.add(Some(id), None)) {
            st.reveal(new);
        }
    };
    let locked = move || st.numbers.with(|n| n.iter().find(|n| n.scene == Some(id)).map(|n| n.number.clone()));
    view! {
        <section class="scene" class:sel=move || st.is_selected(id) class:aloud=move || st.aloud.get() == Some(id) id=dom_id(id)>
            {page_break(st, id)}
            {gone(st, Some(id))}
            <div
                class=move || format!("slug{}", dnd::class(st, id))
                on:click=move |_| st.select(id)
                on:dragover=move |ev| dnd::over(st, id, &ev)
                on:drop=move |ev| dnd::drop(st, &ev)
            >
                <span class="grip" draggable="true" title="Glisser pour déplacer"
                    on:dragstart=move |ev| dnd::start(st, id, &ev) on:dragend=move |_| dnd::end(st)>
                    {label}
                </span>
                {field::heading(st, id)}
                {move || locked().map(|n| view! { <span class="locked" title="Le numéro de la scène, figé">{n}</span> })}
                {more(st, id)}
            </div>
            {variants(st, id, Level::Scene)}
            <For each=move || beats.get() key=|id| *id let:beat>
                {page_break(st, beat)}
                <Beat id=beat/>
            </For>
            <button class="btn add" on:click=add>"+ beat"</button>
        </section>
    }
}

/// Under a scene or a beat that has variants, each of them, to show in its
/// place; the one shown named in a field.
fn variants(st: State, id: u64, level: Level) -> impl IntoView {
    move || {
        let list: Vec<(u64, String)> = st.story.with(|s| {
            s.variants(id)
                .into_iter()
                .filter_map(|v| {
                    s.find(v).map(|n| (v, if n.of.is_none() { "Originale".into() } else { n.name.clone() }))
                })
                .collect()
        });
        (list.len() > 1).then(|| {
            let chips = list
                .into_iter()
                .map(|(v, name)| {
                    if v != id {
                        return view! {
                            <button class="chip" disabled=st.reader title="Voir cette variante à sa place" on:click=move |_| {
                                st.edit(|s| s.show_variant(v));
                                st.reveal(v);
                            }>{name}</button>
                        }
                        .into_any();
                    }
                    if st.reader || st.story.with_untracked(|s| s.find(id).is_some_and(|n| n.of.is_none())) {
                        return view! { <span class="chip on">{name}</span> }.into_any();
                    }
                    view! {
                        <input class="chip on" prop:value=name aria-label="Nom de la variante"
                            on:change=move |ev| { let n = event_target_value(&ev); st.edit(|s| s.name_variant(id, n.trim())); }/>
                    }
                    .into_any()
                })
                .collect_view();
            view! {
                <div class="variants">
                    <span class="mute">"Variantes"</span>
                    {chips}
                    {(!st.reader).then(|| view! {
                        <button class="chip" title="Une autre façon de l'écrire" on:click=move |_| {
                            if let Some(v) = st.edit(|s| if level == Level::Scene { s.branch_off(id) } else { s.add_variant(id) }) {
                                st.reveal(v);
                            }
                        }>"+"</button>
                    })}
                </div>
            }
        })
    }
}

#[component]
fn Beat(id: u64) -> impl IntoView {
    let st = expect_context::<State>();
    let text = Memo::new(move |_| st.story.with(|s| s.find(id).map(|n| n.text.clone()).unwrap_or_default()));
    let number = move || st.live_node(id).map(|n| n.number);
    // The others' cursors in this beat: where, and whose.
    let cursors = Memo::new(move |_| {
        st.peers.with(|p| {
            p.iter()
                .filter_map(|p| {
                    p.cursor.filter(|(beat, _)| *beat == id).map(|(_, at)| (at, p.color.clone(), p.name.clone()))
                })
                .collect::<Vec<_>>()
        })
    });
    let class = move || {
        let aloud = if st.aloud.get() == Some(id) { " aloud" } else { "" };
        format!("beat{}{aloud}{}", if st.holds_lit(id) { " hl" } else { "" }, dnd::class(st, id))
    };
    // A dialogue, a transition or a centered line shows as a screenplay sets
    // it, and as the plain text it is while it is being written.
    let editing = RwSignal::new(false);
    // So does a beat with tags: their names, without the signs.
    let page = move || {
        !editing.get()
            && text.with(|t| {
                fountain::elements(t).iter().any(|(class, _)| !class.is_empty()) || !scenar::engine::marks(t).is_empty()
            })
    };
    // A speech is written where the page sets it.
    let t = expect_context::<super::typing::Typing>();
    let speech = move || match (editing.get() || t.naming(id)) && text.with(|t| !t.trim().contains("\n\n")) {
        true if t.naming(id) => " speech naming",
        true if text.with(|t| fountain::layout(t) == "dialogue") => " speech",
        _ => "",
    };
    let changed = RwSignal::new(false);
    // What the mirrors mark: the lit occurrences, the speeches of the
    // character followed and the passages commented.
    let marks = move || {
        let mut marks: Vec<(std::ops::Range<usize>, &'static str)> =
            st.lit_spans(id).into_iter().map(|r| (r, "lit")).collect();
        marks.extend(st.speeches(id).into_iter().chain(st.found(id)).map(|r| (r, "said")));
        marks.extend(
            comments::spans(st, id).into_iter().map(|(r, on)| (r, if on { "commented on" } else { "commented" })),
        );
        marks
    };
    view! {
        <div
            class=class
            id=dom_id(id)
            on:dragover=move |ev| dnd::over(st, id, &ev)
            on:drop=move |ev| dnd::drop(st, &ev)
            on:click=move |_| st.select(id)
            on:focusin=move |_| st.select(id)
        >
            <div class="margin">
                {more(st, id)}
                <span class="grip n" draggable="true" title="Glisser pour déplacer"
                    on:dragstart=move |ev| dnd::start(st, id, &ev) on:dragend=move |_| dnd::end(st)>
                    {number}
                </span>
            </div>
            <div
                class=move || {
                    format!("grow{}{}{}", speech(), if page() { " page" } else { "" }, if st.is_selected(id) { " sel" } else { "" })
                }
                on:focusin=move |_| editing.set(true)
                on:focusout=move |_| editing.set(false)
                on:click=move |_| comments::at_caret(st, id)
            >
                {move || {
                    page().then(|| {
                        let mut marks = marks();
                        marks.extend(text.with(|t| scenar::engine::marks(t)));
                        view! { <div class="screen" class:dual=text.with(|t| fountain::is_dual(t)) aria-hidden="true">{screen(&text.get(), &marks)}</div> }
                    })
                }}
                <div class="mirror" aria-hidden="true">{move || marked(&text.get(), &marks())}</div>
                {field::area(st, id)}
                {super::typing::menu(st, t, Field::Text(id), move || text.get())}
                <div class="mirror carets" aria-hidden="true">{move || carets(&text.get(), &cursors.get())}</div>
                // As in Google Docs: in the margin of the beat one is in, the way
                // to comment what is selected; the press keeps the selection.
                <div class="comment-here" on:mousedown=|ev| ev.prevent_default()>
                    <button title="Commenter le passage sélectionné, ou tout le beat"
                        on:click=move |ev| { ev.stop_propagation(); comments::start(st, false); }>"+ Commenter"</button>
                    <button title="Proposer une réécriture du passage sélectionné, ou de tout le beat"
                        on:click=move |ev| { ev.stop_propagation(); comments::start(st, true); }>"+ Suggérer"</button>
                </div>
                {cuts(st, id)}
                {super::versions::bar(st, id, changed)}
                {super::versions::what_changed(st, id, changed)}
            </div>
            {variants(st, id, Level::Beat)}
        </div>
    }
}

/// A beat set as a screenplay, line by line, its lit occurrences marked.
/// shortcut: the others' cursors are not drawn on it, only on the plain text
/// shown while the beat is being written.
fn screen(text: &str, marks: &[(std::ops::Range<usize>, &'static str)]) -> impl IntoView + use<> {
    fountain::elements(text)
        .into_iter()
        .map(|(class, line)| view! { <div class=class>{painted(text, line, marks)}</div> })
        .collect_view()
}

/// The pieces of `text` in `range`, each marked with the classes of the
/// marks that cover it, which may overlap.
fn painted(
    text: &str,
    range: std::ops::Range<usize>,
    marks: &[(std::ops::Range<usize>, &'static str)],
) -> Vec<AnyView> {
    let mut cuts: Vec<usize> = marks
        .iter()
        .flat_map(|(r, _)| [r.start, r.end])
        .chain([range.start, range.end])
        .filter(|&c| range.contains(&c) || c == range.end)
        .filter(|&c| text.is_char_boundary(c))
        .collect();
    cuts.sort();
    cuts.dedup();
    cuts.windows(2)
        .map(|w| {
            let piece = text[w[0]..w[1]].to_string();
            let classes: Vec<&str> =
                marks.iter().filter(|(r, _)| r.start <= w[0] && w[1] <= r.end).map(|(_, c)| *c).collect();
            if classes.is_empty() {
                piece.into_any()
            } else {
                view! { <mark class=classes.join(" ")>{piece}</mark> }.into_any()
            }
        })
        .collect()
}

/// The text of a beat with its marks, laid under the text field, which it
/// also sizes: a trailing space keeps a last empty line.
fn marked(text: &str, marks: &[(std::ops::Range<usize>, &'static str)]) -> impl IntoView + use<> {
    let mut parts = painted(text, 0..text.len(), marks);
    parts.push(" ".into_any());
    parts
}

/// The others' cursors in a beat's text, laid over the text field: the text
/// itself unseen, a bar of their colour where each cursor stands, and their
/// name over it when the pointer is on it.
fn carets(text: &str, cursors: &[(usize, String, String)]) -> impl IntoView + use<> {
    let mut cursors: Vec<&(usize, String, String)> = cursors.iter().collect();
    cursors.sort_by_key(|c| c.0);
    let mut parts = Vec::new();
    let mut at = 0;
    for (byte, color, name) in cursors {
        let byte = (*byte).clamp(at, text.len());
        if !text.is_char_boundary(byte) {
            continue;
        }
        parts.push(text[at..byte].to_string().into_any());
        parts.push(
            view! { <span class="caret" style=format!("--c: {color}") data-name=name.clone()></span> }.into_any(),
        );
        at = byte;
    }
    parts.push(format!("{} ", &text[at..]).into_any());
    parts
}
