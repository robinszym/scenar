//! The timeline: the acts as headings, their scenes as places to go. It
//! never changes shape as one reads. Also where the story is kept, the
//! button that shares the draft or who is on the link, and the links this
//! browser opened, which the Fichier tab shows.

use leptos::prelude::*;
use scenar::model::{Level, Live};
use wasm_bindgen::JsCast;

use super::more;
use crate::dnd;
use crate::link::{self, Sync};
use crate::state::State;
use crate::storage;

#[component]
pub fn Timeline() -> impl IntoView {
    let st = expect_context::<State>();
    let rows = move || {
        let shown: Vec<Live> = st.live.with(|l| l.iter().filter(|n| n.level != Level::Beat).cloned().collect());
        shown.into_iter().map(|n| row(st, n)).collect_view()
    };
    let add_act = move |_| {
        if let Some(act) = st.edit(|s| s.add(None, None)) {
            st.reveal(act);
        }
    };
    view! {
        <div class="tree">{rows}</div>
        <div class="tree-actions">
            <button class="btn" on:click=add_act>"+ acte"</button>
        </div>
    }
}

/// The colour of a scene, to tell a thread of the story from another: a
/// click takes the next.
fn color(st: State, id: u64) -> impl IntoView {
    let now = move || st.scene_color(id);
    let next = move |ev: web_sys::MouseEvent| {
        ev.stop_propagation();
        st.edit(|s| s.next_color(id));
    };
    view! {
        <button class="dot" class:none=move || now().is_none() disabled=st.reader title="Changer la couleur" aria-label="Changer la couleur"
            style=move || now().map(|c| format!("--c: {c}")) on:click=next></button>
    }
}

/// What happens in a scene, in a line.
fn summary(st: State, id: u64) -> impl IntoView {
    let now = move || st.story.with(|s| s.find(id).map(|n| n.summary.clone()).unwrap_or_default());
    view! {
        <input class="summary" class:none=move || now().is_empty() aria-label="Résumé de la scène en une ligne" placeholder="+ résumé" autocomplete="off"
            prop:readOnly=st.reader prop:value=now
            on:click=move |ev| if !st.reader { ev.stop_propagation() }
            on:keydown=|ev| if ev.key() == "Enter" { _ = event_target::<web_sys::HtmlElement>(&ev).blur() }
            on:change=move |ev| st.edit(|s| s.set_summary(id, event_target_value(&ev).trim()))/>
    }
}

/// Whether what is written is on the server, always in view, in the footer.
pub fn saved(st: State) -> impl IntoView {
    let state = move || {
        if st.example.get() {
            return "Exemple · non enregistré";
        }
        if st.link.is_none() && !st.written() {
            return "";
        }
        match st.sync.get() {
            Sync::Online if st.owner.get() == Some(None) && st.me.get().flatten().is_some() => "Enregistré sur ce lien",
            Sync::Online => "Enregistré",
            Sync::Connecting if st.link.is_none() => "Enregistrement…",
            Sync::Connecting => "Connexion…",
            // A reader's browser keeps no copy.
            Sync::Offline if st.reader => "⚠ Hors ligne · garde cette page ouverte",
            Sync::Offline => "⚠ Hors ligne · gardé dans ce navigateur",
            Sync::TooLarge => "⚠ Plus de 2 Mo · non enregistré en ligne",
            Sync::Missing => "⚠ Ce lien n'existe pas",
            Sync::SignedOut => "⚠ Reconnecte-toi pour enregistrer",
        }
    };
    let warns = move || !matches!(st.sync.get(), Sync::Online | Sync::Connecting);
    view! {
        <span class="saved" class:warns=warns role="status">
            {move || match st.sync.get() {
                Sync::SignedOut => view! { <a href=link::sign_in_url()>{state}</a> }.into_any(),
                _ => state.into_any(),
            }}
        </span>
    }
}

/// On a link, who is there.
pub fn kept(st: State) -> impl IntoView {
    if st.link.is_none() {
        return view! {
            <p class="hint">
                {move || if st.example.get() {
                    "Exemple : connecte-toi pour écrire tes scénarios. Ce que tu changes ici n'est pas gardé."
                } else {
                    "Il est enregistré sur le serveur dès que tu écris, pour le retrouver de partout."
                }}
            </p>
        }
        .into_any();
    }
    let who = move || {
        st.peers
            .get()
            .into_iter()
            .map(|p| view! { <span class="who" style=format!("--c: {}", p.color)>{p.name}</span> })
            .collect_view()
    };
    view! {
        <div class="kept">
            <span class="sync">{move || format!("● {} sur ce lien", st.peers.with(|p| p.len()) + 1)}</span>
            <span class="peers">{who}</span>
            <label class="hint" for="my-name">"Ton nom, pour les autres :"</label>
            <input
                id="my-name"
                class="title name"
                placeholder="Invité"
                prop:value=storage::name()
                on:change=move |ev| link::set_name(event_target_value(&ev))
            />
        </div>
    }
    .into_any()
}

/// On a story's link, the review link: a version, held still, for others
/// to read and comment; on a review link, what is read and what it allows.
pub fn review_link(st: State) -> AnyView {
    if st.reader {
        let what = move || match st.reading.get() {
            Some(v) => format!(
                "Tu lis la version {}{}, du {}. ",
                v.n,
                if v.name.is_empty() { String::new() } else { format!(" « {} »", v.name) },
                super::comments::when(v.at)
            ),
            None => String::new(),
        };
        return view! {
            <p class="hint">{what}"Tu la commentes : sélectionne un passage, puis " {super::tools::comment_shortcut()} "."</p>
        }
        .into_any();
    }
    let Some(id) = st.link else { return ().into_any() };
    // The version to share: the one chosen, else the one the link shows,
    // else the latest; none for a link that shows the text as it is.
    let chosen = RwSignal::new(None::<u32>);
    let pick = move || {
        chosen.get().or_else(|| match st.review.get() {
            Some((_, n)) => n,
            None => st.versions.with(|l| l.last().map(|v| v.n)),
        })
    };
    let share = move |_| {
        let Some(n) = pick() else { return };
        leptos::task::spawn_local(async move {
            if link::make_review(id, n).await {
                st.load_review();
            } else {
                storage::alert("Le lien de relecture n'a pas pu être créé.");
            }
        })
    };
    let withdraw = move |_| {
        if storage::confirm("Retirer le lien de relecture ? Il n'ouvrira plus rien.") {
            leptos::task::spawn_local(async move {
                if link::drop_review(id).await {
                    st.review.set(None);
                }
            })
        }
    };
    let options = move || {
        st.versions
            .get()
            .into_iter()
            .rev()
            .map(|v| {
                let label = if v.name.is_empty() { format!("v{}", v.n) } else { format!("v{} · {}", v.n, v.name) };
                view! { <option value=v.n.to_string() selected=move || pick() == Some(v.n)>{label}</option> }
            })
            .collect_view()
    };
    view! {
        {move || {
            if st.versions.with(Vec::is_empty) {
                return view! {
                    <p class="hint">"Pour faire relire, crée une version : les relecteurs lisent une version figée, qui ne bouge pas pendant qu'ils lisent."</p>
                }
                .into_any();
            }
            view! {
                <div class="kept">
                    <select class="pick" on:change=move |ev| chosen.set(event_target_value(&ev).parse().ok())>
                        <option value="" disabled selected=move || pick().is_none()>"Choisir une version"</option>
                        {options}
                    </select>
                    <button class="btn" title="Un lien pour lire et commenter cette version, sans pouvoir modifier" on:click=share>
                        {move || if st.review.with(Option::is_some) { "Faire relire celle-ci" } else { "Lien de relecture" }}
                    </button>
                </div>
            }
            .into_any()
        }}
        {move || {
            st.review.get().map(|(url, n)| {
                let what = n.map_or("le texte en cours".to_string(), |n| format!("la version {n}"));
                view! {
                    <div class="kept">
                        <input class="title name" readonly prop:value=url on:focus=|ev| {
                            if let Some(i) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) { i.select() }
                        }/>
                        <button class="btn" on:click=withdraw>"Retirer"</button>
                        <span class="hint">{format!("Le lien montre {what}.")}</span>
                    </div>
                }
            })
        }}
    }
    .into_any()
}

/// Who signed in, or the way to, always in view, opening the account and
/// the theme; the theme alone if the server has no accounts.
pub fn who(st: State) -> impl IntoView {
    let save = move || {
        (st.owner.get() == Some(None) && st.me.get().flatten().is_some()).then(|| {
            view! {
                <button class="btn signin save" title="Le garder dans tes scénarios, sur ton compte cheapmo.ch"
                    on:click=move |_| st.save_to_account()>"Sauvegarder"</button>
            }
        })
    };
    let name = move || {
        let label = match st.me.get().flatten() {
            Some(Some(name)) => name,
            Some(None) => "Se connecter".to_string(),
            None => return view! { <button class="btn" title="Clair / sombre" on:click=move |_| theme(st)>{move || mark(st)}</button> }.into_any(),
        };
        view! {
            <button class="signin" title="Le compte et le thème" aria-haspopup="dialog"
                on:click=move |ev| st.toggle_popup(crate::state::Popup::Account, &ev)>{label}" ▾"</button>
        }
        .into_any()
    };
    (save, name)
}

fn theme(st: State) {
    st.dark.update(|d| *d = !*d);
}

fn mark(st: State) -> &'static str {
    if st.dark.get() { "☀" } else { "☾" }
}

/// What opens under the name: the account, then the theme.
pub fn account(st: State) -> AnyView {
    let who = match st.me.get_untracked().flatten() {
        Some(name) => view! {
            <p class="hint">"Connecté avec login.cheapmo.ch"</p>
            <b>{name}</b>
            <a class="item" href="/logout">"Se déconnecter"</a>
        }
        .into_any(),
        None => view! {
            <a class="item" href=link::sign_in_url()>"Se connecter"</a>
            <p class="hint">"avec ton compte login.cheapmo.ch, pour retrouver tes scénarios"</p>
        }
        .into_any(),
    };
    view! {
        {who}
        <button class="item" on:click=move |_| theme(st)>
            {move || if st.dark.get() { "☀ Thème clair" } else { "☾ Thème sombre" }}
        </button>
    }
    .into_any()
}

/// Fichier › Mes scénarios: those on the account and those this browser
/// opened, in one list.
pub fn mine(st: State) -> impl IntoView {
    let on_account = LocalResource::new(link::mine);
    let signed_out = move || st.me.get().flatten() == Some(None);
    let rows = move || {
        let mut list: Vec<(String, String)> = on_account.get().unwrap_or_default();
        for l in storage::links() {
            if !list.iter().any(|(id, _)| *id == l.id) {
                list.push((l.id, l.title));
            }
        }
        if list.is_empty() {
            return view! { <p class="hint">"Aucun encore : [Sauvegarder] en haut d'un scénario le range ici."</p> }
                .into_any();
        }
        list.into_iter()
            .map(|(id, title)| {
                let here = st.link == Some(id.as_str());
                let title = if title.trim().is_empty() { "Sans titre".to_string() } else { title };
                view! { <a class="row link" class:sel=here href=format!("/{id}")><span class="label">{title}</span></a> }
            })
            .collect_view()
            .into_any()
    };
    view! {
        <section>
            {move || signed_out().then(|| view! {
                <div class="kept">
                    <a class="btn" href=link::sign_in_url()>"Se connecter"</a>
                    <span class="hint">"pour retrouver tes scénarios sur tous tes appareils"</span>
                </div>
            })}
            <div class="tree">{rows}</div>
        </section>
    }
}

fn row(st: State, n: Live) -> impl IntoView {
    let (id, level) = (n.id, n.level);
    let act = level == Level::Act;
    let class = move || {
        let mut class = String::from(if act { "row heading" } else { "row link" });
        if st.is_selected(id) {
            class.push_str(" sel");
        }
        if !act && st.holds_lit(id) {
            class.push_str(" hl");
        }
        if !act && st.scene_warns(id) {
            class.push_str(" warns");
        }
        class.push_str(dnd::class(st, id));
        class
    };
    let label = move || st.story.with(|s| s.label(id));
    let number = move || match act {
        true if !scenar::model::restates(&n.label, &label()) => format!("{} · ", n.label),
        _ => String::new(),
    };
    let open = move |_| {
        st.close_popup();
        st.reveal(id);
    };
    view! {
        <div
            class=class
            draggable="true"
            on:click=open
            on:dragstart=move |ev| dnd::start(st, id, &ev)
            on:dragover=move |ev| dnd::over(st, id, &ev)
            on:drop=move |ev| dnd::drop(st, &ev)
            on:dragend=move |_| dnd::end(st)
        >
            {(!act).then(|| color(st, id))}
            <span class="label">{number}{label}{(!act).then(|| summary(st, id))}</span>
            {more(st, id)}
        </div>
    }
}
