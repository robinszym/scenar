//! The page. Its grammar is the same everywhere: grey capitals are
//! headings, ink is what opens a place in the story, `[brackets]` are
//! buttons, `⋯` opens the actions of a block, and whatever opens does so on
//! a click, over the page, so that nothing ever moves under the pointer.
//!
//! Its columns follow the width: on a phone the script alone, the timeline
//! and the panel opening over it; from a desktop on, the timeline beside
//! it; on an ultra-wide screen, the script in pages and the panel too.

mod comments;
mod field;
mod footer;
mod frieze;
mod panel;
mod popup;
mod script;
mod timeline;
mod tools;
mod versions;

use leptos::prelude::*;
use leptos::task::spawn_local;

use scenar::shared::Field;

use crate::state::{Anchor, Popup, State, Tab};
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

/// The width of the script's page at full size: 60em of 17px, as the
/// stylesheet sets `.pages`.
const PAGE_PX: f64 = 60.0 * 17.0;

#[component]
pub fn App() -> impl IntoView {
    let st = State::new();
    provide_context(st);
    let _escape = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.key() == "Escape" {
            st.close_popup();
        }
        tools::on_key(st, &ev);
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
    let warnings = move || st.analysis.with(|a| a.warnings.len());
    // Each side column folds to a strip, and stays so in this browser.
    let (side_folded, panel_folded) = (RwSignal::new(storage::folded("side")), RwSignal::new(storage::folded("panel")));
    let fold = move |which: &'static str, s: RwSignal<bool>| {
        move |_| {
            s.update(|f| *f = !*f);
            storage::set_folded(which, s.get_untracked());
        }
    };
    // Where the page would not fit beside it at full size, the side column
    // folds first; the page only shrinks after. `peek` opens it there anyway.
    let width = RwSignal::new(storage::viewport().0);
    let _resize = window_event_listener(leptos::ev::resize, move |_| width.set(storage::viewport().0));
    let narrow = move || {
        let w = width.get();
        let side = (0.12 * w).clamp(220.0, 360.0);
        let panel = match (w >= 1400.0, panel_folded.get()) {
            (false, _) => 0.0,
            (true, true) => 36.0,
            (true, false) => (0.18 * w).clamp(300.0, 900.0),
        };
        w >= 900.0 && w - side - panel < PAGE_PX
    };
    let peek = RwSignal::new(false);
    let side_shut = move || if narrow() { !peek.get() } else { side_folded.get() };
    let side_click = move |ev| {
        if narrow() {
            peek.update(|p| *p = !*p);
        } else {
            fold("side", side_folded)(ev);
        }
    };
    view! {
        <div class="app" class:reading=st.reader class:fold-side=side_shut class:fold-panel=panel_folded>
            <header class="topbar">
                <button class="btn" title="Le panneau" on:click=move |ev| st.toggle_popup(Popup::Panel, &ev)>
                    {move || match warnings() {
                        0 => "Panneau".to_string(),
                        n => format!("Panneau · {n}"),
                    }}
                </button>
                <span class="logo">"Scenar"</span>
                <span class="end">
                    {timeline::who(st)}
                    <button class="btn" title="Les actes et les scènes" on:click=move |ev| st.toggle_popup(Popup::Timeline, &ev)>
                        "Frise"
                    </button>
                </span>
            </header>
            <nav class="side">
                <button class="fold" title=move || if side_shut() { "Déplier" } else { "Replier" }
                    on:click=side_click>{move || if side_shut() { "›" } else { "‹" }}</button>
                <div class="logo">"Scenar"</div>
                {timeline::who(st)}
                <div class="side-tabs">
                    // Insérer is no tab here: its tools stay in view below.
                    {Tab::ALL
                        .into_iter()
                        .filter(|&tab| tab != Tab::Insert)
                        .map(|tab| {
                            view! {
                                <button class="row link" class:sel=move || st.tab.get() == tab
                                    on:click=move |ev| st.show_tab(tab, beside(&ev))>
                                    <span class="label">{tab.name()}</span>
                                    {(tab == Tab::Versions).then(|| versions::badge(st))}
                                </button>
                            }
                        })
                        .collect_view()}
                </div>
                <section class="side-insert">
                    <h3 class="heading">"Insérer"</h3>
                    <div class="toolset"><tools::Insert/></div>
                </section>
                <input class="hidden" type="file" accept=".json,application/json,.fountain" node_ref=picker on:change=import/>
            </nav>
            <frieze::Frieze/>
            <script::Script/>
            <aside class="panel">
                <button class="fold" title=move || if panel_folded.get() { "Déplier" } else { "Replier" }
                    on:click=fold("panel", panel_folded)>{move || if panel_folded.get() { "‹" } else { "›" }}</button>
                <panel::Panel/>
            </aside>
            <footer::Footer/>
        </div>
        <popup::Popups/>
    }
}

/// Where a popup opened from the side column goes: beside it, level with
/// what was clicked, rather than over the column.
fn beside(ev: &web_sys::Event) -> Anchor {
    let a = Anchor::of(ev);
    Anchor { left: a.right + 8.0, right: a.right + 8.0, top: a.top, bottom: a.top }
}

/// The file input that [Importer] opens, mounted with the page so that it
/// outlives the tab that clicked it.
#[derive(Clone, Copy)]
struct Picker(NodeRef<leptos::html::Input>);

/// The Fichier tab: the title, where the story is kept, the links this
/// browser opened, and what makes, reads and writes files.
#[component]
fn File() -> impl IntoView {
    let st = expect_context::<State>();
    let Picker(picker) = expect_context::<Picker>();
    let archived = move || st.story.with(|s| s.archived().len());
    view! {
        <section>
            <h3 class="heading">"Scénario"</h3>
            {field::line(st, Field::StoryTitle, "title story-title", "Titre du scénario")}
            {timeline::kept(st)}
            {timeline::account(st)}
            {timeline::links(st)}
        </section>
        <section>
            <h3 class="heading">"Fichier"</h3>
            <div class="actions">
                <button class="btn" on:click=move |_| st.reset()>"Nouveau"</button>
                <button class="btn" on:click=move |_| {
                    if let Some(p) = picker.get() {
                        p.click();
                    }
                }>"Importer"</button>
                <button class="btn" on:click=move |_| {
                    if st.story.with_untracked(storage::export).is_err() {
                        storage::alert("L'export a échoué.");
                    }
                }>"Exporter"</button>
                <button class="btn" on:click=move |ev| st.toggle_popup(Popup::Bin, &ev)>
                    {move || format!("Bin · {}", archived())}
                </button>
                <button class="btn" title="Clair / sombre" on:click=move |_| st.dark.update(|d| *d = !*d)>
                    {move || if st.dark.get() { "☀" } else { "☾" }}
                </button>
            </div>
            <label class="option" title="À l'import d'un .fountain">
                <input type="checkbox" prop:checked=storage::per_paragraph()
                    on:change=move |ev| storage::set_per_paragraph(event_target_checked(&ev))/>
                " Importer un beat par paragraphe (sinon un par scène)"
            </label>
            <div class="toolset"><tools::Export/></div>
        </section>
    }
}
