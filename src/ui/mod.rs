//! The page. Its grammar is the same everywhere: grey capitals are
//! headings, ink is what opens a place in the story, `[brackets]` are
//! buttons, `⋯` opens the actions of a block, and whatever opens does so on
//! a click, over the page, so that nothing ever moves under the pointer.
//!
//! Its columns follow the width: on a phone the script alone, the timeline
//! and the panel opening over it; from a desktop on, the timeline beside
//! it; on an ultra-wide screen, the script in pages and the panel too.

mod aloud;
mod circle;
mod comments;
mod field;
mod find;
mod footer;
mod frieze;
mod panel;
mod popup;
mod script;
mod table;
mod timeline;
mod tools;
mod typing;
mod versions;

use leptos::prelude::*;
use leptos::task::spawn_local;

use scenar::shared::Field;

use crate::state::{Group, Over, Popup, State, Tab};
use crate::storage;

/// The `⋯` button that opens the actions of the block `id`.
fn more(st: State, id: u64) -> impl IntoView {
    view! {
        <button
            class="more"
            class:open=move || st.is_open(Popup::Menu(id))
            title="Actions"
            aria-label="Actions"
            draggable="false"
            on:click=move |ev| {
                ev.stop_propagation();
                st.toggle_popup(Popup::Menu(id), &ev);
            }
        >
            "⋯"
        </button>
    }
}

/// The page, built again from its address when the draft gets its link:
/// loading it again would lose what is typed meanwhile.
#[component]
pub fn App() -> impl IntoView {
    let reopen = RwSignal::new(None::<Tab>);
    move || {
        reopen.track();
        view! { <Page reopen/> }
    }
}

#[component]
fn Page(reopen: RwSignal<Option<Tab>>) -> impl IntoView {
    let st = State::new(reopen);
    provide_context(st);
    let typing = typing::Typing::new();
    provide_context(typing);
    Effect::new(move |_| storage::set_shown("menu", st.menu.get()));
    Effect::new(move |_| storage::set_shown("panel", st.panel.get()));
    let keys = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.key() == "Escape" {
            // The nearest first: a popup, then the panel, then the menu.
            if st.aloud.get_untracked().is_some() {
                aloud::stop(st);
            } else if st.popup.with_untracked(Option::is_some) {
                st.close_popup();
            } else if st.panel.get_untracked() {
                st.panel.set(false);
            } else {
                st.menu.set(false);
            }
        }
        tools::on_key(st, typing, &ev);
    });
    on_cleanup(move || {
        keys.remove();
        aloud::stop(st);
    });
    let picker = NodeRef::<leptos::html::Input>::new();
    provide_context(Picker(picker));
    let import = move |_| {
        let Some(input) = picker.get() else { return };
        spawn_local(async move {
            if let Some((name, text)) = storage::picked_text(&input).await {
                st.replace(&name, &text);
            }
            input.set_value("");
        });
    };
    view! {
        <div class="app" class:reading=st.reader class:menu-out=st.menu class:panel-out=st.panel>
            <header class="topbar">
                <button class="btn burger" title="Le menu" aria-expanded=move || st.menu.get().to_string()
                    on:click=move |_| st.menu.update(|m| *m = !*m)>"☰"</button>
                <span class="logo">"Scenar"</span>
                <span class="end">
                    {timeline::who(st)}
                    <button class="btn" class:on=move || st.over.get() == Some(Over::Circle) title="Les scènes en cercle, et ce qui les relie"
                        on:click=move |_| st.over.update(|o| *o = if *o == Some(Over::Circle) { None } else { Some(Over::Circle) })>"Cercle"</button>
                    <button class="btn" title="Les actes et les scènes" on:click=move |ev| st.toggle_popup(Popup::Timeline, &ev)>
                        "Plan"
                    </button>
                </span>
            </header>
            <nav class="side" inert=move || !st.menu.get()>
                <button class="close" title="Fermer" on:click=move |_| st.menu.set(false)>"×"</button>
                // The tabs by moment of the work: a group's name opens its first tab.
                {Group::ALL
                    .into_iter()
                    .filter(|g| !g.shown(st.reader).is_empty())
                    .map(|group| {
                        let first = group.shown(st.reader)[0];
                        let tabs = group
                            .shown(st.reader)
                            .into_iter()
                            .map(|tab| {
                                view! {
                                    <button class="row link" class:sel=move || st.tab.get() == tab && st.panel.get()
                                        on:click=move |_| st.show_tab(tab)>
                                        <span class="label">{tab.name()}</span>
                                        {(tab == Tab::History).then(|| versions::badge(st))}
                                        {(tab == Tab::Reviews).then(|| comments::badge(st))}
                                    </button>
                                }
                            })
                            .collect_view();
                        view! {
                            <section class="side-group">
                                <button class="heading" on:click=move |_| st.show_tab(first)>{group.name()}</button>
                                <div class="side-tabs">{tabs}</div>
                            </section>
                        }
                    })
                    .collect_view()}
                <input class="hidden" type="file" accept=".json,application/json,.fountain,.fdx" node_ref=picker on:change=import/>
            </nav>
            <frieze::Frieze/>
            <script::Script/>
            <aside class="panel" inert=move || !st.panel.get()>
                <button class="close" title="Fermer" on:click=move |_| st.panel.set(false)>"×"</button>
                <panel::Panel/>
            </aside>
            <footer::Footer/>
        </div>
        <popup::Popups/>
    }
}

/// The file input that [Importer] opens, mounted with the page so that it
/// outlives the tab that clicked it.
#[derive(Clone, Copy)]
struct Picker(NodeRef<leptos::html::Input>);

/// Fichier › Ouvrir: the story here, where it is kept, and the ways to
/// start another.
#[component]
fn Open() -> impl IntoView {
    let st = expect_context::<State>();
    let Picker(picker) = expect_context::<Picker>();
    let archived = move || st.story.with(|s| s.archived().len());
    view! {
        <section>
            <h3 class="heading">"Scénario"</h3>
            {field::line(st, Field::StoryTitle, "title story-title", "Titre du scénario")}
            {timeline::kept(st)}
            <div class="actions">
                <button class="btn" on:click=move |ev| st.toggle_popup(Popup::Bin, &ev)>
                    {move || format!("Corbeille · {}", archived())}
                </button>
            </div>
        </section>
        <section>
            <h3 class="heading">"Autre scénario"</h3>
            <div class="actions">
                <button class="btn" on:click=move |_| st.reset()>"Nouveau"</button>
                <button class="btn" title=".fdx de Final Draft, .fountain ou sauvegarde .json" on:click=move |_| {
                    if let Some(p) = picker.get() {
                        p.click();
                    }
                }>"Importer"</button>
            </div>
            <label class="option" title="À l'import d'un .fdx ou d'un .fountain">
                <input type="checkbox" prop:checked=storage::per_paragraph()
                    on:change=move |ev| storage::set_per_paragraph(event_target_checked(&ev))/>
                " Importer un beat par paragraphe (sinon un par scène)"
            </label>
        </section>
    }
}

/// Fichier › Exporter.
fn export(st: State) -> AnyView {
    view! {
        <section>
            {panel::to_check(st)}
            <div class="actions">
                <button class="btn" title="Le scénario au format standard, à envoyer" on:click=move |_| st.export_pdf(None)>"PDF"</button>
                <button class="btn" title="Pour Final Draft, et les outils de production qui lisent ce format" on:click=move |_| {
                    if st.story.with_untracked(storage::export_fdx).is_err() {
                        storage::alert("L'export a échoué.");
                    }
                }>"Final Draft (.fdx)"</button>
                <button class="btn" title="Pour Highland, Fade In, WriterDuet… (⌘⌥E)" on:click=move |_| {
                    if st.story.with_untracked(storage::export_fountain).is_err() {
                        storage::alert("L'export a échoué.");
                    }
                }>".fountain"</button>
                <button class="btn" title="Une copie complète, à réimporter ici" on:click=move |_| {
                    if st.story.with_untracked(storage::export).is_err() {
                        storage::alert("L'export a échoué.");
                    }
                }>"Sauvegarde (.json)"</button>
            </div>
            <p class="hint">"Le PDF suit la mise en page standard d'un scénario : c'est lui qu'on envoie."</p>
        </section>
        {(!st.reader).then(|| view! {
            <section>
                <h3 class="heading">"Page de titre"</h3>
                <label class="field">
                    <span class="mute">"Auteur"</span>
                    <input class="line" prop:value=move || st.story.with(|s| s.author.clone())
                        on:change=move |ev| st.edit(|s| s.author = event_target_value(&ev).trim().into())/>
                </label>
                <label class="field">
                    <span class="mute">"Contact"</span>
                    <textarea class="line" rows="3" placeholder="Adresse, téléphone, e-mail"
                        prop:value=move || st.story.with(|s| s.contact.clone())
                        on:change=move |ev| st.edit(|s| s.contact = event_target_value(&ev).trim().into())></textarea>
                </label>
            </section>
        })}
    }
    .into_any()
}

/// Relire › Partager: a version, held still, for others to read and
/// comment; the draft must be saved first.
fn share(st: State) -> AnyView {
    if st.link.is_none() {
        return view! {
            <section>
                <p class="hint">"Écris d'abord quelque chose : le scénario aura son lien."</p>
                {timeline::kept(st)}
            </section>
        }
        .into_any();
    }
    view! { <section>{panel::to_check(st)}{timeline::review_link(st)}</section> }.into_any()
}
