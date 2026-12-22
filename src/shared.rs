//! The story as a shared document: a Yrs CRDT that several browsers edit at
//! once and that merges what they do, letter by letter.
//!
//! The document holds the story's title as the root text `title`, and the
//! root map `nodes` from each block's id to its fields: `level` (0 for an
//! act, 1 a scene, 2 a beat), `parent` (the parent's id, empty for an act),
//! `rank` (see [`crate::rank`]), `archived`, the texts `title` and `text`,
//! for a variant `of`, `name` and `hidden`, for a scene `summary` and `color`
//! (see [`crate::model`]).
//!
//! A block's place, its parent and rank, is a register that the last writer
//! wins: a block two people move at once lands in one place, never two, and
//! since a parent is always one level up, no move makes a cycle. Siblings
//! are ordered by rank, then id. A block whose parent is gone, deleted while
//! someone added to it, is left out.
//!
//! The readers' comments are the root map `reviews`, from each one's id to
//! its fields `beat`, `reply_to`, `author`, `text`, `done` and `at`, and for a
//! suggestion `suggest` and `was`, each a register that the last writer wins, and `from` and `to`, anchors in the
//! beat's text (see [`Shared::anchor`]) that keep to the passage commented
//! whatever is written around it.
//!
//! The branches are the root map `branches`, from each one's id to its
//! `name` and `picks`, the ids of its variants joined by commas. The root
//! map `meta` holds `lock`, the locked pages as JSON, if they are, and
//! `author` and `contact`, for the title page.

use std::collections::{HashMap, HashSet};

use yrs::updates::decoder::Decode;
use yrs::updates::encoder::Encode;
use yrs::{
    Assoc, Doc, GetString, IndexedSequence, Map, MapPrelim, MapRef, OffsetKind, Options, Out, ReadTxn, StateVector,
    StickyIndex, Text, TextPrelim, TextRef, Transact, TransactionMut, Update,
};

use crate::model::{Branch, FORMAT, Node, Review, Story};
use crate::rank;

/// The origin of the transactions that apply what came from elsewhere.
pub const REMOTE: &str = "remote";

/// A text of the story: its title, or a block's title or text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    StoryTitle,
    Title(u64),
    Text(u64),
}

/// One edit of a text: `removed` bytes from `at` replaced by `inserted`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Splice {
    pub at: usize,
    pub removed: usize,
    pub inserted: String,
}

impl Splice {
    /// The edit that turns `old` into `new`: what lies between their common
    /// start and their common end.
    pub fn between(old: &str, new: &str) -> Splice {
        let start = old.char_indices().zip(new.chars()).take_while(|((_, a), b)| a == b).last();
        let at = start.map_or(0, |((i, c), _)| i + c.len_utf8());
        let room = old.len().min(new.len()) - at;
        let end = old[at..].chars().rev().zip(new[at..].chars().rev()).take_while(|(a, b)| a == b);
        let mut tail = 0;
        for (c, _) in end {
            if tail + c.len_utf8() > room {
                break;
            }
            tail += c.len_utf8();
        }
        Splice { at, removed: old.len() - tail - at, inserted: new[at..new.len() - tail].to_string() }
    }

    /// Where the byte `p` of the text before the edit stands after it; a
    /// position inside what was removed goes to the end of what came in.
    pub fn map(&self, p: usize) -> usize {
        if p <= self.at {
            p
        } else if p >= self.at + self.removed {
            p - self.removed + self.inserted.len()
        } else {
            self.at + self.inserted.len()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.removed == 0 && self.inserted.is_empty()
    }
}

pub struct Shared {
    doc: Doc,
    title: TextRef,
    nodes: MapRef,
    reviews: MapRef,
    branches: MapRef,
    meta: MapRef,
}

/// A block as the document holds it.
struct Entry {
    id: u64,
    level: usize,
    parent: Option<u64>,
    rank: String,
    title: String,
    text: String,
    archived: bool,
    of: Option<u64>,
    name: String,
    hidden: bool,
    summary: String,
    color: String,
}

impl Default for Shared {
    /// An empty document. It counts text offsets in UTF-16 units, the unit
    /// Yrs keeps texts in, so that every index it takes or gives, sticky ones
    /// included, means the same; [`Splice`]s, in bytes, convert at the edge.
    fn default() -> Shared {
        Shared::new(Doc::with_options(Options { offset_kind: OffsetKind::Utf16, ..Options::default() }))
    }
}

/// The UTF-16 units of `text` before its byte `byte`.
fn units(text: &str, byte: usize) -> u32 {
    text[..byte].encode_utf16().count() as u32
}

/// Replaces, in `text` that reads `now`, the bytes `at..end` by `inserted`.
fn replace(txn: &mut TransactionMut, text: &TextRef, now: &str, at: usize, end: usize, inserted: &str) {
    let (u, v) = (units(now, at), units(now, end));
    if v > u {
        text.remove_range(txn, u, v - u);
    }
    if !inserted.is_empty() {
        text.insert(txn, u, inserted);
    }
}

impl Shared {
    fn new(doc: Doc) -> Shared {
        let title = doc.get_or_insert_text("title");
        let nodes = doc.get_or_insert_map("nodes");
        let reviews = doc.get_or_insert_map("reviews");
        let branches = doc.get_or_insert_map("branches");
        let meta = doc.get_or_insert_map("meta");
        Shared { doc, title, nodes, reviews, branches, meta }
    }

    /// A new document that holds `story`.
    pub fn of(story: &Story) -> Shared {
        let shared = Shared::default();
        _ = shared.write(story);
        shared
    }

    pub fn doc(&self) -> &Doc {
        &self.doc
    }

    /// The whole document, as an update that recreates it.
    pub fn encode(&self) -> Vec<u8> {
        self.doc.transact().encode_state_as_update_v1(&StateVector::default())
    }

    /// Merges an update that came from elsewhere.
    pub fn apply(&self, update: &[u8]) -> Result<(), String> {
        let update = Update::decode_v1(update).map_err(|e| e.to_string())?;
        self.doc.transact_mut_with(REMOTE).apply_update(update).map_err(|e| e.to_string())
    }

    /// The story the document holds now.
    pub fn read(&self) -> Story {
        let txn = self.doc.transact();
        let mut below: HashMap<Option<u64>, Vec<Entry>> = HashMap::new();
        for (key, value) in self.nodes.iter(&txn) {
            if let (Ok(id), Out::YMap(map)) = (key.parse(), value) {
                let e = entry(&txn, id, &map);
                below.entry(e.parent).or_default().push(e);
            }
        }
        for list in below.values_mut() {
            list.sort_by(|a, b| (&a.rank, a.id).cmp(&(&b.rank, b.id)));
        }
        fn build(below: &HashMap<Option<u64>, Vec<Entry>>, parent: Option<u64>, level: usize) -> Vec<Node> {
            let Some(list) = below.get(&parent) else { return Vec::new() };
            list.iter()
                .filter(|e| e.level == level)
                .map(|e| Node {
                    id: e.id,
                    title: e.title.clone(),
                    text: e.text.clone(),
                    archived: e.archived,
                    of: e.of,
                    name: e.name.clone(),
                    hidden: e.hidden,
                    summary: e.summary.clone(),
                    color: e.color.clone(),
                    children: if level < 2 { build(below, Some(e.id), level + 1) } else { Vec::new() },
                })
                .collect()
        }
        let mut reviews: Vec<Review> = self
            .reviews
            .iter(&txn)
            .filter_map(|(key, value)| match (key.parse(), value) {
                (Ok(id), Out::YMap(map)) => {
                    let mut r = review(&txn, id, &map);
                    (r.from, r.to) = resolved(&txn, self.text(&txn, Field::Text(r.beat)).as_ref(), &map);
                    Some(r)
                }
                _ => None,
            })
            .collect();
        reviews.sort_by(|a, b| a.at.total_cmp(&b.at).then(a.id.cmp(&b.id)));
        let mut branches: Vec<Branch> = self
            .branches
            .iter(&txn)
            .filter_map(|(key, value)| match (key.parse(), value) {
                (Ok(id), Out::YMap(map)) => Some(branch(&txn, id, &map)),
                _ => None,
            })
            .collect();
        branches.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        let acts = build(&below, None, 0);
        let meta = |key| match self.meta.get(&txn, key) {
            Some(Out::Any(yrs::Any::String(s))) => Some(s.to_string()),
            _ => None,
        };
        let lock = meta("lock").and_then(|s| serde_json::from_str(&s).ok());
        let mirrors = meta("mirrors").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let title = self.title.get_string(&txn);
        let (author, contact) = (meta("author").unwrap_or_default(), meta("contact").unwrap_or_default());
        Story { format: FORMAT, title, author, contact, acts, reviews, branches, lock, mirrors }
    }

    /// Makes the document hold `story`, by the fewest changes: blocks gone
    /// are deleted, new ones added, texts spliced, and among siblings only
    /// those out of order get a new rank. Returns the update it made.
    pub fn write(&self, story: &Story) -> Option<Vec<u8>> {
        let mut txn = self.doc.transact_mut();
        splice_to(&mut txn, &self.title, &story.title);
        let mut wanted: Vec<(&Node, usize, Option<u64>)> = Vec::new();
        fn walk<'a>(
            nodes: &'a [Node],
            level: usize,
            parent: Option<u64>,
            out: &mut Vec<(&'a Node, usize, Option<u64>)>,
        ) {
            for n in nodes {
                out.push((n, level, parent));
                walk(&n.children, level + 1, Some(n.id), out);
            }
        }
        walk(&story.acts, 0, None, &mut wanted);
        let kept: HashSet<u64> = wanted.iter().map(|(n, _, _)| n.id).collect();
        let mut was: HashMap<u64, (Option<u64>, String)> = HashMap::new();
        let mut gone = Vec::new();
        for (key, value) in self.nodes.iter(&txn) {
            match (key.parse::<u64>(), value) {
                (Ok(id), Out::YMap(map)) if kept.contains(&id) => {
                    let e = entry(&txn, id, &map);
                    was.insert(id, (e.parent, e.rank));
                }
                _ => gone.push(key.to_string()),
            }
        }
        for key in gone {
            self.nodes.remove(&mut txn, &key);
        }
        for &(n, level, _) in &wanted {
            let map = match self.nodes.get(&txn, &n.id.to_string()) {
                Some(Out::YMap(map)) => map,
                _ => {
                    let map = self.nodes.insert(&mut txn, n.id.to_string(), MapPrelim::default());
                    map.insert(&mut txn, "level", level as i64);
                    map.insert(&mut txn, "title", TextPrelim::new(""));
                    map.insert(&mut txn, "text", TextPrelim::new(""));
                    map
                }
            };
            for (key, value) in [("title", &n.title), ("text", &n.text)] {
                if let Some(Out::YText(text)) = map.get(&txn, key) {
                    splice_to(&mut txn, &text, value);
                }
            }
            if flag(&txn, &map, "archived") != n.archived {
                map.insert(&mut txn, "archived", n.archived);
            }
            if flag(&txn, &map, "hidden") != n.hidden {
                map.insert(&mut txn, "hidden", n.hidden);
            }
            let was = entry(&txn, n.id, &map);
            if was.of != n.of {
                map.insert(&mut txn, "of", n.of.map_or_else(String::new, |o| o.to_string()));
            }
            for (key, was, now) in
                [("name", was.name, &n.name), ("summary", was.summary, &n.summary), ("color", was.color, &n.color)]
            {
                if was != *now {
                    map.insert(&mut txn, key, now.clone());
                }
            }
        }
        // Siblings, list by list: the longest run already in order keeps its
        // ranks; every other block gets one between its neighbours.
        let mut lists: Vec<(Option<u64>, Vec<u64>)> = Vec::new();
        for &(n, _, parent) in &wanted {
            match lists.iter_mut().find(|(p, _)| *p == parent) {
                Some((_, list)) => list.push(n.id),
                None => lists.push((parent, vec![n.id])),
            }
        }
        for (parent, list) in lists {
            let old: Vec<Option<&str>> =
                list.iter().map(|id| was.get(id).filter(|(p, _)| *p == parent).map(|(_, r)| r.as_str())).collect();
            let keep = increasing(&old);
            let mut low: Option<String> = None;
            for (i, &id) in list.iter().enumerate() {
                let rank = if keep[i] {
                    old[i].expect("kept ranks exist").to_string()
                } else {
                    let high = (i + 1..list.len()).find(|&j| keep[j]).and_then(|j| old[j]);
                    rank::between(low.as_deref(), high)
                };
                let Some(Out::YMap(map)) = self.nodes.get(&txn, &id.to_string()) else { continue };
                let place = parent.map_or_else(String::new, |p| p.to_string());
                if was.get(&id).map(|(p, _)| *p) != Some(parent) || !was.contains_key(&id) {
                    map.insert(&mut txn, "parent", place);
                }
                if !keep[i] {
                    map.insert(&mut txn, "rank", rank.clone());
                }
                low = Some(rank);
            }
        }
        let gone: Vec<String> = self
            .reviews
            .keys(&txn)
            .filter(|k| !story.reviews.iter().any(|r| r.id.to_string() == *k))
            .map(str::to_string)
            .collect();
        for key in gone {
            self.reviews.remove(&mut txn, &key);
        }
        for r in &story.reviews {
            let text = self.text(&txn, Field::Text(r.beat));
            let map = match self.reviews.get(&txn, &r.id.to_string()) {
                Some(Out::YMap(map)) => map,
                _ => self.reviews.insert(&mut txn, r.id.to_string(), MapPrelim::default()),
            };
            let was = review(&txn, r.id, &map);
            if was.beat != r.beat {
                map.insert(&mut txn, "beat", r.beat.to_string());
            }
            if was.reply_to != r.reply_to {
                map.insert(&mut txn, "reply_to", r.reply_to.map_or_else(String::new, |p| p.to_string()));
            }
            let at = (&text, (r.from, r.to));
            if let (Some(text), true) = (at.0, resolved(&txn, at.0.as_ref(), &map) != at.1) {
                let now = text.get_string(&txn);
                for (key, byte) in [("from", r.from), ("to", r.to)] {
                    if let Some(anchor) = stick(&txn, text, &now, byte) {
                        map.insert(&mut txn, key, yrs::Any::Buffer(anchor.into()));
                    }
                }
            }
            for (key, old, new) in [("author", &was.author, &r.author), ("text", &was.text, &r.text)] {
                if old != new {
                    map.insert(&mut txn, key, new.clone());
                }
            }
            if was.done != r.done {
                map.insert(&mut txn, "done", r.done);
            }
            for (key, old, new) in [("suggest", &was.suggest, &r.suggest), ("was", &was.was, &r.was)] {
                match new {
                    _ if old == new => {}
                    Some(text) => _ = map.insert(&mut txn, key, text.clone()),
                    None => _ = map.remove(&mut txn, key),
                }
            }
            if was.at != r.at {
                map.insert(&mut txn, "at", r.at);
            }
        }
        let lock = story.lock.as_ref().map(|l| serde_json::to_string(l).expect("a lock serializes"));
        let mirrors =
            (!story.mirrors.is_empty()).then(|| serde_json::to_string(&story.mirrors).expect("pairs serialize"));
        let line = |s: &String| (!s.is_empty()).then(|| s.clone());
        let (author, contact) = (line(&story.author), line(&story.contact));
        for (key, now) in [("lock", lock), ("mirrors", mirrors), ("author", author), ("contact", contact)] {
            let was = match self.meta.get(&txn, key) {
                Some(Out::Any(yrs::Any::String(s))) => Some(s.to_string()),
                _ => None,
            };
            match (was == now, now) {
                (true, _) => {}
                (false, Some(v)) => _ = self.meta.insert(&mut txn, key, v),
                (false, None) => _ = self.meta.remove(&mut txn, key),
            }
        }
        let gone: Vec<String> = self
            .branches
            .keys(&txn)
            .filter(|k| !story.branches.iter().any(|b| b.id.to_string() == *k))
            .map(str::to_string)
            .collect();
        for key in gone {
            self.branches.remove(&mut txn, &key);
        }
        for b in &story.branches {
            let map = match self.branches.get(&txn, &b.id.to_string()) {
                Some(Out::YMap(map)) => map,
                _ => self.branches.insert(&mut txn, b.id.to_string(), MapPrelim::default()),
            };
            let was = branch(&txn, b.id, &map);
            if was.name != b.name {
                map.insert(&mut txn, "name", b.name.clone());
            }
            if was.picks != b.picks {
                let picks: Vec<String> = b.picks.iter().map(u64::to_string).collect();
                map.insert(&mut txn, "picks", picks.join(","));
            }
        }
        changes(&txn)
    }

    /// Applies to a text the edit a reader made to `seen`, the text as they
    /// saw it. When the document has changed since, by someone else, the edit
    /// is moved past that change. Returns the update it made.
    pub fn splice(&self, field: Field, seen: &str, edit: &Splice) -> Option<Vec<u8>> {
        let mut txn = self.doc.transact_mut();
        let text = self.text(&txn, field)?;
        let now = text.get_string(&txn);
        let (mut at, mut end) = (edit.at, edit.at + edit.removed);
        if now != seen {
            let drift = Splice::between(seen, &now);
            (at, end) = (drift.map(at), drift.map(end));
        }
        let fit = |p: usize| (0..=p.min(now.len())).rev().find(|&q| now.is_char_boundary(q)).unwrap_or(0);
        let (at, end) = (fit(at), fit(end.max(at)));
        replace(&mut txn, &text, &now, at, end, &edit.inserted);
        changes(&txn)
    }

    /// An anchor at the byte `at` of a text: a position that keeps to the
    /// letter after it, or at the very end, just after the last letter,
    /// whatever is written around it. Encoded: a first byte saying which,
    /// then the sticky index of that letter.
    pub fn anchor(&self, field: Field, at: usize) -> Option<Vec<u8>> {
        let txn = self.doc.transact();
        let text = self.text(&txn, field)?;
        stick(&txn, &text, &text.get_string(&txn), at)
    }

    /// Where an anchor in the text `field` stands now: a byte of it.
    pub fn resolve(&self, field: Field, anchor: &[u8]) -> Option<usize> {
        let txn = self.doc.transact();
        unstick(&txn, &self.text(&txn, field)?, anchor)
    }

    /// The text `field` stands for, if it exists.
    pub fn text<T: ReadTxn>(&self, txn: &T, field: Field) -> Option<TextRef> {
        let (id, key) = match field {
            Field::StoryTitle => return Some(self.title.clone()),
            Field::Title(id) => (id, "title"),
            Field::Text(id) => (id, "text"),
        };
        let Some(Out::YMap(map)) = self.nodes.get(txn, &id.to_string()) else { return None };
        match map.get(txn, key) {
            Some(Out::YText(text)) => Some(text),
            _ => None,
        }
    }
}

fn entry<T: ReadTxn>(txn: &T, id: u64, map: &MapRef) -> Entry {
    let string = |key: &str| match map.get(txn, key) {
        Some(Out::YText(t)) => t.get_string(txn),
        Some(Out::Any(yrs::Any::String(s))) => s.to_string(),
        _ => String::new(),
    };
    let level = match map.get(txn, "level") {
        Some(Out::Any(yrs::Any::Number(yrs::Number::Int(n)))) => n as usize,
        Some(Out::Any(yrs::Any::Number(yrs::Number::Float(n)))) => n as usize,
        _ => usize::MAX,
    };
    Entry {
        id,
        level,
        parent: string("parent").parse().ok(),
        rank: string("rank"),
        title: string("title"),
        text: string("text"),
        archived: flag(txn, map, "archived"),
        of: string("of").parse().ok(),
        name: string("name"),
        hidden: flag(txn, map, "hidden"),
        summary: string("summary"),
        color: string("color"),
    }
}

fn branch<T: ReadTxn>(txn: &T, id: u64, map: &MapRef) -> Branch {
    let string = |key: &str| match map.get(txn, key) {
        Some(Out::Any(yrs::Any::String(s))) => s.to_string(),
        _ => String::new(),
    };
    Branch { id, name: string("name"), picks: string("picks").split(',').filter_map(|p| p.parse().ok()).collect() }
}

/// What the transaction `txn` changed, as an update for the others; `None`
/// when it changed nothing. A deletion alone leaves the state vector as it
/// was, so its delete set counts too.
fn changes(txn: &TransactionMut) -> Option<Vec<u8>> {
    (!txn.insert_set().is_empty() || !txn.delete_set().is_empty()).then(|| txn.encode_update_v1())
}

/// An anchor at the byte `at` of `text`, which reads `now`.
fn stick<T: ReadTxn>(txn: &T, text: &TextRef, now: &str, at: usize) -> Option<Vec<u8>> {
    let at = (0..=at.min(now.len())).rev().find(|&b| now.is_char_boundary(b))?;
    let (after, letter) = match now[..at].chars().next_back() {
        Some(c) if at == now.len() => (1, at - c.len_utf8()),
        _ => (0, at),
    };
    let sticky = text.sticky_index(txn, units(now, letter), Assoc::After)?;
    Some([vec![after], sticky.encode_v1()].concat())
}

/// Where an anchor in `text` stands now: a byte of it.
fn unstick<T: ReadTxn>(txn: &T, text: &TextRef, anchor: &[u8]) -> Option<usize> {
    let (&after, sticky) = anchor.split_first()?;
    let sticky = StickyIndex::decode_v1(sticky).ok()?;
    let unit = sticky.get_offset(txn)?.index as usize;
    let now = text.get_string(txn);
    let mut units = 0;
    for (byte, c) in now.char_indices() {
        if units >= unit {
            return Some(if after == 0 { byte } else { byte + c.len_utf8() });
        }
        units += c.len_utf16();
    }
    Some(now.len())
}

/// The bytes a comment's anchors stand at in `text`, its beat's; nothing
/// for a reply, or a comment whose beat is gone.
fn resolved<T: ReadTxn>(txn: &T, text: Option<&TextRef>, map: &MapRef) -> (usize, usize) {
    let Some(text) = text else { return (0, 0) };
    let at = |key: &str| match map.get(txn, key) {
        Some(Out::Any(yrs::Any::Buffer(b))) => unstick(txn, text, &b),
        _ => None,
    };
    match (at("from"), at("to")) {
        (Some(from), Some(to)) => (from, to.max(from)),
        _ => (0, 0),
    }
}

fn review<T: ReadTxn>(txn: &T, id: u64, map: &MapRef) -> Review {
    let optional = |key: &str| match map.get(txn, key) {
        Some(Out::Any(yrs::Any::String(s))) => Some(s.to_string()),
        _ => None,
    };
    let string = |key: &str| optional(key).unwrap_or_default();
    let at = match map.get(txn, "at") {
        Some(Out::Any(yrs::Any::Number(yrs::Number::Float(n)))) => n,
        Some(Out::Any(yrs::Any::Number(yrs::Number::Int(n)))) => n as f64,
        _ => 0.0,
    };
    Review {
        id,
        beat: string("beat").parse().unwrap_or(0),
        reply_to: string("reply_to").parse().ok(),
        from: 0,
        to: 0,
        author: string("author"),
        text: string("text"),
        done: flag(txn, map, "done"),
        at,
        suggest: optional("suggest"),
        was: optional("was"),
    }
}

fn flag<T: ReadTxn>(txn: &T, map: &MapRef, key: &str) -> bool {
    matches!(map.get(txn, key), Some(Out::Any(yrs::Any::Bool(true))))
}

/// Makes `text` read `wanted`, by one splice.
fn splice_to(txn: &mut TransactionMut, text: &TextRef, wanted: &str) {
    let now = text.get_string(txn);
    let edit = Splice::between(&now, wanted);
    if !edit.is_empty() {
        replace(txn, text, &now, edit.at, edit.at + edit.removed, &edit.inserted);
    }
}

/// Which of `ranks` to keep: a longest run of them that rises strictly, as
/// they stand; a missing rank is never kept.
fn increasing(ranks: &[Option<&str>]) -> Vec<bool> {
    let n = ranks.len();
    // best[i]: the length of the longest rising run that ends at i.
    let mut best = vec![0usize; n];
    let mut from = vec![None; n];
    for i in 0..n {
        let Some(r) = ranks[i] else { continue };
        best[i] = 1;
        for j in 0..i {
            if ranks[j].is_some_and(|q| q < r) && best[j] + 1 > best[i] {
                best[i] = best[j] + 1;
                from[i] = Some(j);
            }
        }
    }
    let mut keep = vec![false; n];
    let mut at = (0..n).filter(|&i| best[i] > 0).max_by_key(|&i| best[i]);
    while let Some(i) = at {
        keep[i] = true;
        at = from[i];
    }
    keep
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Side;

    fn pair(story: &Story) -> (Shared, Shared) {
        let a = Shared::of(story);
        let b = Shared::default();
        b.apply(&a.encode()).unwrap();
        (a, b)
    }

    /// Sends each side what the other has.
    fn exchange(a: &Shared, b: &Shared) {
        let (ua, ub) = (a.encode(), b.encode());
        a.apply(&ub).unwrap();
        b.apply(&ua).unwrap();
    }

    fn ranks(s: &Shared) -> HashMap<u64, String> {
        let txn = s.doc.transact();
        s.nodes
            .iter(&txn)
            .filter_map(|(k, v)| match v {
                Out::YMap(m) => Some((k.parse().unwrap(), entry(&txn, 0, &m).rank)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_story_round_trips_with_its_variants_and_branches() {
        let mut story = crate::example::kerlaz();
        let scene = story.acts[0].children[0].id;
        let v = story.add_variant(scene).unwrap();
        story.branches.push(Branch { id: 9, name: "Fin sombre".into(), picks: vec![v] });
        story.lock = Some(crate::model::Lock { version: 2, pages: vec![(v, 3)], ..Default::default() });
        story.mirrors = vec![(scene, v)];
        let (a, b) = pair(&story);
        assert_eq!(a.read(), story);
        assert_eq!(b.read(), story);
        story.show_variant(scene);
        story.branches.clear();
        story.lock = None;
        story.mirrors.clear();
        a.write(&story);
        assert_eq!(a.read(), story);
    }

    #[test]
    fn splice_between_and_map() {
        let s = Splice::between("le chat dort", "le gros chat dort");
        assert_eq!(s, Splice { at: 3, removed: 0, inserted: "gros ".into() });
        assert_eq!((s.map(2), s.map(3), s.map(12)), (2, 3, 17));
        assert_eq!(Splice::between("aa", "aaa"), Splice { at: 2, removed: 0, inserted: "a".into() });
        assert_eq!(Splice::between("é", "è"), Splice { at: 0, removed: 2, inserted: "è".into() });
        assert!(Splice::between("même", "même").is_empty());
    }

    #[test]
    fn concurrent_edits_merge_letter_by_letter_and_block_by_block() {
        let story = crate::example::kerlaz();
        let (a, b) = pair(&story);
        let beat = story.acts[0].children[0].children[0].id;
        let text = story.acts[0].children[0].children[0].text.clone();
        // A types at the start of a beat, B at its end, and B adds a beat.
        a.splice(Field::Text(beat), &text, &Splice { at: 0, removed: 0, inserted: "Nuit. ".into() });
        b.splice(Field::Text(beat), &text, &Splice { at: text.len(), removed: 0, inserted: " Fin.".into() });
        let mut more = b.read();
        let scene = more.acts[0].children[0].id;
        let new = more.add(Some(scene), None).unwrap();
        b.write(&more);
        exchange(&a, &b);
        let (ra, rb) = (a.read(), b.read());
        assert_eq!(ra, rb);
        assert_eq!(ra.find(beat).unwrap().text, format!("Nuit. {text} Fin."));
        assert!(ra.find(new).is_some());
    }

    #[test]
    fn a_scene_shows_one_variant_when_two_people_switch_it_at_once() {
        let mut story = crate::example::kerlaz();
        let scene = story.acts[0].children[0].id;
        let v2 = story.add_variant(scene).unwrap();
        let v3 = story.add_variant(v2).unwrap();
        let (a, b) = pair(&story);
        let (mut sa, mut sb) = (a.read(), b.read());
        sa.show_variant(scene);
        sb.show_variant(v2);
        a.write(&sa);
        b.write(&sb);
        exchange(&a, &b);
        let now = a.read();
        let shown: Vec<u64> = now.live().iter().map(|l| l.id).filter(|id| [scene, v2, v3].contains(id)).collect();
        assert_eq!(shown.len(), 1, "one variant stands: {shown:?}");
        assert_eq!(now.picks(), shown);
        // Switching again leaves one not hidden, for all.
        let mut fixed = now.clone();
        fixed.show_variant(v3);
        let open: Vec<u64> = [scene, v2, v3].into_iter().filter(|&v| !fixed.find(v).unwrap().hidden).collect();
        assert_eq!(open, [v3]);
    }

    #[test]
    fn a_block_moved_by_two_lands_in_one_place() {
        let story = crate::example::kerlaz();
        let (a, b) = pair(&story);
        let scenes: Vec<u64> = story.acts[0].children.iter().map(|n| n.id).collect();
        let beat = story.acts[0].children[0].children[0].id;
        let (mut sa, mut sb) = (a.read(), b.read());
        assert!(sa.place(beat, scenes[1], Side::After));
        assert!(sb.place(beat, scenes[2], Side::After));
        a.write(&sa);
        b.write(&sb);
        exchange(&a, &b);
        let merged = a.read();
        assert_eq!(merged, b.read());
        let everywhere: usize =
            merged.acts.iter().map(|act| merged.subtree(act.id).iter().filter(|&&n| n == beat).count()).sum();
        assert_eq!(everywhere, 1);
        assert!([sa.parent(beat), sb.parent(beat)].contains(&merged.parent(beat)));
    }

    #[test]
    fn a_move_rewrites_one_rank() {
        let story = crate::example::kerlaz();
        let a = Shared::of(&story);
        let before = ranks(&a);
        let mut s = a.read();
        let scene = &s.acts[0].children[1];
        let (first, last) = (scene.children[0].id, scene.children.last().unwrap().id);
        assert!(s.place(first, last, Side::After));
        a.write(&s);
        assert_eq!(a.read(), s);
        let after = ranks(&a);
        assert_eq!(before.iter().filter(|(k, r)| after[*k] != **r).count(), 1);
    }

    #[test]
    fn an_edit_on_a_stale_text_lands_where_it_was_meant() {
        let story = crate::example::kerlaz();
        let a = Shared::of(&story);
        let beat = story.acts[0].children[0].children[0].id;
        let seen = a.read().find(beat).unwrap().text.clone();
        // Someone else prepends; the reader, unaware, inserts after the first word.
        a.splice(Field::Text(beat), &seen, &Splice { at: 0, removed: 0, inserted: "Hier. ".into() });
        let word = seen.find(' ').unwrap();
        a.splice(Field::Text(beat), &seen, &Splice { at: word, removed: 0, inserted: " (seule)".into() });
        let text = a.read().find(beat).unwrap().text.clone();
        assert!(text.starts_with(&format!("Hier. {} (seule) ", &seen[..word])), "{text}");
    }

    #[test]
    fn changes_travel_as_the_updates_that_made_them() {
        let story = crate::example::kerlaz();
        let (a, b) = pair(&story);
        let beat = story.acts[1].children[0].children[0].id;
        let seen = a.read().find(beat).unwrap().text.clone();
        let edit = Splice { at: 0, removed: 0, inserted: "Soudain, ".into() };
        b.apply(&a.splice(Field::Text(beat), &seen, &edit).unwrap()).unwrap();
        assert_eq!(a.read(), b.read());
        assert!(a.write(&a.read()).is_none());
        // An anchor after the first word keeps to it when text comes before.
        let anchor = a.anchor(Field::Text(beat), "Soudain,".len()).unwrap();
        a.splice(
            Field::Text(beat),
            &a.read().find(beat).unwrap().text,
            &Splice { at: 0, removed: 0, inserted: "Là. ".into() },
        );
        assert_eq!(a.resolve(Field::Text(beat), &anchor), Some("Là. Soudain,".len()));
        // At the very end too, where most typing happens.
        let len = a.read().find(beat).unwrap().text.len();
        let end = a.anchor(Field::Text(beat), len).unwrap();
        assert_eq!(a.resolve(Field::Text(beat), &end), Some(len));
        // Someone types after it: it stays after the letter it followed.
        let text = a.read().find(beat).unwrap().text.clone();
        a.splice(Field::Text(beat), &text, &Splice { at: len, removed: 0, inserted: " Encore.".into() });
        assert_eq!(a.resolve(Field::Text(beat), &end), Some(len));
    }

    #[test]
    fn reviews_travel_and_merge() {
        let story = crate::example::kerlaz();
        let (a, b) = pair(&story);
        let beat = story.acts[0].children[0].children[0].id;
        let mut sa = a.read();
        sa.reviews.push(Review::new(beat, 0, 4, "Ana", "Trop long", 2.0));
        a.write(&sa);
        let mut sb = b.read();
        sb.reviews.push(Review::new(beat, 0, 0, "Bo", "J'adore", 1.0));
        b.write(&sb);
        exchange(&a, &b);
        let merged = a.read();
        assert_eq!(merged, b.read());
        assert_eq!(merged.reviews.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(), ["J'adore", "Trop long"]);
        let mut done = merged.clone();
        done.reviews[1].done = true;
        done.reviews.remove(0);
        b.apply(&a.write(&done).unwrap()).unwrap();
        assert_eq!(b.read().reviews, done.reviews);
        assert!(a.write(&done).is_none());
        // The passage commented keeps to its letters when text comes before.
        let text = a.read().find(beat).unwrap().text.clone();
        let quote = text[..4].to_string();
        a.splice(Field::Text(beat), &text, &Splice { at: 0, removed: 0, inserted: "Là. ".into() });
        let now = a.read();
        let r = &now.reviews[0];
        assert_eq!(&now.find(beat).unwrap().text[r.from..r.to], quote);
        // A reply follows its comment.
        let mut more = now.clone();
        more.reviews.push(Review::reply(&now.reviews[0], "Bo", "D'accord", 3.0));
        b.apply(&a.write(&more).unwrap()).unwrap();
        assert_eq!(b.read().reviews[1].reply_to, Some(now.reviews[0].id));
    }

    #[test]
    fn a_suggestion_travels_and_its_acceptance_too() {
        let story = crate::example::kerlaz();
        let (a, b) = pair(&story);
        let beat = story.acts[0].children[0].children[0].id;
        let text = a.read().find(beat).unwrap().text.clone();
        let cut = text.find(' ').unwrap();
        let mut now = a.read();
        // From the first letter, where nothing stands before to hold to.
        now.reviews.push(Review { suggest: Some("Là".into()), ..Review::new(beat, 0, cut, "Ana", "", 1.0) });
        now.reviews.push(Review { suggest: Some(String::new()), ..Review::new(beat, cut, cut + 1, "Ana", "", 2.0) });
        b.apply(&a.write(&now).unwrap()).unwrap();
        assert_eq!(b.read().reviews, now.reviews);
        for id in [now.reviews[0].id, now.reviews[1].id] {
            let mut taken = b.read();
            assert!(taken.accept(id));
            a.apply(&b.write(&taken).unwrap()).unwrap();
            assert_eq!(a.read(), taken);
        }
        assert_eq!(a.read().find(beat).unwrap().text, format!("Là{}", &text[cut + 1..]));
        for id in [now.reviews[1].id, now.reviews[0].id] {
            let mut back = a.read();
            assert!(back.reopen(id));
            b.apply(&a.write(&back).unwrap()).unwrap();
        }
        assert_eq!(b.read(), now);
    }

    #[test]
    fn a_deletion_alone_travels() {
        let story = crate::example::kerlaz();
        let (a, b) = pair(&story);
        let beat = story.acts[0].children[0].children[0].id;
        let text = a.read().find(beat).unwrap().text.clone();
        let cut = a.splice(Field::Text(beat), &text, &Splice { at: 0, removed: 1, inserted: String::new() });
        b.apply(&cut.expect("a deletion is a change")).unwrap();
        assert_eq!(b.read().find(beat).unwrap().text, text[1..]);
        let mut less = a.read();
        less.remove(beat);
        b.apply(&a.write(&less).expect("a deletion is a change")).unwrap();
        assert!(b.read().find(beat).is_none());
    }

    #[test]
    fn a_block_under_a_deleted_parent_is_left_out() {
        let story = crate::example::kerlaz();
        let (a, b) = pair(&story);
        let act = story.acts[2].id;
        let mut sa = a.read();
        sa.remove(act);
        a.write(&sa);
        let mut sb = b.read();
        let scene = sb.add(Some(act), None).unwrap();
        b.write(&sb);
        exchange(&a, &b);
        assert_eq!(a.read(), b.read());
        assert!(a.read().find(scene).is_none());
    }

    #[test]
    fn the_title_page_and_a_scenes_summary_are_shared() {
        let (a, b) = pair(&crate::example::kerlaz());
        let mut story = a.read();
        (story.author, story.contact) = ("Anne".into(), "12, rue B\na@b.fr".into());
        let scene = &mut story.acts[0].children[0];
        (scene.summary, scene.color) = ("Elle part.".into(), crate::model::COLORS[1].into());
        b.apply(&a.write(&story).unwrap()).unwrap();
        assert_eq!(b.read(), story);
        story.contact.clear();
        a.write(&story);
        assert_eq!(a.read(), story);
    }
}
