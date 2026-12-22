//! Comments, as in Google Docs: a passage selected in a beat, a comment on
//! it in the margin across from it, a thread of replies, and a resolve
//! that takes it out of the margin. The tab lists them all.

use std::time::Duration;

use leptos::prelude::*;
use scenar::model::{Level, Review};
use wasm_bindgen::JsCast;

use super::tools::{area, current, document};
use crate::link::{self, byte_of};
use crate::state::{State, Tab};
use crate::storage;

/// The name the comments are signed with.
fn author() -> String {
    Some(storage::name()).filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "Anonyme".into())
}

/// `at`, milliseconds since the epoch, as `20 nov., 14:05`.
pub(super) fn when(at: f64) -> String {
    let date = js_sys::Date::new(&at.into());
    let options = js_sys::Object::new();
    for (k, v) in [("day", "numeric"), ("month", "short"), ("hour", "2-digit"), ("minute", "2-digit")] {
        _ = js_sys::Reflect::set(&options, &k.into(), &v.into());
    }
    date.to_locale_string("fr-FR", &options).into()
}

/// Starts a comment on the passage selected in the beat the reader is in,
/// or on the whole beat when nothing is selected.
pub fn start(st: State) {
    let Some(beat) = current(st, Level::Beat) else { return };
    let text = st.story.with_untracked(|s| s.find(beat).map(|n| n.text.clone())).unwrap_or_default();
    let (from, to) = area(beat)
        .and_then(|el| Some((el.selection_start().ok()??, el.selection_end().ok()??)))
        .map(|(a, b)| (byte_of(&text, a), byte_of(&text, b)))
        .filter(|(a, b)| a < b)
        .unwrap_or((0, text.len()));
    st.close_popup();
    st.active.set(None);
    st.drafting.set(Some((beat, from, to)));
    st.show_tab(Tab::Reviews);
    set_timeout(
        || {
            let draft = document().query_selector(".comment.draft textarea").ok().flatten();
            if let Some(el) = draft.and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) {
                _ = el.focus();
            }
        },
        Duration::from_millis(60),
    );
}

/// Opens the comment whose passage holds the caret of the beat `id`, or
/// closes the one open when none does.
pub fn at_caret(st: State, id: u64) {
    let Some(el) = area(id) else { return };
    let Some(unit) = el.selection_start().ok().flatten() else { return };
    let byte = byte_of(&el.value(), unit);
    let hit = st.story.with_untracked(|s| {
        s.reviews
            .iter()
            .filter(|r| {
                r.beat == id && r.reply_to.is_none() && !r.done && r.from <= byte && byte <= r.to && r.from < r.to
            })
            .min_by_key(|r| r.to - r.from)
            .map(|r| r.id)
    });
    st.active.set(hit);
    if hit.is_some() {
        st.show_tab(Tab::Reviews);
    }
}

/// The passages commented in the beat `id`, open comments only, each with
/// whether it is the comment opened.
pub fn spans(st: State, id: u64) -> Vec<(std::ops::Range<usize>, bool)> {
    let active = st.active.get();
    let draft = st.drafting.get().filter(|d| d.0 == id).map(|(_, a, b)| (a..b, true));
    st.story.with(|s| {
        s.reviews
            .iter()
            .filter(|r| r.beat == id && r.reply_to.is_none() && !r.done && r.from < r.to)
            .map(|r| (r.from..r.to, active == Some(r.id)))
            .chain(draft)
            .collect()
    })
}

/// A text field and its button, sending what is typed to `send`; ⌘↩ sends
/// too, Escape gives up.
fn compose(
    placeholder: &'static str,
    label: &'static str,
    send: impl Fn(String) + Copy + 'static,
    cancel: impl Fn() + Copy + 'static,
) -> impl IntoView {
    let text = RwSignal::new(String::new());
    let go = move || {
        let t = text.get_untracked().trim().to_string();
        if !t.is_empty() {
            send(t);
            text.set(String::new());
        }
    };
    view! {
        <textarea rows="2" placeholder=placeholder
            prop:value=move || text.get()
            on:input=move |ev| text.set(event_target_value(&ev))
            on:click=|ev| ev.stop_propagation()
            on:keydown=move |ev| {
                ev.stop_propagation();
                if ev.key() == "Enter" && (ev.meta_key() || ev.ctrl_key()) {
                    ev.prevent_default();
                    go();
                } else if ev.key() == "Escape" {
                    cancel();
                }
            }
        ></textarea>
        <div class="comment-actions">
            <button class="btn" on:click=move |ev| { ev.stop_propagation(); go(); }>{label}</button>
            <button class="at" on:click=move |ev| { ev.stop_propagation(); cancel(); }>"Annuler"</button>
        </div>
    }
}

/// The comment being written, if one is.
fn draft(st: State) -> impl IntoView {
    move || {
        let (beat, from, to) = st.drafting.get()?;
        let quote = st.story.with_untracked(|s| s.find(beat).map(|n| n.text.get(from..to).unwrap_or("").to_string()));
        let send = move |text: String| {
            let review = Review::new(beat, from, to, &author(), &text, js_sys::Date::now());
            let id = review.id;
            st.edit(|s| s.reviews.push(review));
            st.drafting.set(None);
            st.active.set(Some(id));
        };
        Some(view! {
            <div class="comment draft on" on:click=|ev| ev.stop_propagation()>
                <div class="comment-head">{name_field()}</div>
                <q>{quote}</q>
                {compose("Commentaire…", "Commenter", send, move || st.drafting.set(None))}
            </div>
        })
    }
}

/// The comment `id` and its replies; `jump` when it stands in the list of
/// the tab, where a click goes to its passage.
#[component]
pub fn Card(id: u64, #[prop(optional)] jump: bool) -> impl IntoView {
    let st = expect_context::<State>();
    let thread = Memo::new(move |_| {
        st.story.with(|s| {
            let head = s.reviews.iter().find(|r| r.id == id).cloned();
            let quote =
                head.as_ref().and_then(|r| s.find(r.beat).and_then(|n| n.text.get(r.from..r.to)).map(str::to_string));
            let replies: Vec<Review> = s.reviews.iter().filter(|r| r.reply_to == Some(id)).cloned().collect();
            (head, quote.unwrap_or_default(), replies)
        })
    });
    let on = move || st.active.get() == Some(id);
    let open = move |ev: web_sys::MouseEvent| {
        ev.stop_propagation();
        st.active.set(Some(id));
        if jump && let Some(beat) = thread.with_untracked(|t| t.0.as_ref().map(|r| r.beat)) {
            st.close_popup();
            st.reveal(beat);
        }
    };
    let resolve = move |ev: web_sys::MouseEvent| {
        ev.stop_propagation();
        st.edit(|s| s.reviews.iter_mut().filter(|r| r.id == id).for_each(|r| r.done = !r.done));
        st.active.set(None);
    };
    let remove = move |ev: web_sys::MouseEvent| {
        ev.stop_propagation();
        if storage::confirm("Supprimer ce commentaire et ses réponses ?") {
            st.edit(|s| s.reviews.retain(|r| r.id != id && r.reply_to != Some(id)));
        }
    };
    let reply = move |text: String| {
        if let Some(head) = thread.get_untracked().0 {
            let r = Review::reply(&head, &author(), &text, js_sys::Date::now());
            st.edit(|s| s.reviews.push(r));
        }
    };
    move || {
        let (Some(head), quote, replies) = thread.get() else { return None };
        let done = head.done;
        // A reader resolves nothing and deletes only what they wrote.
        let resolves = !st.reader;
        let deletes = !st.reader || head.author == author();
        let replies = replies
            .into_iter()
            .map(|r| {
                view! {
                    <div class="reply">
                        <div class="comment-head"><b>{r.author}</b><span class="mute">{when(r.at)}</span></div>
                        <p>{r.text}</p>
                    </div>
                }
            })
            .collect_view();
        Some(view! {
            <div class="comment" class:on=on class:done=done on:click=open>
                <div class="comment-head">
                    <b>{head.author}</b>
                    <span class="mute">{when(head.at)}</span>
                    {resolves.then(|| view! {
                        <button class="at" title=if done { "Rouvrir" } else { "Résoudre" } on:click=resolve>
                            {if done { "↺" } else { "✓" }}
                        </button>
                    })}
                    {deletes.then(|| view! { <button class="at" title="Supprimer" on:click=remove>"×"</button> })}
                </div>
                {(!quote.is_empty()).then(|| view! { <q>{quote}</q> })}
                <p>{head.text}</p>
                {replies}
                {move || (on() && !done).then(|| compose("Répondre…", "Répondre", reply, move || st.active.set(None)))}
            </div>
        })
    }
}

/// Every comment, in story order: the open ones, then on demand the
/// resolved.
#[component]
pub fn Comments() -> impl IntoView {
    let st = expect_context::<State>();
    let resolved = RwSignal::new(false);
    let list = Memo::new(move |_| {
        let done = resolved.get();
        st.story.with(|s| {
            st.live.with(|l| {
                let rank = |beat: u64| l.iter().position(|n| n.id == beat).unwrap_or(usize::MAX);
                let mut heads: Vec<&Review> =
                    s.reviews.iter().filter(|r| r.reply_to.is_none() && r.done == done).collect();
                heads.sort_by_key(|r| (rank(r.beat), r.from));
                heads.into_iter().map(|r| r.id).collect::<Vec<_>>()
            })
        })
    });
    let counts = move || {
        st.story.with(|s| {
            let heads = s.reviews.iter().filter(|r| r.reply_to.is_none());
            let open = heads.clone().filter(|r| !r.done).count();
            (open, heads.count() - open)
        })
    };
    let tool = super::tools::comment_shortcut();
    view! {
        <p class="mute">
            "Sélectionne un passage, puis « + Commenter » dans la marge, ou "<kbd>{tool}</kbd>"."
        </p>
        <div class="comment-tabs">
            <button class="at" class:sel=move || !resolved.get() on:click=move |_| resolved.set(false)>
                {move || format!("Ouverts ({})", counts().0)}
            </button>
            <button class="at" class:sel=move || resolved.get() on:click=move |_| resolved.set(true)>
                {move || format!("Résolus ({})", counts().1)}
            </button>
        </div>
        {draft(st)}
        {move || list.with(Vec::is_empty).then(|| view! { <p class="empty">"Aucun commentaire."</p> })}
        <For each=move || list.get() key=|id| *id let:c>
            <Card id=c jump=true/>
        </For>
        {feedback(st)}
    }
}

/// What the readers of the review link said, read from the version it
/// opens, oldest first: the comments written there since it was kept, not
/// those it kept from the story; a click goes to the passage in the story as it is,
/// if it is still there.
fn feedback(st: State) -> impl IntoView {
    let fetched = LocalResource::new(move || {
        let at = st.review.get().and_then(|(_, n)| n).zip(st.link);
        async move {
            let (n, id) = at?;
            link::version(id, n).await.map(|story| (n, story))
        }
    });
    let reply = |r: Review| {
        view! {
            <div class="reply">
                <div class="comment-head"><b>{r.author}</b><span class="mute">{when(r.at)}</span></div>
                <p>{r.text}</p>
            </div>
        }
    };
    move || {
        let (n, mut story) = fetched.get().flatten()?;
        let kept = st.versions.with(|l| l.iter().find(|v| v.n == n).map_or(0.0, |v| v.at));
        story.reviews.retain(|r| r.at > kept);
        let heads = story.reviews.iter().filter(|r| r.reply_to.is_none()).cloned().map(|r| {
            let quote = story.find(r.beat).and_then(|b| b.text.get(r.from..r.to)).unwrap_or_default().to_string();
            let replies: Vec<Review> = story.reviews.iter().filter(|x| x.reply_to == Some(r.id)).cloned().collect();
            let beat = r.beat;
            let go = move |_| {
                if st.story.with_untracked(|s| s.find(beat).is_some()) {
                    st.reveal(beat);
                }
            };
            view! {
                <div class="comment" class:done=r.done on:click=go>
                    <div class="comment-head"><b>{r.author}</b><span class="mute">{when(r.at)}</span></div>
                    {(!quote.is_empty()).then(|| view! { <q>{quote}</q> })}
                    <p>{r.text}</p>
                    {replies.into_iter().map(reply).collect_view()}
                </div>
            }
        });
        let heads = heads.collect_view();
        Some(view! {
            <h3 class="heading feedback">{format!("Retours sur la version {n}")}</h3>
            {move || story.reviews.is_empty().then(|| view! { <p class="empty">"Aucun retour encore."</p> })}
            {heads}
        })
    }
}

/// The name comments are signed with, to type when there is none yet;
/// otherwise the name, a click away from changing it.
fn name_field() -> impl IntoView {
    let name = RwSignal::new(storage::name());
    view! {
        <input class="who" placeholder="Ton nom" aria-label="Ton nom, qui signe tes commentaires"
            prop:value=move || name.get()
            on:click=|ev| ev.stop_propagation()
            on:keydown=|ev| ev.stop_propagation()
            on:change=move |ev| {
                let n = event_target_value(&ev).trim().to_string();
                name.set(n.clone());
                link::set_name(n);
            }/>
    }
}

/// The open comments, a count beside Commentaires in the menu.
pub fn badge(st: State) -> impl IntoView {
    move || {
        let n = st.story.with(|s| s.reviews.iter().filter(|r| r.reply_to.is_none() && !r.done).count());
        (n > 0).then(|| view! { <span class="badge">{n}</span> })
    }
}

/// How many comments and replies the one here wrote, by their name.
pub fn mine(st: State) -> usize {
    let me = author();
    st.story.with(|s| s.reviews.iter().filter(|r| r.author == me).count())
}

/// On a review link, above the page: what is read, who comments, and how.
pub fn bar(st: State) -> impl IntoView {
    st.reader.then(|| {
        let what = move || match st.reading.get() {
            Some(v) => format!(
                "Relecture de la v{}{} · {}",
                v.n,
                if v.name.is_empty() { String::new() } else { format!(" « {} »", v.name) },
                when(v.at)
            ),
            None => "Relecture".to_string(),
        };
        let tool = super::tools::comment_shortcut();
        view! {
            <div class="review-bar">
                <b>{what}</b>
                <span class="mute">"Sélectionne un passage, puis « + Commenter » ou "<kbd>{tool}</kbd>". Tout est enregistré au fil de l'eau."</span>
                {compare(st)}
                <label class="mute">"Signé "{name_field()}</label>
            </div>
        }
    })
}

/// The versions before the one read, each a reference for the green
/// bars: a click changes what the text is set against, never the text.
fn compare(st: State) -> impl IntoView {
    move || {
        let list = st.versions.get();
        (!list.is_empty()).then(|| {
            let base = move || st.against.with(|a| a.as_ref().map(|(v, _)| v.n));
            let chips = list
                .into_iter()
                .rev()
                .map(|v| {
                    let n = v.n;
                    let title = if v.name.is_empty() { format!("v{n}") } else { format!("v{n} · {}", v.name) };
                    view! {
                        <button class="vtab" class:on=move || base() == Some(n) title=title
                            on:click=move |_| st.compare(v.clone())>{format!("v{n}")}</button>
                    }
                })
                .collect_view();
            view! {
                <span class="compare mute">
                    "Changements depuis "
                    {chips}
                    <button class="vtab" class:on=move || base().is_none() title="Ne plus marquer les changements"
                        on:click=move |_| st.against.set(None)>"aucune"</button>
                </span>
            }
        })
    }
}
