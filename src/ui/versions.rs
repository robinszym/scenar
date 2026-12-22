//! The Versions tab: keep the story as it stands, as a commit, see the
//! versions kept, and set the script against one of them; the bar beside
//! each beat changed since says so, and opens on what changed.

use leptos::prelude::*;
use scenar::diff::{self, Change, Part};

use scenar::model::{Branch, Story};

use crate::state::State;
use crate::storage;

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

/// The Historique tab: keep the story as a new version, and the versions
/// kept, each opening in place of the draft.
#[component]
pub fn History() -> impl IntoView {
    let st = expect_context::<State>();
    if st.reader {
        return view! { <p class="hint">"Les versions sont à qui écrit le scénario."</p> }.into_any();
    }
    if st.link.is_none() {
        return view! { <p class="hint">"Sauve le scénario (Fichier › Ouvrir) pour en garder des versions."</p> }
            .into_any();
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
        let on = st.open_version.get();
        st.versions
            .get()
            .into_iter()
            .rev()
            .map(|v| {
                let n = v.n;
                let title = if v.name.is_empty() { "Sans nom".to_string() } else { v.name.clone() };
                let by = if v.by.is_empty() { String::new() } else { format!(" · {}", v.by) };
                view! {
                    <button class="row link version" class:sel=on == Some(n) title="Ouvrir cette version, en lecture"
                        on:click=move |_| st.open_version.set(Some(n))>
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

/// Locking the pages, for a production: their numbers hold from then on,
/// and what is revised since is starred in the PDF.
pub fn lock(st: State) -> impl IntoView {
    let locked = move || st.story.with(|s| s.lock.as_ref().map(|l| l.version));
    let unlock = move |_| {
        if storage::confirm("Déverrouiller les pages ? Elles seront renumérotées 1, 2, 3…") {
            st.edit(|s| s.lock = None);
        }
    };
    view! {
        <section>
            {move || match locked() {
                None => view! {
                    <p class="hint">"Une fois le tournage préparé, verrouille les pages : chacune garde son numéro, ce qui s'ajoute va sur des pages 12A, 12B, et les révisions sont marquées d'une * dans le PDF."</p>
                    <button class="btn" on:click=move |_| st.lock_pages()>"Verrouiller les pages"</button>
                }.into_any(),
                Some(v) => view! {
                    <p class="hint">{format!("Pages verrouillées depuis v{v} : les révisions depuis sont marquées d'une * dans le PDF.")}</p>
                    <button class="btn" on:click=unlock>"Déverrouiller"</button>
                }.into_any(),
            }}
        </section>
    }
}

/// The branches: choices of variants kept under a name, to look at or to
/// adopt, and the choice made now, to keep as one.
pub fn branches(st: State) -> impl IntoView {
    let picks = Memo::new(move |_| st.story.with(Story::picks));
    let rows = move || {
        st.story.with(|s| s.branches.clone()).into_iter().map(|b| {
            let (id, chosen) = (b.id, b.picks.clone());
            let on = move || picks.with(|p| chosen.iter().all(|c| p.contains(c)));
            let (see, keep) = (b.picks.clone(), b.picks.clone());
            view! {
                <div class="kept branch" class:sel=on>
                    <input class="title name" prop:value=b.name aria-label="Nom de la branche" on:change=move |ev| {
                        let name = event_target_value(&ev);
                        st.edit(|s| s.branches.iter_mut().filter(|b| b.id == id).for_each(|b| b.name = name.trim().into()));
                    }/>
                    <button class="btn" title="Montrer ses variantes dans le scénario"
                        on:click=move |_| st.edit(|s| s.show_branch(&see))>"Voir"</button>
                    <button class="btn" title="Garder ses variantes pour de bon, supprimer les autres" on:click=move |_| {
                        if storage::confirm("Adopter cette branche ? Ses variantes deviennent les scènes, les autres variantes de ces scènes sont supprimées.") {
                            st.edit(|s| s.adopt(&keep));
                        }
                    }>"Adopter"</button>
                    <button class="btn" title="Oublier cette branche (les variantes restent)"
                        on:click=move |_| st.edit(|s| s.branches.retain(|b| b.id != id))>"×"</button>
                </div>
            }
        }).collect_view()
    };
    let keep = move |_| {
        st.edit(|s| {
            let name = format!("Branche {}", s.branches.len() + 1);
            s.branches.push(Branch { id: fastrand::u64(1..1 << 53), name, picks: s.picks() });
        });
    };
    let kept = move || st.story.with(|s| s.branches.iter().any(|b| b.picks == picks.get()));
    view! {
        <section>
            {move || picks.with(Vec::is_empty).then(|| view! {
                <p class="hint">"Une branche garde un choix de variantes à travers le scénario. Crée une variante d'une scène depuis son menu ⋯ : elle fait aussi une branche."</p>
            })}
            {rows}
            {move || (!picks.with(Vec::is_empty) && !kept()).then(|| view! {
                <button class="btn" on:click=keep>"Garder le choix actuel comme branche"</button>
            })}
        </section>
    }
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

/// Above the page, on a story's link: the draft, then the versions, newest
/// first, each opening in place of the draft, and one to make.
pub fn tab_bar(st: State) -> impl IntoView {
    move || {
        (st.link.is_some() && !st.reader).then(|| {
            let draft = move || {
                let n = st.changes.with(|c| c.count());
                if n > 0 { format!("Brouillon · {n}") } else { "Brouillon".to_string() }
            };
            let tabs = move || {
                st.versions
                    .get()
                    .into_iter()
                    .rev()
                    .map(|v| {
                        let n = v.n;
                        let title = if v.name.is_empty() { format!("v{n}") } else { format!("v{n} · {}", v.name) };
                        view! {
                            <button class="vtab" class:on=move || st.open_version.get() == Some(n) title=title
                                on:click=move |_| st.open_version.set(Some(n))>{format!("v{n}")}</button>
                        }
                    })
                    .collect_view()
            };
            view! {
                <nav class="vtabs" aria-label="Versions">
                    <button class="vtab draft" class:on=move || st.open_version.get().is_none()
                        on:click=move |_| st.open_version.set(None)>{draft}</button>
                    {tabs}
                    <button class="btn" title="Garder le scénario tel qu'il est comme nouvelle version"
                        on:click=move |_| st.save_version(String::new())>"+ version"</button>
                </nav>
            }
        })
    }
}

/// The version open, read only, set side by side against another: before
/// on the left, after on the right, as GitHub shows a commit. No colour:
/// what went is grey and struck, what came is in ink with a + in the margin.
#[component]
pub fn Opened(n: u32) -> impl IntoView {
    let st = expect_context::<State>();
    let Some(id) = st.link else { return ().into_any() };
    let base = RwSignal::new(st.versions.with_untracked(|l| l.iter().rev().map(|v| v.n).find(|&m| m < n)));
    let texts = LocalResource::new(move || {
        let base = base.get();
        async move {
            let now = crate::link::version(id, n).await?;
            let then = match base {
                Some(m) => Some(crate::link::version(id, m).await?),
                None => None,
            };
            let text = |s: &Story| scenar::fountain::to_fountain(s);
            Some((then.as_ref().map(text), text(&now)))
        }
    });
    let meta = move || {
        st.versions.with(|l| l.iter().find(|v| v.n == n).cloned()).map(|v| {
            let name = if v.name.is_empty() { String::new() } else { format!(" « {} »", v.name) };
            let by = if v.by.is_empty() { String::new() } else { format!(" · {}", v.by) };
            format!("Version {n}{name} · {}{by} · lecture seule", super::comments::when(v.at))
        })
    };
    let options = move || {
        st.versions
            .get()
            .into_iter()
            .rev()
            .filter(|v| v.n != n)
            .map(|v| view! { <option value=v.n.to_string() selected=move || base.get() == Some(v.n)>{format!("v{}", v.n)}</option> })
            .collect_view()
    };
    let rows = move || {
        let Some(Some((then, now))) = texts.get() else {
            return view! { <p class="hint">"Chargement…"</p> }.into_any();
        };
        let rows = match then {
            Some(then) => diff::rows(&then, &now),
            None => now.lines().map(|l| diff::Row::Same(l.to_string())).collect(),
        };
        rows.into_iter()
            .map(|r| match r {
                diff::Row::Same(t) => view! {
                    <div class="drow same"><div class="l">{t.clone()}</div><div class="r">{t}</div></div>
                }
                .into_any(),
                diff::Row::Changed(l, r) => {
                    let (no_l, no_r) = (l.is_none(), r.is_none());
                    view! {
                        <div class="drow changed">
                            <del class="l" class:empty=no_l>{l}</del>
                            <ins class="r" class:empty=no_r>{r}</ins>
                        </div>
                    }
                    .into_any()
                }
            })
            .collect_view()
            .into_any()
    };
    view! {
        <div class="opened">
            <div class="opened-head">
                <span class="hint">{meta}</span>
                <label class="hint">"Comparée à "
                    <select class="pick" on:change=move |ev| base.set(event_target_value(&ev).parse().ok())>
                        <option value="" selected=move || base.get().is_none()>"rien (la lire seule)"</option>
                        {options}
                    </select>
                </label>
                <button class="btn" on:click=move |_| st.open_version.set(None)>"Revenir au brouillon"</button>
            </div>
            <div class="diff" class:single=move || base.get().is_none()>
                {move || base.get().map(|m| view! { <div class="drow legend"><div class="l">{format!("v{m}")}</div><div class="r">{format!("v{n}")}</div></div> })}
                {rows}
            </div>
        </div>
    }
    .into_any()
}
