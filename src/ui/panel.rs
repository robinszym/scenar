//! The panel, in tabs: every element with where it occurs, then every
//! warning; then the writing tools and the readers' notes. A column of its own on a wide screen, a
//! popup elsewhere.

use leptos::prelude::*;
use scenar::engine::Category;

use super::tools;
use crate::state::{State, Tab};

/// Goes to the beat `beat` of the engine's numbering.
fn open(st: State, beat: usize) {
    if let Some(id) = st.beats.with_untracked(|b| b.get(beat).copied()) {
        st.reveal(id);
    }
}

#[component]
pub fn Panel() -> impl IntoView {
    let st = expect_context::<State>();
    // The tabs of the group open, under its name.
    let tabs = move || {
        let group = st.tab.get().group();
        let tabs = group
            .shown(st.reader)
            .into_iter()
            .map(|tab| {
                view! {
                    <button class="tab" class:on=move || st.tab.get() == tab on:click=move |_| st.tab.set(tab)>
                        {tab.name()}
                        {(tab == Tab::History).then(|| super::versions::badge(st))}
                        {(tab == Tab::Reviews).then(|| super::comments::badge(st))}
                    </button>
                }
            })
            .collect_view();
        view! { <h2 class="heading group">{group.name()}</h2> <nav class="tabs">{tabs}</nav> }
    };
    let body = move || match st.tab.get() {
        Tab::Elements => view! {
            <Follow/>
            <Elements/>
            <section>
                <h3 class="heading">"À revoir"</h3>
                <Warnings/>
            </section>
        }
        .into_any(),
        Tab::Insert => view! { <section class="toolset"><tools::Insert/></section> }.into_any(),
        Tab::Cast => {
            view! { {super::find::undo(st)} <Follow/> <section class="toolset"><tools::Cast/></section> }.into_any()
        }
        Tab::Length => view! { <section class="toolset"><tools::Length/></section> }.into_any(),
        Tab::Find => view! { <section class="toolset"><super::find::Find/></section> }.into_any(),
        Tab::Reviews => view! { <section class="toolset"><super::comments::Comments/></section> }.into_any(),
        Tab::Check => view! { <Check/> }.into_any(),
        Tab::Share => super::share(st),
        Tab::History => view! { <super::versions::History/> }.into_any(),
        Tab::Branches => super::versions::branches(st).into_any(),
        Tab::Pages => super::versions::lock(st).into_any(),
        Tab::Settings => super::versions::settings(st).into_any(),
        Tab::Open => view! { <super::Open/> }.into_any(),
        Tab::Export => super::export(st),
        Tab::Mine => super::timeline::mine(st).into_any(),
    };
    view! {
        {tabs}
        {body}
    }
}

/// The elements by type, each with the beats it appears in.
#[component]
fn Elements() -> impl IntoView {
    let st = expect_context::<State>();
    move || {
        let rows = st.analysis.with(|a| {
            a.elements
                .iter()
                .map(|e| {
                    let mut flow: Vec<usize> = e.occurrences.iter().map(|o| o.at.0).collect();
                    flow.dedup();
                    (e.category, e.name.clone(), e.key.clone(), e.aliases.join(", "), flow)
                })
                .collect::<Vec<_>>()
        });
        if rows.is_empty() {
            return view! { <p class="empty">"Aucun élément. Écris @objet:nom, @concept:nom ou @personnage:nom dans un beat."</p> }
                .into_any();
        }
        let groups = Category::ALL.into_iter().map(Some).chain([None]);
        groups
            .filter_map(|group| {
                let here: Vec<_> = rows.iter().filter(|r| r.0 == group).cloned().collect();
                (!here.is_empty()).then(|| {
                    let title = group.map_or("Sans type", Category::plural);
                    view! {
                        <section class="elements">
                            <h3 class="heading">{title}</h3>
                            {here.into_iter().map(|(_, name, key, aliases, flow)| row(st, name, key, aliases, flow)).collect_view()}
                        </section>
                    }
                })
            })
            .collect_view()
            .into_any()
    }
}

fn row(st: State, name: String, key: String, aliases: String, flow: Vec<usize>) -> impl IntoView {
    let focused = {
        let key = key.clone();
        move || st.focus.get().as_deref() == Some(key.as_str())
    };
    let flow = flow
        .into_iter()
        .map(|beat| view! { <button class="at" on:click=move |_| open(st, beat)>{st.beat_label(beat)}</button> })
        .collect_view();
    view! {
        <div class="element" class:focused=focused>
            <button class="name" title="Surligner ses beats" on:click=move |_| st.toggle_focus(key.clone())>
                {name}
            </button>
            " "
            <span class="aliases">{aliases}</span>
            <span class="flow">{flow}</span>
        </div>
    }
}

#[component]
fn Warnings() -> impl IntoView {
    let st = expect_context::<State>();
    move || {
        let rows = st.analysis.with(|a| {
            a.warnings
                .iter()
                .map(|w| (a.elements[w.element].name.clone(), a.elements[w.element].key.clone(), w.rule, w.beat))
                .collect::<Vec<_>>()
        });
        if rows.is_empty() {
            return view! { <p class="empty">"Rien à revoir."</p> }.into_any();
        }
        rows.into_iter()
            .map(|(name, key, rule, beat)| {
                let scene = st
                    .beats
                    .with_untracked(|b| b.get(beat).copied())
                    .and_then(|id| st.story.with_untracked(|s| s.parent(id).map(|p| s.label(p))))
                    .unwrap_or_default();
                let go = move |_| {
                    st.focus.set(Some(key.clone()));
                    open(st, beat);
                };
                view! {
                    <button class="warning" on:click=go>
                        <span><b>{name}</b>" "{rule.message()}</span>
                        <span class="where">{st.beat_label(beat)}" · "{scene}</span>
                    </button>
                }
            })
            .collect_view()
            .into_any()
    }
}

/// What to put right before sending the script, each a click away.
#[component]
fn Check() -> impl IntoView {
    let st = expect_context::<State>();
    let faults = Memo::new(move |_| st.story.with(scenar::check::check));
    let rows = move || {
        let faults = faults.get();
        if faults.is_empty() {
            return view! { <p class="empty">"Rien à corriger : le scénario peut partir."</p> }.into_any();
        }
        faults
            .into_iter()
            .map(|f| {
                let place = f.block.and_then(|id| st.live_node(id)).map(|n| n.label);
                let go = move |_| match f.block {
                    Some(id) => st.reveal(id),
                    None => st.show_tab(Tab::Open),
                };
                view! {
                    <button class="warning" on:click=go>
                        <span>{f.what}</span>
                        <span class="where">{place.unwrap_or_else(|| "Titre".into())}</span>
                    </button>
                }
            })
            .collect_view()
            .into_any()
    };
    view! {
        <section>
            <p class="mute">"Ce qui se verrait dans le PDF : répliques sans texte, scènes sans titre, beats vides…"</p>
            {rows}
        </section>
    }
}

/// Where the script leaves, how much there is to put right, a click away.
pub(super) fn to_check(st: State) -> impl IntoView {
    move || {
        let n = st.story.with(|s| scenar::check::check(s).len());
        (!st.reader && n > 0).then(|| {
            view! {
                <button class="warning" on:click=move |_| st.show_tab(Tab::Check)>
                    <span>{format!("{n} point{} à vérifier avant d'envoyer", if n > 1 { "s" } else { "" })}</span>
                </button>
            }
        })
    }
}

/// The other names of the element followed, to write as they come.
fn aliases(st: State) -> impl IntoView {
    let key = st.focus.get_untracked().unwrap_or_default();
    let now = st.analysis.with_untracked(|a| a.element(&key).map(|e| a.elements[e].aliases.join(", ")));
    let change = move |ev: leptos::ev::Event| {
        let names = event_target_value(&ev).replace(['(', ')', '\n'], " ");
        let names: Vec<String> = names.split(',').map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect();
        st.edit(|s| s.set_aliases(&key, &names));
    };
    view! {
        <label class="field">
            <span class="mute">"Aussi appelé"</span>
            <input class="line" autocomplete="off" placeholder="la clé dorée, le sésame" prop:value=now on:change=change/>
        </label>
    }
}

/// Where the followed word comes back, one mark each time: the element in
/// focus on the Éléments tab, the speaker on Personnages.
#[component]
fn Follow() -> impl IntoView {
    let st = expect_context::<State>();
    let followed = Memo::new(move |_| -> Option<(String, Vec<usize>)> {
        if st.tab.get() == Tab::Elements {
            let key = st.focus.get()?;
            st.analysis.with(|a| {
                let e = a.elements.iter().find(|e| e.key == key)?;
                Some((e.name.clone(), e.occurrences.iter().map(|o| o.at.0).collect()))
            })
        } else {
            let name = st.speaker.get()?;
            let count = st.beats.with(|b| b.len());
            let hits = (0..count)
                .flat_map(|beat| {
                    let id = st.beats.with(|b| b.get(beat).copied());
                    let text =
                        st.story.with(|s| id.and_then(|id| s.find(id)).map(|n| n.text.clone()).unwrap_or_default());
                    scenar::fountain::lines_of(&text, &name).into_iter().map(move |_| beat)
                })
                .collect();
            Some((name, hits))
        }
    });
    let close = move |_| {
        if st.tab.get_untracked() == Tab::Elements { st.focus.set(None) } else { st.speaker.set(None) }
    };
    move || {
        let (name, hits) = followed.get()?;
        let element = (st.tab.get_untracked() == Tab::Elements && !st.reader).then(|| aliases(st));
        let speaker = (st.tab.get_untracked() == Tab::Cast).then(|| name.clone());
        let count = hits.len();
        let marks = hits
            .into_iter()
            .map(|beat| view! { <button class="at" on:click=move |_| open(st, beat)>{st.beat_label(beat)}</button> })
            .collect_view();
        Some(view! {
            <section class="follow">
                <h3 class="heading">
                    {name}<span class="mute">" · "{count}" fois"</span>
                    <button class="close" title="Ne plus suivre" on:click=close>"×"</button>
                </h3>
                <span class="flow">{marks}</span>
                {element}
                {(!st.reader).then(|| speaker.clone().map(|who| super::find::rename(st, who)))}
                {speaker.map(|who| view! {
                    <div class="actions">
                        <button class="btn" title="Le scénario en PDF, ses répliques surlignées : pour qui le joue"
                            on:click=move |_| st.export_pdf(Some(who.clone()))>"PDF surligné"</button>
                    </div>
                })}
            </section>
        })
    }
}
