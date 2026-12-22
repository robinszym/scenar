//! The state the whole page shares, and the actions that change the story
//! with the confirmations they need.

use leptos::prelude::*;
use scenar::engine::{self, Analysis, Position};
use scenar::model::{Level, Live, Lock, Numbered, Side, Story};
use scenar::page::Break;
use scenar::replace::Rewritten;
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
    /// The acts and scenes, big, to jump to one.
    Timeline,
    /// The account and the theme, under the name.
    Account,
}

/// What shows in place of the script.
#[derive(Clone, Copy, PartialEq)]
pub enum Over {
    /// The scenes as a circle.
    Circle,
    /// Who and what is in each scene.
    Table,
}

/// The tabs of the panel, each in one of the menu's four groups.
#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    Insert,
    /// The elements and the warnings.
    Elements,
    Cast,
    Length,
    Find,
    Reviews,
    /// What to put right before sending the script.
    Check,
    Share,
    History,
    Branches,
    Pages,
    Settings,
    Open,
    Export,
    Mine,
}

impl Tab {
    pub fn name(self) -> &'static str {
        match self {
            Tab::Insert => "Insérer",
            Tab::Elements => "Éléments",
            Tab::Cast => "Personnages",
            Tab::Length => "Durée",
            Tab::Find => "Chercher",
            Tab::Reviews => "Commentaires",
            Tab::Check => "Vérifier",
            Tab::Share => "Partager",
            Tab::History => "Historique",
            Tab::Branches => "Branches",
            Tab::Pages => "Numéros",
            Tab::Settings => "Réglages",
            Tab::Open => "Ouvrir",
            Tab::Export => "Exporter",
            Tab::Mine => "Mes scénarios",
        }
    }

    /// What a reader of a review link may open: reading and commenting,
    /// never writing, versions or files but the export.
    pub fn for_reader(self) -> bool {
        matches!(self, Tab::Elements | Tab::Cast | Tab::Length | Tab::Find | Tab::Reviews | Tab::Export)
    }

    pub fn group(self) -> Group {
        Group::ALL.into_iter().find(|g| g.tabs().contains(&self)).unwrap_or(Group::Write)
    }
}

/// The menu's groups, one per moment of the work.
#[derive(Clone, Copy, PartialEq)]
pub enum Group {
    Write,
    Review,
    Versions,
    File,
}

impl Group {
    pub const ALL: [Group; 4] = [Group::Write, Group::Review, Group::Versions, Group::File];

    pub fn name(self) -> &'static str {
        match self {
            Group::Write => "Écrire",
            Group::Review => "Relire",
            Group::Versions => "Versions",
            Group::File => "Fichier",
        }
    }

    /// The tabs of the group someone may open: all, or a reader's.
    pub fn shown(self, reader: bool) -> Vec<Tab> {
        self.tabs().iter().copied().filter(|t| !reader || t.for_reader()).collect()
    }

    pub fn tabs(self) -> &'static [Tab] {
        match self {
            Group::Write => &[Tab::Insert, Tab::Elements, Tab::Cast, Tab::Length, Tab::Find],
            Group::Review => &[Tab::Reviews, Tab::Check, Tab::Share],
            Group::Versions => &[Tab::History, Tab::Branches, Tab::Pages, Tab::Settings],
            Group::File => &[Tab::Open, Tab::Export, Tab::Mine],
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

#[derive(Clone, Copy)]
pub struct State {
    /// Set to have the page opened again from its address, on this tab.
    reopen: RwSignal<Option<Tab>>,
    /// Whether the draft is on its way to the server, or a version being kept.
    saving: RwSignal<bool>,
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
    /// On the story's link, who owns it: `Some(None)` if nobody does.
    pub owner: RwSignal<Option<Option<String>>>,
    /// On a review link, the version read.
    pub reading: RwSignal<Option<Version>>,
    /// On the story's link, its review link and the version it opens.
    pub review: RwSignal<Option<(String, Option<u32>)>>,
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
    /// The character whose lines the Personnages tab follows.
    pub speaker: RwSignal<Option<String>>,
    pub popup: RwSignal<Option<(Popup, Anchor)>>,
    /// The tab the panel shows.
    pub tab: RwSignal<Tab>,
    /// The version open in place of the draft, read only; `None`: the draft.
    pub open_version: RwSignal<Option<u32>>,
    /// What shows in place of the script, if anything.
    pub over: RwSignal<Option<Over>>,
    /// The words looked for, and whether they are whole ones.
    pub find: RwSignal<(String, bool)>,
    /// What the last replacement did, to undo it.
    pub rewritten: RwSignal<Option<(String, Vec<Rewritten>)>>,
    /// The block being read aloud, and the count of readings started or
    /// stopped, so that one stopped says no more.
    pub aloud: RwSignal<Option<u64>>,
    pub reading_turn: StoredValue<u32>,
    /// Whether the drawers are out: the menu on the left, the panel on the
    /// right. They open over the page, which never moves.
    pub menu: RwSignal<bool>,
    pub panel: RwSignal<bool>,
    /// The passage a comment is being written on, its beat and bytes, and
    /// whether it is a suggestion.
    pub drafting: RwSignal<Option<(u64, usize, usize, bool)>>,
    /// The comment opened, its passage lit and its replies shown.
    pub active: RwSignal<Option<u64>>,
    pub dark: RwSignal<bool>,
    /// The block being dragged, and where it would land.
    pub drag: RwSignal<Option<u64>>,
    pub drop: RwSignal<Option<(u64, Side)>>,
    pub live: Memo<Vec<Live>>,
    /// The living beats, in the order the engine numbers them.
    pub beats: Memo<Vec<u64>>,
    /// Where the pages of the screenplay start.
    pub pages: Memo<Vec<Break>>,
    /// The scenes' numbers, once they are locked.
    pub numbers: Memo<Vec<Numbered>>,
    pub analysis: Memo<Analysis>,
    /// The selection: the selected block if it lives, else the first
    /// scene, then the blocks that hold it, up to its act.
    pub path: Memo<Vec<u64>>,
    /// The occurrences lit, by their position and end: every one of the
    /// focused element.
    pub lit: Memo<Vec<(Position, usize)>>,
}

impl State {
    pub fn new(reopen: RwSignal<Option<Tab>>) -> State {
        let path = storage::path();
        let reader = link::review_in(&path).is_some();
        let link: Option<&'static str> =
            link::id_in(&path).or_else(|| link::review_in(&path)).map(|id| &*Box::leak(id.into_boxed_str()));
        let shared = match link {
            None => Shared::of(&storage::load().unwrap_or_else(scenar::example::kerlaz)),
            Some(id) => {
                let shared = Shared::default();
                // A reader keeps no copy: the version their link opens can
                // change, and an older copy would show them other text.
                if let Some(copy) = storage::copy_of(id).filter(|_| !reader) {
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
        let live = Memo::new(move |_| story.with(Story::live));
        let beats: Memo<Vec<u64>> =
            Memo::new(move |_| live.with(|l| l.iter().filter(|n| n.level == Level::Beat).map(|n| n.id).collect()));
        let pages = Memo::new(move |_| story.with(scenar::page::starts));
        let numbers = Memo::new(move |_| story.with(Story::scene_numbers));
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
            focus.with(|focus| {
                analysis.with(|a| {
                    let mut lit: Vec<(Position, usize)> = a
                        .elements
                        .iter()
                        .flat_map(|el| {
                            let focused = focus.as_deref() == Some(el.key.as_str());
                            el.occurrences.iter().filter(move |_| focused)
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
            reopen,
            saving: RwSignal::new(false),
            story,
            shared,
            link,
            reader,
            me: LocalResource::new(link::me),
            reading: RwSignal::new(None),
            owner: RwSignal::new(None),
            review: RwSignal::new(None),
            example: RwSignal::new(false),
            versions,
            against,
            changes,
            sync: RwSignal::new(Sync::Connecting),
            peers: RwSignal::new(Vec::new()),
            selected,
            script: NodeRef::new(),
            scrolled_by_page_until: RwSignal::new(0.0),
            focus,
            speaker: RwSignal::new(None),
            popup: RwSignal::new(None),
            // A reader lands on the comments, the panel out: that is what they came for.
            tab: RwSignal::new(reopen.get_untracked().unwrap_or(if reader { Tab::Reviews } else { Tab::Elements })),
            open_version: RwSignal::new(None),
            over: RwSignal::new(None),
            find: RwSignal::new((String::new(), true)),
            rewritten: RwSignal::new(None),
            aloud: RwSignal::new(None),
            reading_turn: StoredValue::new(0),
            menu: RwSignal::new(storage::shown("menu")),
            panel: RwSignal::new(reader || storage::shown("panel")),
            drafting: RwSignal::new(None),
            active: RwSignal::new(None),
            dark,
            drag: RwSignal::new(None),
            drop: RwSignal::new(None),
            live,
            beats,
            pages,
            numbers,
            analysis,
            path,
            lit,
        };
        // Signed in and nameless here: the others see the account's name.
        Effect::new(move |_| {
            if let Some(Some(name)) = st.me.get().flatten()
                && storage::name().trim().is_empty()
            {
                link::set_name(name);
            }
        });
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
                });
                // A story is always on the server, to be written from anywhere:
                // once something is written and typing pauses, it gets its link.
                let pending = StoredValue::new(None::<leptos::leptos_dom::helpers::TimeoutHandle>);
                Effect::new(move |_| {
                    // `None` while asking who signed in; then `Some(None)` is signed out,
                    // who sees the example and keeps nothing.
                    let Some(me) = st.me.get() else { return };
                    if let Some(h) = pending.get_value() {
                        h.clear();
                    }
                    if me == Some(None) || st.example.get() || !st.written() {
                        return;
                    }
                    let h = leptos::leptos_dom::helpers::set_timeout_with_handle(
                        move || st.publish(),
                        std::time::Duration::from_secs(1),
                    );
                    pending.set_value(h.ok());
                })
            }
            Some(id) => {
                link::open(st, id);
                if reader {
                    leptos::task::spawn_local(async move { st.reading.set(link::reviewing(id).await) });
                    // What changed since the version before, marked as for the writer.
                    st.load_versions(true);
                } else {
                    st.load_versions(true);
                    st.load_review();
                    leptos::task::spawn_local(async move { st.owner.set(link::owner(id).await) });
                    // Back from signing in to save it: save it.
                    Effect::new(move |_| {
                        if st.owner.get() == Some(None)
                            && matches!(st.me.get().flatten(), Some(Some(_)))
                            && storage::take_claim(id)
                        {
                            st.save_to_account();
                        }
                    });
                }
                // Copies the story to this browser once typing pauses, not
                // on every key: encoding it all costs as it grows.
                let pending = StoredValue::new(None::<leptos::leptos_dom::helpers::TimeoutHandle>);
                Effect::new(move |_| {
                    if !reader {
                        story.with(|s| storage::remember(id, &s.title));
                        if let Some(h) = pending.get_value() {
                            h.clear();
                        }
                        let h = leptos::leptos_dom::helpers::set_timeout_with_handle(
                            move || link::keep(st),
                            std::time::Duration::from_secs(1),
                        );
                        pending.set_value(h.ok());
                    }
                })
            }
        };
        st
    }

    /// Puts the story among the stories of who signed in; signs in first,
    /// coming back here to do it.
    pub fn save_to_account(&self) {
        let (Some(id), st) = (self.link, *self) else { return };
        let Some(Some(name)) = st.me.get_untracked().flatten() else {
            storage::claim_after_sign_in(id);
            storage::go(&link::sign_in_url());
            return;
        };
        leptos::task::spawn_local(async move {
            if link::claim(id).await {
                st.owner.set(Some(Some(name)));
            } else {
                st.owner.set(link::owner(id).await);
                storage::alert("Ce scénario n'a pas pu être sauvegardé sur ton compte.");
            }
        });
    }

    /// Fetches the review link and the version it opens.
    pub fn load_review(&self) {
        let (Some(id), st) = (self.link, *self) else { return };
        leptos::task::spawn_local(async move { st.review.set(link::review_of(id).await) });
    }

    /// Fetches the versions; with `latest`, sets the script against the
    /// latest.
    pub fn load_versions(&self, latest: bool) {
        let (Some(id), st) = (self.link, *self) else { return };
        leptos::task::spawn_local(async move { st.fetch_versions(id, latest).await });
    }

    async fn fetch_versions(&self, id: &str, latest: bool) {
        let list = if self.reader { link::review_versions(id).await } else { link::versions(id).await };
        let last = list.last().cloned();
        self.versions.set(list);
        if latest && let Some(v) = last {
            self.set_against(id, v).await;
        }
    }

    /// Sets the script against the version `v`.
    pub fn compare(&self, v: Version) {
        let (Some(id), st) = (self.link, *self) else { return };
        leptos::task::spawn_local(async move { st.set_against(id, v).await });
    }

    async fn set_against(&self, id: &str, v: Version) {
        let then = if self.reader { link::review_version(id, v.n).await } else { link::version(id, v.n).await };
        if let Some(then) = then {
            self.against.set(Some((v, then)));
        }
    }

    /// Keeps the story as it stands as a new version, which the script is
    /// then set against.
    pub fn save_version(&self, name: String) {
        let (Some(id), st) = (self.link, *self) else { return };
        if st.saving.get_untracked()
            || (st.against.with_untracked(Option::is_some)
                && st.changes.with_untracked(|c| c.count()) == 0
                && !storage::confirm(
                    "Aucun beat n'a changé depuis la version à laquelle tu compares. En créer une quand même ?",
                ))
        {
            return;
        }
        st.saving.set(true);
        leptos::task::spawn_local(async move {
            if st.keep_version(id, &name).await.is_some() {
                st.fetch_versions(id, true).await;
            }
            st.saving.set(false);
        });
    }

    /// Keeps a version of all that is written here, what the server lacks
    /// first; says so if it cannot.
    async fn keep_version(&self, id: &str, name: &str) -> Option<u32> {
        let whole =
            self.sync.get_untracked() == Sync::Online || link::push(id, self.shared.with_value(Shared::encode)).await;
        let n = if whole { link::save_version(id, name).await } else { None };
        if n.is_none() {
            storage::alert("La version n'a pas pu être gardée (pas de réseau, ou déjà 100 versions).");
        }
        n
    }

    /// Locks the pages and the scenes as they are numbered now, keeping a
    /// version to mark revisions against.
    pub fn lock_pages(&self) {
        let (Some(id), st) = (self.link, *self) else { return };
        leptos::task::spawn_local(async move {
            let Some(version) = st.keep_version(id, "Numéros figés").await else { return };
            let pages = st.pages.get_untracked().into_iter().filter(|b| b.row == 0);
            let pages = pages.filter_map(|b| Some((b.block, b.number.parse().ok()?))).collect();
            st.edit(|s| s.lock = Some(Lock { version, pages, scenes: s.numbered(), round: 0 }));
            st.load_versions(true);
        });
    }

    /// Ends the revision being written: what changes from now on is of the
    /// next, in its colour.
    pub fn next_revision(&self) {
        let (Some(id), st) = (self.link, *self) else { return };
        let Some(name) = st.story.with_untracked(|s| s.lock.as_ref().map(|l| l.revision(0).0)) else { return };
        leptos::task::spawn_local(async move {
            let Some(version) = st.keep_version(id, &format!("Révision {name}")).await else { return };
            st.edit(|s| {
                if let Some(l) = &mut s.lock {
                    (l.version, l.round) = (version, l.round + 1);
                }
            });
            st.load_versions(true);
        });
    }

    /// Rewrites texts across the story, and remembers how to undo it.
    pub fn rewrite(&self, what: String, how: impl FnOnce(&mut Story) -> Vec<Rewritten>) {
        let done = self.edit(how);
        if !done.is_empty() {
            self.rewritten.set(Some((what, done)));
        }
    }

    /// Undoes the last replacement.
    pub fn put_back(&self) {
        let Some((_, done)) = self.rewritten.get_untracked() else { return };
        let left = self.edit(|s| s.put_back(&done));
        self.rewritten.set(None);
        if left > 0 {
            storage::alert(&format!("Annulé, sauf {left} texte(s) modifié(s) depuis : ils restent tels quels."));
        }
    }

    /// The bytes, in the beat `id`, of the words looked for, while the
    /// Chercher tab is open.
    pub fn found(&self, id: u64) -> Vec<std::ops::Range<usize>> {
        if self.tab.get() != Tab::Find || !self.panel.get() {
            return Vec::new();
        }
        let (words, whole) = self.find.get();
        self.story.with(|s| s.find(id).map(|n| scenar::replace::find(&n.text, &words, whole)).unwrap_or_default())
    }

    /// Downloads the script as a PDF; with locked pages, the beats revised
    /// since are starred; for a `speaker`, their lines are highlighted.
    pub fn export_pdf(&self, speaker: Option<String>) {
        let st = *self;
        leptos::task::spawn_local(async move {
            let lock = st.story.with_untracked(|s| s.lock.as_ref().map(|l| l.version));
            let then = match (lock, st.link) {
                (Some(n), Some(id)) => link::version(id, n).await,
                _ => None,
            };
            let revised = st.story.with_untracked(|now| {
                then.map_or_else(Default::default, |then| scenar::diff::changes(&then, now).beats.into_keys().collect())
            });
            let mut subtitle = st.edition();
            if let Some(name) = &speaker {
                subtitle += &format!(" · Répliques de {name}");
            }
            if st.story.with_untracked(|s| storage::export_pdf(s, &subtitle, &revised, speaker.as_deref())).is_err() {
                storage::alert("L'export PDF a échoué.");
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
            next = Story { reviews: next.reviews, ..was.clone() };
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

    /// Whether the draft holds something of its own to keep: more than a
    /// blank story, other than the example.
    pub fn written(&self) -> bool {
        self.story.with(|s| {
            (s.title != Story::blank().title
                || s.live().iter().any(|n| s.find(n.id).is_some_and(|n| !n.text.trim().is_empty())))
                && scenar::fountain::to_fountain(s) != scenar::fountain::to_fountain(&scenar::example::kerlaz())
        })
    }

    /// Keeps the draft on the server under a new link, then moves the page
    /// there, the caret where it was; the draft starts over blank. It stays
    /// in this browser until the server has it, and is tried again.
    fn publish(&self) {
        // `None` once the page moved on, a try still waiting.
        if self.saving.try_get_untracked() != Some(false) {
            return;
        }
        self.saving.set(true);
        self.sync.set(Sync::Connecting);
        let st = *self;
        let update = self.shared.with_value(Shared::encode);
        let title = self.story.with_untracked(|s| s.title.clone());
        leptos::task::spawn_local(async move {
            match link::create(update).await {
                Ok(id) => {
                    // What was typed while the link was made comes along: the
                    // copy kept here merges into the link when it opens.
                    storage::keep_copy(&id, &st.shared.with_value(Shared::encode));
                    storage::remember(&id, &title);
                    storage::save(&Story::blank());
                    storage::move_to(&format!("/{id}"));
                    let caret = storage::caret();
                    st.reopen.set(Some(st.tab.get_untracked()));
                    set_timeout(move || storage::put_caret(caret), std::time::Duration::ZERO);
                }
                Err(e) => {
                    st.saving.set(false);
                    match e.as_str() {
                        link::SIGN_IN => st.sync.set(Sync::SignedOut),
                        link::TOO_BIG => st.sync.set(Sync::TooLarge),
                        _ => {
                            st.sync.set(Sync::Offline);
                            set_timeout(move || st.publish(), std::time::Duration::from_secs(15));
                        }
                    }
                }
            }
        });
    }

    /// Makes a new story from the version `n`, on its own link, and opens
    /// it: a fork, as on GitHub; this one stays as it is.
    pub fn fork(&self, n: u32) {
        let Some(id) = self.link else { return };
        leptos::task::spawn_local(async move {
            let Some(mut story) = link::version(id, n).await else {
                storage::alert("La version n'a pas pu être lue.");
                return;
            };
            story.title = format!("{} (alternative de v{n})", story.title.trim());
            let update = Shared::of(&story).encode();
            match link::create(update.clone()).await {
                Ok(new) => {
                    storage::keep_copy(&new, &update);
                    storage::remember(&new, &story.title);
                    storage::go(&format!("/{new}"));
                }
                Err(e) if e == link::SIGN_IN => storage::go(&link::sign_in_url()),
                Err(e) => storage::alert(&format!("La version alternative n'a pas pu être créée : {e}.")),
            }
        });
    }

    /// The colour of the scene `id`, if it has one of those there are.
    pub fn scene_color(&self, id: u64) -> Option<&'static str> {
        self.story.with(|s| s.find(id).and_then(|n| scenar::model::COLORS.into_iter().find(|c| *c == n.color)))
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

    /// Opens `popup` from the element the event `ev` is handled on, or closes
    /// it when it is the one open.
    pub fn toggle_popup(&self, popup: Popup, ev: &web_sys::Event) {
        let anchor = Anchor::of(ev);
        self.popup.update(|p| *p = if p.map(|(q, _)| q) == Some(popup) { None } else { Some((popup, anchor)) });
    }

    /// Shows the panel on `tab`: its column where there is one, else the
    /// popup, opened from `from`.
    /// What the script's title page says it is: the version it is, when
    /// nothing changed since the latest, else the day.
    pub fn edition(&self) -> String {
        let unchanged = self.changes.with_untracked(|c| c.count() == 0);
        match self.against.get_untracked() {
            Some((v, _)) if unchanged && self.versions.with_untracked(|l| l.last() == Some(&v)) => {
                if v.name.is_empty() { format!("Version {}", v.n) } else { format!("Version {} · {}", v.n, v.name) }
            }
            _ => {
                let options = js_sys::Object::new();
                for (k, v) in [("day", "numeric"), ("month", "long"), ("year", "numeric")] {
                    _ = js_sys::Reflect::set(&options, &k.into(), &v.into());
                }
                format!("Version du {}", js_sys::Date::new_0().to_locale_date_string("fr-FR", &options))
            }
        }
    }

    /// The number the changes will take: the version after the latest.
    pub fn next_version(&self) -> u32 {
        self.versions.with(|l| l.last().map_or(1, |v| v.n + 1))
    }

    /// Shows `tab` in the panel, pulling the panel out.
    pub fn show_tab(&self, tab: Tab) {
        self.tab.set(tab);
        self.panel.set(true);
    }

    pub fn close_popup(&self) {
        self.popup.set(None);
    }

    pub fn is_open(&self, popup: Popup) -> bool {
        self.popup.with(|p| p.is_some_and(|(q, _)| q == popup))
    }

    /// Whether some warning points into the scene `id`.
    pub fn scene_warns(&self, id: u64) -> bool {
        let beats: Vec<usize> = self
            .live
            .with(|l| l.iter().filter(|n| n.parent == Some(id)).filter_map(|n| self.beat_index(n.id)).collect());
        self.analysis.with(|a| a.warnings.iter().any(|w| beats.contains(&w.beat)))
    }

    /// Opens the panel on the word at `byte` of the beat `id`, when it comes
    /// back elsewhere: an element, or the name over a line of dialogue.
    pub fn pick_word(&self, id: u64, byte: usize) {
        let Some(beat) = self.beat_index(id) else { return };
        let key = self.analysis.with_untracked(|a| {
            a.elements
                .iter()
                .find(|e| e.occurrences.iter().any(|o| o.at.0 == beat && (o.at.1..=o.end).contains(&byte)))
                .map(|e| e.key.clone())
        });
        if let Some(key) = key {
            self.focus.set(Some(key));
            self.show_tab(Tab::Elements);
        } else if let Some(name) =
            self.story.with_untracked(|s| s.find(id).and_then(|n| scenar::fountain::cue_at(&n.text, byte)))
        {
            self.speaker.set(Some(name));
            self.show_tab(Tab::Cast);
        }
    }

    /// The bytes of the speeches, in the beat `id`, of the character the
    /// Personnages tab follows, while it is open.
    pub fn speeches(&self, id: u64) -> Vec<std::ops::Range<usize>> {
        if self.tab.get() != Tab::Cast || !self.panel.get() {
            return Vec::new();
        }
        let Some(name) = self.speaker.get() else { return Vec::new() };
        self.story.with(|s| s.find(id).map(|n| scenar::fountain::speeches(&n.text, &name)).unwrap_or_default())
    }

    pub fn toggle_focus(&self, key: String) {
        self.focus.update(|f| *f = if f.as_deref() == Some(&key) { None } else { Some(key) });
    }

    /// Closes the panel where it covers the script: on a phone.
    pub fn uncover(&self) {
        let width = window().inner_width().ok().and_then(|w| w.as_f64());
        if width.is_some_and(|w| w <= 600.0) {
            self.panel.set(false);
        }
    }

    /// Selects the block `id` and scrolls the script to it: a scene or an act
    /// to its start, a beat to the middle of the view.
    pub fn reveal(&self, id: u64) {
        self.uncover();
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
                        .map(|o| self.beat_label(o.at.0))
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
            if storage::confirm("Commencer un nouveau scénario ? Celui-ci reste sur son lien, tel quel.") {
                storage::save(&Story::blank());
                storage::go("/");
            }
        } else if storage::confirm("Vider le scénario ? Exporte-le d'abord si tu veux le garder.") {
            self.edit(|s| *s = Story::blank());
            self.focus.set(None);
        }
    }

    /// Replaces the story by one read from a file, Scenar's JSON or a
    /// `.fountain` or `.fdx` screenplay: on a link, for everyone on it.
    pub fn replace(&self, name: &str, text: &str) {
        let name = name.to_lowercase();
        let read = if name.ends_with(".fountain") {
            Ok(Story::from_fountain(text, storage::per_paragraph()))
        } else if name.ends_with(".fdx") {
            scenar::fdx::from_fdx(text, storage::per_paragraph())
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
