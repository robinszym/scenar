//! The Versions tab: keep the story as it stands, as a commit, see the
//! versions kept, and set the script against one of them; the bar beside
//! each beat changed since says so, and opens on what changed.

use leptos::prelude::*;
use scenar::diff::{self, Change, Part};

use crate::state::State;

/// How many beats changed before the tab asks for a version.
const NUDGE: usize = 8;

/// Beside the tab's name: how many beats changed since the version the
/// script is set against, in the accent once it is time to keep a new one.
pub fn badge(st: State) -> impl IntoView {
    let since = move || st.changes.with(|c| c.count());
    let none = move || st.link.is_some() && !st.reader && st.versions.with(Vec::is_empty);
    move || {
        let n = since();
        (n > 0 || none()).then(|| {
            let text = if none() { "à créer".to_string() } else { n.to_string() };
            view! { <span class="badge" class:nudge=move || none() || (since() >= NUDGE)>{text}</span> }
        })
    }
}

#[component]
pub fn Versions() -> impl IntoView {
    let st = expect_context::<State>();
    if st.reader {
        return view! { <p class="hint">"Les versions sont à qui écrit le scénario."</p> }.into_any();
    }
    if st.link.is_none() {
        return view! { <p class="hint">"Sauve le scénario (Fichier) pour en garder des versions."</p> }.into_any();
    }
    let name = RwSignal::new(String::new());
    let save = move || {
        st.save_version(name.get_untracked());
        name.set(String::new());
    };
    let state = move || {
        let n = st.changes.with(|c| c.count());
        match st.against.get() {
            None => "Aucune version encore : la première garde le scénario tel qu'il est.".to_string(),
            Some((v, _)) if n == 0 => format!("Rien de changé depuis v{}.", v.n),
            Some((v, _)) => format!("{n} beat{} changé{} depuis v{}.", plural(n), plural(n), v.n),
        }
    };
    let rows = move || {
        let on = st.against.with(|a| a.as_ref().map(|(v, _)| v.n));
        st.versions
            .get()
            .into_iter()
            .rev()
            .map(|v| {
                let n = v.n;
                let title = if v.name.is_empty() { "Sans nom".to_string() } else { v.name.clone() };
                let by = if v.by.is_empty() { String::new() } else { format!(" · {}", v.by) };
                view! {
                    <button class="row link version" class:sel=on == Some(n) title="Comparer le scénario à cette version"
                        on:click=move |_| st.compare(v.clone())>
                        <span class="number">{format!("v{n}")}</span>
                        <span class="label">{title}</span>
                        <span class="mute">{super::comments::when(v.at)}{by}</span>
                    </button>
                }
            })
            .collect_view()
    };
    let gone = move || {
        st.changes.with(|c| c.removed.get(&None).cloned()).map(|texts| {
            view! { <p class="hint">"Supprimés avant le premier beat : "</p> {texts.into_iter().map(|t| view! { <del class="was">{t}</del> }).collect_view()} }
        })
    };
    view! {
        <section>
            <h3 class="heading">"Nouvelle version"</h3>
            <p class="hint">{state}</p>
            <div class="kept">
                <input class="title name" placeholder="Ce qui a changé" prop:value=name
                    on:input=move |ev| name.set(event_target_value(&ev))
                    on:keydown=move |ev| if ev.key() == "Enter" { save() }/>
                <button class="btn" on:click=move |_| save()>"Créer"</button>
            </div>
            {gone}
        </section>
        <section>
            <h3 class="heading">"Versions"</h3>
            <div class="tree">{rows}</div>
        </section>
    }
    .into_any()
}

fn plural(n: usize) -> &'static str {
    if n > 1 { "s" } else { "" }
}

/// The bar beside the beat `id` if it changed since the version the script
/// is set against, and what changed once it is opened.
pub fn bar(st: State, id: u64, open: RwSignal<bool>) -> impl IntoView {
    move || {
        let change = st.changes.with(|c| c.beats.get(&id).map(|c| matches!(c, Change::Added)))?;
        let class = if change { "change added" } else { "change changed" };
        Some(view! {
            <button class=class class:on=open title="Ce qui a changé depuis la version"
                on:click=move |ev| { ev.stop_propagation(); open.update(|o| *o = !*o) }></button>
        })
    }
}

/// What changed in the beat `id`, word by word, and the beats gone after it.
pub fn what_changed(st: State, id: u64, open: RwSignal<bool>) -> impl IntoView {
    let shown = move || {
        open.get().then(|| {
            let change = st.changes.with(|c| c.beats.get(&id).cloned())?;
            let v = st.against.with(|a| a.as_ref().map_or(0, |(v, _)| v.n));
            Some(match change {
                Change::Added => view! { <div class="was">{format!("Nouveau depuis v{v}.")}</div> }.into_any(),
                Change::Changed(then) => {
                    let now = st.story.with(|s| s.find(id).map(|n| n.text.clone()).unwrap_or_default());
                    let parts = diff::words(&then, &now).into_iter().map(|(p, t)| match p {
                        Part::Same => view! { <span>{t}</span> }.into_any(),
                        Part::Gone => view! { <del>{t}</del> }.into_any(),
                        Part::New => view! { <ins>{t}</ins> }.into_any(),
                    });
                    view! { <div class="was" title=format!("Depuis v{v}")>{parts.collect_view()}</div> }.into_any()
                }
            })
        })
    };
    let gone = move || {
        let texts = st.changes.with(|c| c.removed.get(&Some(id)).cloned())?;
        let n = texts.len();
        let folded = RwSignal::new(true);
        Some(view! {
            <div class="gone">
                <button class="at" on:click=move |ev| { ev.stop_propagation(); folded.update(|f| *f = !*f) }>
                    {format!("− {n} beat{} supprimé{}", plural(n), plural(n))}
                </button>
                {move || (!folded.get()).then(|| texts.iter().map(|t| view! { <del class="was">{t.clone()}</del> }).collect_view())}
            </div>
        })
    };
    view! { {shown} {gone} }
}
