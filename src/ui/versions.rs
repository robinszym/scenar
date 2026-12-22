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
        return view! { <p class="hint">"Écris d'abord quelque chose : tu pourras en garder des versions."</p> }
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
    // The history as git draws it: one line, the draft on top, then each
    // version, newest first; the one the changes are counted from is marked.
    let rows = move || {
        let base = st.against.with(|a| a.as_ref().map(|(v, _)| v.n));
        st.versions
            .get()
            .into_iter()
            .rev()
            .map(|v| {
                let n = v.n;
                let title = if v.name.is_empty() { "Sans nom".to_string() } else { v.name.clone() };
                let by = if v.by.is_empty() { String::new() } else { format!(" · {}", v.by) };
                let fork = move |_| {
                    if storage::confirm(&format!(
                        "Créer une version alternative à partir de v{n} ? C'est un autre scénario, sur son propre lien, qui part de cette version. Celui-ci ne change pas."
                    )) {
                        st.fork(n);
                    }
                };
                view! {
                    <li class="node" class:base=base == Some(n) class:sel=move || st.open_version.get() == Some(n)>
                        <div class="commit">
                            <span class="number">{format!("v{n}")}</span>
                            <span class="label">{title}</span>
                        </div>
                        <div class="mute">
                            {super::comments::when(v.at)}{by}
                            {(base == Some(n)).then(|| view! { <span class="tag">"changements depuis ici"</span> })}
                        </div>
                        <div class="actions">
                            <button class="btn" title="La lire, comparée à la précédente"
                                on:click=move |_| st.open_version.set(Some(n))>"Ouvrir"</button>
                            <button class="btn" title="Un autre scénario, sur son propre lien, qui part de cette version" on:click=fork>"Version alternative"</button>
                        </div>
                    </li>
                }
            })
            .collect_view()
    };
    let draft = move || {
        let (v, n) = (st.next_version(), st.changes.with(|c| c.count()));
        match n {
            0 => format!("v{v} en cours · rien de changé"),
            n => format!("v{v} en cours · {n} changement{}", plural(n)),
        }
    };
    let gone = move || {
        st.changes.with(|c| c.removed.get(&None).cloned()).map(|texts| {
            view! { <p class="hint">"Supprimés avant le premier beat : "</p> {texts.into_iter().map(|t| view! { <del class="was">{t}</del> }).collect_view()} }
        })
    };
    view! {
        <section>
            <h3 class="heading">{move || format!("Créer la v{}", st.next_version())}</h3>
            <p class="hint">{state}</p>
            <div class="kept">
                <input class="title name" placeholder="Ce qui a changé (facultatif)" prop:value=name
                    on:input=move |ev| name.set(event_target_value(&ev))
                    on:keydown=move |ev| if ev.key() == "Enter" { save() }/>
                <button class="btn" on:click=move |_| save()>{move || format!("Créer la v{}", st.next_version())}</button>
            </div>
            {gone}
        </section>
        <section>
            <h3 class="heading">"Versions"</h3>
            <ol class="graph">
                <li class="node draft" class:sel=move || st.open_version.get().is_none()>
                    <button class="commit" on:click=move |_| st.open_version.set(None)><span class="label">{draft}</span></button>
                </li>
                {rows}
            </ol>
        </section>
    }
    .into_any()
}

/// Versions › Réglages: the version the green margins count the changes
/// from.
pub fn settings(st: State) -> impl IntoView {
    if st.link.is_none() || st.reader {
        return view! { <p class="hint">"Les réglages des versions sont à qui écrit le scénario, une fois sauvé."</p> }
            .into_any();
    }
    let base = move || st.against.with(|a| a.as_ref().map(|(v, _)| v.n));
    let pick = move |ev: leptos::ev::Event| {
        let n: Option<u32> = event_target_value(&ev).parse().ok();
        if let Some(v) = n.and_then(|n| st.versions.with_untracked(|l| l.iter().find(|v| v.n == n).cloned())) {
            st.compare(v);
        }
    };
    let options = move || {
        let last = st.versions.with(|l| l.last().map(|v| v.n));
        st.versions
            .get()
            .into_iter()
            .rev()
            .map(|v| {
                let mut label = if v.name.is_empty() { format!("v{}", v.n) } else { format!("v{} · {}", v.n, v.name) };
                if Some(v.n) == last {
                    label.push_str(" (la dernière)");
                }
                view! { <option value=v.n.to_string() selected=move || base() == Some(v.n)>{label}</option> }
            })
            .collect_view()
    };
    view! {
        <section>
            <h3 class="heading">"Montrer les changements depuis"</h3>
            {move || if st.versions.with(Vec::is_empty) {
                view! { <p class="hint">"Crée une première version : les changements se comptent à partir d'elle."</p> }.into_any()
            } else {
                view! {
                    <div class="kept">
                        <select class="pick" on:change=pick>{options}</select>
                        <span class="hint">"Chaque beat changé depuis cette version a une marge verte ; un clic dessus montre ce qui a changé."</span>
                    </div>
                }.into_any()
            }}
        </section>
    }
    .into_any()
}

/// Locking the numbers, for a production: those of the pages and the scenes
/// hold from then on, and what is revised since is starred in the PDF, on
/// pages in the colour of the revision.
pub fn lock(st: State) -> impl IntoView {
    let locked = move || st.story.with(|s| s.lock.as_ref().map(|l| (l.version, l.revision(0).0, l.revision(1).0)));
    let unlock = move |_| {
        if storage::confirm("Libérer les numéros ? Pages et scènes seront renumérotées 1, 2, 3…") {
            st.edit(|s| s.lock = None);
        }
    };
    let next = move |name: &'static str| {
        if storage::confirm(&format!(
            "Clore la révision {name} ? Exporte d'abord son PDF : ses marques s'effacent ensuite."
        )) {
            st.next_revision();
        }
    };
    view! {
        <section>
            {move || match locked() {
                None => view! {
                    <p class="hint">"Pour un tournage : chaque page et chaque scène garde son numéro. Ce qui s'ajoute devient 12A ou 28A, une scène retirée reste indiquée « supprimée »."</p>
                    <button class="btn" on:click=move |_| st.lock_pages()>"Figer les numéros"</button>
                }.into_any(),
                Some((v, now, after)) => view! {
                    <p><b>{format!("Révision {now} en cours")}</b></p>
                    <p class="hint">{format!("Dans le PDF, ce qui a changé depuis v{v} est marqué d'une *, sur des pages de cette couleur.")}</p>
                    <div class="actions">
                        <button class="btn" on:click=move |_| st.export_pdf(None)>"PDF"</button>
                        <button class="btn" on:click=move |_| next(now)>{format!("Passer à la révision {after}")}</button>
                        <button class="btn" on:click=unlock>"Libérer les numéros"</button>
                    </div>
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

/// `then` turned into `now`, word by word: what went struck, what came
/// in green.
pub(super) fn words(then: &str, now: &str) -> impl IntoView + use<> {
    diff::words(then, now)
        .into_iter()
        .map(|(p, t)| match p {
            Part::Same => view! { <span>{t}</span> }.into_any(),
            Part::Gone => view! { <del>{t}</del> }.into_any(),
            Part::New => view! { <ins>{t}</ins> }.into_any(),
        })
        .collect_view()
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
                    view! { <div class="was" title=format!("Depuis v{v}")>{words(&then, &now)}</div> }.into_any()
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

/// Above the page, on a story's link: the version being written, then the
/// versions kept, newest first, each opening in its place.
pub fn tab_bar(st: State) -> impl IntoView {
    move || {
        (st.link.is_some() && !st.reader).then(|| {
            let draft = move || {
                let (v, n) = (st.next_version(), st.changes.with(|c| c.count()));
                if n > 0 { format!("v{v} en cours · {n}") } else { format!("v{v} en cours") }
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
                <button class="btn" on:click=move |_| st.open_version.set(None)>{move || format!("Revenir à la v{} en cours", st.next_version())}</button>
            </div>
            <div class="diff" class:single=move || base.get().is_none()>
                {move || base.get().map(|m| view! { <div class="drow legend"><div class="l">{format!("v{m}")}</div><div class="r">{format!("v{n}")}</div></div> })}
                {rows}
            </div>
        </div>
    }
    .into_any()
}
