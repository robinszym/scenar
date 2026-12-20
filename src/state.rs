//! The state the whole page shares, and the actions that change the story
//! with the confirmations they need.

use leptos::prelude::*;
use scenar::engine::{self, Analysis, Dependency, Kind, Position, Rule};
use scenar::model::{Level, Live, Side, Story};
use scenar::shared::{Field, Shared, Splice};

use crate::link::{self, Peer, Sync, Version};
use crate::storage;
use scenar::diff::{self, Changes};

/// Something that opens on a click, over the page, and closes on a click
/// outside it or on Escape: nothing ever unfolds in place.
#[derive(Clone, Copy, PartialEq)]
pub enum Popup {
    /// The actions on a block.
    Menu(u64),
    Bin,
    /// The panel, where no column shows it.
    Panel,
    /// The timeline, where no column shows it.
    Timeline,
}

/// The tabs of the panel.
#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    /// The elements and the warnings.
    Elements,
    Insert,
    Cast,
    Length,
    Reviews,
    Versions,
    File,
}

impl Tab {
    pub const ALL: [Tab; 7] =
        [Tab::Elements, Tab::Insert, Tab::Cast, Tab::Length, Tab::Reviews, Tab::Versions, Tab::File];

    pub fn name(self) -> &'static str {
        match self {
            Tab::Elements => "Éléments",
            Tab::Insert => "Insérer",
            Tab::Cast => "Personnages",
            Tab::Length => "Durée",
            Tab::Reviews => "Commentaires",
            Tab::Versions => "Versions",
            Tab::File => "Fichier",
        }
    }
}

/// The box, in viewport pixels, of what opened a popup.
#[derive(Clone, Copy, PartialEq)]
pub struct Anchor {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Anchor {
    /// The box of the element an event is handled on.
    pub fn of(ev: &web_sys::Event) -> Anchor {
        use wasm_bindgen::JsCast;
        Anchor::around(ev.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()).as_ref())
    }

    /// The box of `el`, or the top left corner of the window.
    pub fn around(el: Option<&web_sys::Element>) -> Anchor {
        el.map(|e| e.get_bounding_client_rect()).map_or(Anchor { left: 0.0, top: 0.0, right: 0.0, bottom: 0.0 }, |r| {
            Anchor { left: r.left(), top: r.top(), right: r.right(), bottom: r.bottom() }
        })
    }
}

/// What the margin says about one element of a beat.
#[derive(Clone, PartialEq)]
pub struct Note {
    /// Index into the analysis' elements.
    pub element: usize,
    pub name: String,
    pub key: String,
    pub kind: Kind,
    /// Where the other end of the dependency is, or the warning that it
    /// breaks; empty for a mention that breaks nothing.
    pub relation: String,
    pub warns: bool,
}

#[derive(Clone, Copy)]
pub struct State {
    /// The story as the document holds it: every change goes to the
    /// document, and the story is read back from it.
    pub story: RwSignal<Story>,
    pub shared: StoredValue<Shared, LocalStorage>,
    /// The id of the shared link the page is on; `None` on the private
    /// draft, which only this browser keeps.
    pub link: Option<&'static str>,
    /// Whether the page is a review link, `link` then its token: the story
    /// is read and commented, nothing else.
    pub reader: bool,
    /// Who signed in: `None` while asking or on a server without accounts,
    /// `Some(None)` when nobody did.
    pub me: LocalResource<Option<Option<String>>>,
    /// Whether the page shows the example, to someone signed out: their
    /// draft stays kept, untouched, for when they sign in.
    pub example: RwSignal<bool>,
    /// The versions kept, oldest first.
    pub versions: RwSignal<Vec<Version>>,
    /// The version the script is set against: the latest, or one chosen.
    pub against: RwSignal<Option<(Version, Story)>>,
    /// What changed since it.
    pub changes: Memo<Changes>,
    pub sync: RwSignal<Sync>,
    /// The others on the link.
    pub peers: RwSignal<Vec<Peer>>,
    /// The block last clicked, or the scene being read, which may have been
    /// archived since.
    pub selected: RwSignal<Option<u64>>,
    /// The scrolling box of the script.
    pub script: NodeRef<leptos::html::Div>,
    /// Until when, in milliseconds since the epoch, scrolling is the page's
    /// own doing, so that what was selected stays selected.
    pub scrolled_by_page_until: RwSignal<f64>,
    /// The key of the element whose occurrences stay lit.
    pub focus: RwSignal<Option<String>>,
    /// The dependency under the pointer, lit while it stays there.
    pub hovered: RwSignal<Option<Dependency>>,
    /// The beat under the pointer, in the script or the frieze.
    pub pointed: RwSignal<Option<u64>>,
    pub popup: RwSignal<Option<(Popup, Anchor)>>,
    /// The tab the panel shows.
    pub tab: RwSignal<Tab>,
    /// The passage a comment is being written on: its beat and bytes.
    pub drafting: RwSignal<Option<(u64, usize, usize)>>,
    /// The comment opened, its passage lit and its replies shown.
    pub active: RwSignal<Option<u64>>,
    pub dark: RwSignal<bool>,
    /// The block being dragged, and where it would land.
    pub drag: RwSignal<Option<u64>>,
    pub drop: RwSignal<Option<(u64, Side)>>,
    pub live: Memo<Vec<Live>>,
    /// The living beats, in the order the engine numbers them.
    pub beats: Memo<Vec<u64>>,
    /// The blocks that open a page of the screenplay, with its number.
    pub pages: Memo<Vec<(u64, usize)>>,
    pub analysis: Memo<Analysis>,
    /// The selection: the selected block if it lives, else the first
    /// scene, then the blocks that hold it, up to its act.
    pub path: Memo<Vec<u64>>,
    /// The occurrences lit, by their position and end: every one of the
    /// focused element, and both ends of the hovered dependency.
    pub lit: Memo<Vec<(Position, usize)>>,
}

impl State {
    pub fn new() -> State {
        let path = storage::path();
        let reader = link::review_in(&path).is_some();
        let link: Option<&'static str> =
            link::id_in(&path).or_else(|| link::review_in(&path)).map(|id| &*Box::leak(id.into_boxed_str()));
        let shared = match link {
            None => Shared::of(&storage::load().unwrap_or_else(scenar::example::kerlaz)),
            Some(id) => {
                let shared = Shared::default();
                if let Some(copy) = storage::copy_of(id) {
                    _ = shared.apply(&copy);
                }
                shared
            }
        };
        let story = RwSignal::new(shared.read());
        let versions = RwSignal::new(Vec::new());
        let against = RwSignal::new(None::<(Version, Story)>);
        let changes = Memo::new(move |_| {
            against.with(|a| a.as_ref().map(|(_, then)| story.with(|now| diff::changes(then, now))).unwrap_or_default())
        });
        let selected = RwSignal::new(None);
        let focus = RwSignal::new(None::<String>);
        let hovered = RwSignal::new(None::<Dependency>);
        let live = Memo::new(move |_| story.with(Story::live));
        let beats: Memo<Vec<u64>> =
            Memo::new(move |_| live.with(|l| l.iter().filter(|n| n.level == Level::Beat).map(|n| n.id).collect()));
        let pages = Memo::new(move |_| {
            story.with(|s| {
                live.with(|l| {
                    scenar::fountain::page_starts(l.iter().filter(|n| n.level != Level::Act).map(|n| {
                        let lines = match n.level {
                            // The heading and the blank line after it, as Durée counts.
                            Level::Scene => 2,
                            _ => s.find(n.id).map_or(1, |b| scenar::fountain::lines(&b.text).0),
                        };
                        (n.id, lines, n.level == Level::Scene)
                    }))
                })
            })
        });
        let analysis = Memo::new(move |_| {
            story.with(|s| {
                beats.with(|b| engine::analyze(b.iter().map(|&id| s.find(id).map_or("", |n| n.text.as_str()))))
            })
        });
        let path = Memo::new(move |_| {
            live.with(|l| {
                let find = |id: u64| l.iter().find(|n| n.id == id);
                let first = || l.iter().find(|n| n.level == Level::Scene);
                let mut node = selected.get().and_then(find).or_else(first);
                let mut path = Vec::new();
                while let Some(n) = node {
                    path.push(n.id);
                    node = n.parent.and_then(find);
                }
                path
            })
        });
        let lit = Memo::new(move |_| {
            let hovered = hovered.get();
            focus.with(|focus| {
                analysis.with(|a| {
                    let mut lit: Vec<(Position, usize)> = a
                        .elements
                        .iter()
                        .enumerate()
                        .flat_map(|(e, el)| {
                            let focused = focus.as_deref() == Some(el.key.as_str());
                            el.occurrences.iter().filter(move |o| {
                                focused
                                    || hovered.is_some_and(|d| d.element == e && (o.at == d.setup || o.at == d.payoff))
                            })
                        })
                        .map(|o| (o.at, o.end))
                        .collect();
                    lit.sort();
                    lit.dedup();
                    lit
                })
            })
        });
        let dark = RwSignal::new(storage::dark());
        let shared = StoredValue::new_local(shared);
        Effect::new(move |_| storage::set_dark(dark.get()));
        let st = State {
            story,
            shared,
            link,
            reader,
            me: LocalResource::new(link::me),
            example: RwSignal::new(false),
            versions,
            against,
            changes,
            sync: RwSignal::new(if link.is_some() { Sync::Connecting } else { Sync::Offline }),
            peers: RwSignal::new(Vec::new()),
            selected,
            script: NodeRef::new(),
            scrolled_by_page_until: RwSignal::new(0.0),
            focus,
            hovered,
            pointed: RwSignal::new(None),
            popup: RwSignal::new(None),
            tab: RwSignal::new(Tab::Elements),
            drafting: RwSignal::new(None),
            active: RwSignal::new(None),
            dark,
            drag: RwSignal::new(None),
            drop: RwSignal::new(None),
            live,
            beats,
            pages,
            analysis,
            path,
            lit,
        };
        match link {
            None => {
                Effect::new(move |_| {
                    if st.me.get().flatten() == Some(None) && !st.example.get_untracked() {
                        st.example.set(true);
                        st.edit(|s| *s = scenar::example::kerlaz());
                    }
                });
                Effect::new(move |_| {
                    if !st.example.get() {
                        story.with(storage::save)
                    }
                })
            }
            Some(id) => {
                link::open(st, id);
                if !reader {
                    st.load_versions(true);
                }
                Effect::new(move |_| {
                    if !reader {
                        story.with(|s| storage::remember(id, &s.title));
                    }
                    link::keep(st);
                })
            }
        };
        st
    }

    /// Fetches the versions; with `latest`, sets the script against the
    /// latest.
    pub fn load_versions(&self, latest: bool) {
        let (Some(id), st) = (self.link, *self) else { return };
        leptos::task::spawn_local(async move {
            let list = link::versions(id).await;
            let last = list.last().cloned();
            st.versions.set(list);
            if latest && let Some(v) = last {
                st.compare(v);
            }
        });
    }

    /// Sets the script against the version `v`.
    pub fn compare(&self, v: Version) {
        let (Some(id), st) = (self.link, *self) else { return };
        leptos::task::spawn_local(async move {
            if let Some(then) = link::version(id, v.n).await {
                st.against.set(Some((v, then)));
            }
        });
    }

    /// Keeps the story as it stands as a new version, which the script is
    /// then set against.
    pub fn save_version(&self, name: String) {
        let (Some(id), st) = (self.link, *self) else { return };
        leptos::task::spawn_local(async move {
            if link::save_version(id, &name).await {
                st.load_versions(true);
            } else {
                storage::alert("La version n'a pas pu être gardée.");
            }
        });
    }

    /// Changes the story: the change goes to the document, and to the
    /// others on a link.
    pub fn edit<R>(&self, change: impl FnOnce(&mut Story) -> R) -> R {
        let mut next = self.story.get_untracked();
        let result = change(&mut next);
        if self.reader {
            // A reader comments; the story stays as it is.
            let was = self.story.get_untracked();
            next.title = was.title;
            next.acts = was.acts;
            next.reviews.retain(|r| !was.reviews.iter().any(|w| w.id == r.id) || was.reviews.contains(r));
            for w in was.reviews {
                if !next.reviews.iter().any(|r| r.id == w.id) {
                    next.reviews.push(w);
                }
            }
        }
        let update = self.shared.with_value(|s| s.write(&next));
        self.settle(update);
        result
    }

    /// Applies the edit a reader made to a text as they saw it.
    pub fn splice(&self, field: Field, seen: &str, edit: &Splice) {
        if self.reader {
            return;
        }
        let update = self.shared.with_value(|s| s.splice(field, seen, edit));
        self.settle(update);
    }

    /// Merges a change that came from the others.
    pub fn receive(&self, update: &[u8]) {
        if self.shared.with_value(|s| s.apply(update)).is_ok() {
            self.story.set(self.shared.with_value(Shared::read));
            link::refresh(*self);
        }
    }

    fn settle(&self, update: Option<Vec<u8>>) {
        let Some(update) = update else { return };
        self.story.set(self.shared.with_value(Shared::read));
        link::send_update(update);
        link::refresh(*self);
    }

    /// Keeps the draft on the server under a new link, then opens it; the
    /// draft starts over blank.
    pub fn publish(&self) {
        let update = self.shared.with_value(Shared::encode);
        let title = self.story.with_untracked(|s| s.title.clone());
        leptos::task::spawn_local(async move {
            match link::create(update.clone()).await {
                Ok(id) => {
                    storage::keep_copy(&id, &update);
                    storage::remember(&id, &title);
                    storage::save(&Story::blank());
                    storage::go(&format!("/{id}"));
                }
                // The draft stays in this browser, so it is still here after.
                Err(e) if e == link::SIGN_IN => storage::go(&link::sign_in_url()),
                Err(e) => storage::alert(&format!("Le lien n'a pas pu être créé : {e}.")),
            }
        });
    }

    /// The living block `id`.
    pub fn live_node(&self, id: u64) -> Option<Live> {
        self.live.with(|l| l.iter().find(|n| n.id == id).cloned())
    }

    /// The engine's index of the beat `id`.
    pub fn beat_index(&self, id: u64) -> Option<usize> {
        self.beats.with(|b| b.iter().position(|&x| x == id))
    }

    /// Whether the block `id` is selected or holds the selected block.
    pub fn is_selected(&self, id: u64) -> bool {
        self.path.with(|p| p.contains(&id))
    }

    /// Selects the block `id`, where the reader clicked.
    pub fn select(&self, id: u64) {
        if self.selected.get_untracked() != Some(id) {
            self.selected.set(Some(id));
        }
    }

    /// Whether a lit occurrence stands in the block `id` or below it.
    pub fn holds_lit(&self, id: u64) -> bool {
        let beats: Vec<usize> =
            self.story.with(|s| s.subtree(id)).into_iter().filter_map(|b| self.beat_index(b)).collect();
        self.lit.with(|l| l.iter().any(|((b, _), _)| beats.contains(b)))
    }

    /// The bytes of the lit occurrences in the text of the beat `id`, in
    /// text order.
    pub fn lit_spans(&self, id: u64) -> Vec<std::ops::Range<usize>> {
        let Some(beat) = self.beat_index(id) else {
            return Vec::new();
        };
        self.lit.with(|l| l.iter().filter(|((b, _), _)| *b == beat).map(|&((_, start), end)| start..end).collect())
    }

    /// Whether the note `note` of the beat `id` stands for a lit occurrence.
    pub fn note_lit(&self, id: u64, note: &Note) -> bool {
        let Some(beat) = self.beat_index(id) else {
            return false;
        };
        self.lit.with(|l| {
            self.analysis.with(|a| {
                a.elements.get(note.element).is_some_and(|el| {
                    el.occurrences
                        .iter()
                        .any(|o| o.at.0 == beat && o.kind == note.kind && l.iter().any(|(p, _)| *p == o.at))
                })
            })
        })
    }

    /// Whether the dependency `d` stands out: both its ends are lit, or one
    /// stands in the beat under the pointer.
    pub fn dependency_lit(&self, d: &Dependency) -> bool {
        let pointed = self.pointed.get().and_then(|id| self.beat_index(id));
        pointed.is_some_and(|b| d.setup.0 == b || d.payoff.0 == b)
            || self.lit.with(|l| [d.setup, d.payoff].iter().all(|end| l.iter().any(|(p, _)| p == end)))
    }

    /// Opens `popup` from the element the event `ev` is handled on, or closes
    /// it when it is the one open.
    pub fn toggle_popup(&self, popup: Popup, ev: &web_sys::Event) {
        let anchor = Anchor::of(ev);
        self.popup.update(|p| *p = if p.map(|(q, _)| q) == Some(popup) { None } else { Some((popup, anchor)) });
    }

    /// Shows the panel on `tab`: its column where there is one, else the
    /// popup, opened from `from`.
    pub fn show_tab(&self, tab: Tab, from: Anchor) {
        self.tab.set(tab);
        let column = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.query_selector(".panel").ok().flatten())
            .is_some_and(|p| p.get_bounding_client_rect().width() > 0.0);
        if !column {
            self.popup.set(Some((Popup::Panel, from)));
        }
    }

    pub fn close_popup(&self) {
        self.popup.set(None);
    }

    pub fn is_open(&self, popup: Popup) -> bool {
        self.popup.with(|p| p.is_some_and(|(q, _)| q == popup))
    }

    /// The margin notes of the beat `id`: one per element and kind, in text
    /// order, each pointing at the other end of its dependency.
    pub fn notes(&self, id: u64) -> Vec<Note> {
        let Some(beat) = self.beat_index(id) else {
            return Vec::new();
        };
        let label = |b: usize| self.beat_label(b);
        self.analysis.with(|a| {
            a.in_beat(beat)
                .into_iter()
                .map(|(e, kind)| {
                    let el = &a.elements[e];
                    let at = el.occurrences.iter().find(|o| o.at.0 == beat && o.kind == kind).map(|o| o.at);
                    let first = |k: Kind| el.occurrences.iter().find(|o| o.kind == k).map(|o| o.at);
                    let warning = a.warnings.iter().find(|w| {
                        w.element == e
                            && w.beat == beat
                            && match w.rule {
                                Rule::NeverPaid | Rule::DeclaredTwice => kind == Kind::Setup,
                                Rule::PaidUndeclared => kind == Kind::Payoff,
                                Rule::UsedBeforeDeclared => kind != Kind::Setup,
                            }
                    });
                    let relation = match (warning.map(|w| w.rule), kind) {
                        (Some(Rule::DeclaredTwice), _) => {
                            format!("⚠ déjà déclaré en {}", first(Kind::Setup).map_or_else(String::new, |p| label(p.0)))
                        }
                        (Some(Rule::UsedBeforeDeclared), _) => format!(
                            "⚠ utilisé avant d'être déclaré, en {}",
                            first(Kind::Setup).map_or_else(String::new, |p| label(p.0))
                        ),
                        (Some(rule), _) => format!("⚠ {}", rule.message()),
                        (None, Kind::Setup) => el
                            .occurrences
                            .iter()
                            .find(|o| o.kind == Kind::Payoff && Some(o.at) > at)
                            .map_or_else(String::new, |o| format!("→ payé en {}", label(o.at.0))),
                        (None, Kind::Payoff) => {
                            first(Kind::Setup).map_or_else(String::new, |p| format!("← déclaré en {}", label(p.0)))
                        }
                        (None, Kind::Mention) => String::new(),
                    };
                    Note {
                        element: e,
                        name: el.name.clone(),
                        key: el.key.clone(),
                        kind,
                        relation,
                        warns: warning.is_some(),
                    }
                })
                .collect()
        })
    }

    /// Whether some warning points into the scene `id`.
    pub fn scene_warns(&self, id: u64) -> bool {
        let beats: Vec<usize> = self
            .live
            .with(|l| l.iter().filter(|n| n.parent == Some(id)).filter_map(|n| self.beat_index(n.id)).collect());
        self.analysis.with(|a| a.warnings.iter().any(|w| beats.contains(&w.beat)))
    }

    pub fn toggle_focus(&self, key: String) {
        self.focus.update(|f| *f = if f.as_deref() == Some(&key) { None } else { Some(key) });
    }

    /// Selects the block `id` and scrolls the script to it: a scene or an act
    /// to its start, a beat to the middle of the view.
    pub fn reveal(&self, id: u64) {
        self.select(id);
        self.scrolled_by_page_until.set(js_sys::Date::now() + 1200.0);
        set_timeout(move || storage::reveal(id), std::time::Duration::from_millis(30));
    }

    /// Selects the scene being read once the selection has scrolled out of
    /// view: the last whose heading has passed the reading line, a third
    /// down the view, or in pages, a quarter across.
    pub fn spy(&self) {
        if js_sys::Date::now() < self.scrolled_by_page_until.get_untracked() {
            return;
        }
        let Some(root) = self.script.get_untracked() else {
            return;
        };
        let view = root.get_bounding_client_rect();
        let across = root.scroll_width() > root.client_width();
        let scenes: Vec<u64> =
            self.live.with_untracked(|l| l.iter().filter(|n| n.level == Level::Scene).map(|n| n.id).collect());
        let document = root.owner_document().expect("a document");
        let shown = |id: u64| {
            document.get_element_by_id(&storage::dom_id(id)).is_some_and(|el| {
                let r = el.get_bounding_client_rect();
                r.right() > view.left() && r.left() < view.right() && r.bottom() > view.top() && r.top() < view.bottom()
            })
        };
        if self.path.with_untracked(|p| p.first().copied()).is_some_and(shown) {
            return;
        }
        let passed = |id: &u64| {
            let Some(head) = document.get_element_by_id(&storage::dom_id(*id)) else {
                return false;
            };
            let r = head.get_bounding_client_rect();
            if across {
                r.left() < view.left() + view.width() / 4.0
            } else {
                r.top() < view.top() + view.height() / 3.0
            }
        };
        let read = scenes.iter().copied().take_while(|id| passed(id)).last().or(scenes.first().copied());
        if let Some(read) = read {
            self.select(read);
        }
    }

    /// Archives a block, after listing the elements that also occur outside
    /// it when there are any: archiving changes what those occurrences mean.
    pub fn archive(&self, id: u64) {
        let inside: Vec<usize> = self
            .story
            .with_untracked(|s| s.subtree(id))
            .into_iter()
            .filter_map(|b| self.beats.with_untracked(|v| v.iter().position(|&x| x == b)))
            .collect();
        let dependents: Vec<String> = self.analysis.with_untracked(|a| {
            a.elements
                .iter()
                .filter(|e| e.occurrences.iter().any(|o| inside.contains(&o.at.0)))
                .filter_map(|e| {
                    let outside: Vec<String> = e
                        .occurrences
                        .iter()
                        .filter(|o| !inside.contains(&o.at.0))
                        .map(|o| format!("{} {}", o.kind.symbol(), self.beat_label(o.at.0)))
                        .collect();
                    (!outside.is_empty()).then(|| format!("• {} : {}", e.name, outside.join(", ")))
                })
                .collect()
        });
        let label = self.story.with_untracked(|s| s.label(id));
        if !dependents.is_empty()
            && !storage::confirm(&format!(
                "Archiver « {label} » ?\n\nCes éléments en dépendent ailleurs :\n{}\n\nLe bloc ira dans la bin, d'où il se restaure.",
                dependents.join("\n")
            ))
        {
            return;
        }
        self.edit(|s| s.set_archived(id, true));
    }

    /// Deletes an archived block for good, once confirmed.
    pub fn delete(&self, id: u64) {
        let label = self.story.with_untracked(|s| s.label(id));
        if storage::confirm(&format!("Supprimer définitivement « {label} » et tout ce qu'il contient ?")) {
            self.edit(|s| {
                s.remove(id);
            });
        }
    }

    /// The place of the engine's beat `beat`, such as `II.3.1`.
    pub fn beat_label(&self, beat: usize) -> String {
        let id = self.beats.with_untracked(|b| b.get(beat).copied());
        id.and_then(|id| self.live.with_untracked(|l| l.iter().find(|n| n.id == id).map(|n| n.label.clone())))
            .unwrap_or_default()
    }

    /// Starts a blank story: on the draft, in place of it; on a link,
    /// on the draft, leaving the link as it is.
    pub fn reset(&self) {
        if self.link.is_some() {
            if storage::confirm(
                "Ouvrir un brouillon vierge ? Le lien partagé reste tel quel ; ton brouillon local sera vidé.",
            ) {
                storage::save(&Story::blank());
                storage::go("/");
            }
        } else if storage::confirm("Vider le scénario ? Exporte-le d'abord si tu veux le garder.") {
            self.edit(|s| *s = Story::blank());
            self.focus.set(None);
        }
    }

    /// Replaces the story by one read from a file, Scenar's JSON or a
    /// `.fountain` screenplay: on a link, for everyone on it.
    pub fn replace(&self, name: &str, text: &str) {
        let read = if name.to_lowercase().ends_with(".fountain") {
            Ok(Story::from_fountain(text, storage::per_paragraph()))
        } else {
            Story::from_json(text)
        };
        match read {
            Ok(story) => {
                let question = if self.link.is_some() {
                    format!("Remplacer le scénario de ce lien, pour tous ceux qui l'ont, par « {} » ?", story.title)
                } else {
                    format!("Remplacer le scénario actuel par « {} » ?", story.title)
                };
                if storage::confirm(&question) {
                    self.edit(|s| *s = story);
                    self.focus.set(None);
                }
            }
            Err(e) => storage::alert(&format!("Ce fichier n'est pas un scénario : {e}")),
        }
    }
}
