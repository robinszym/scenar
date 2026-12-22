//! The story: a tree of blocks at three fixed levels, acts, scenes and beats,
//! that can be written, moved, archived and restored.
//!
//! Text lives in beats; acts and scenes group them. An archived block stays
//! in the tree, restorable, but it and everything below it count as
//! nonexistent: they are left out of [`Story::live`], hence out of the
//! numbering and of the dependency engine.
//!
//! A scene can have variants: sibling scenes that tell it another way, one
//! of them shown at a time, the others hidden. A hidden variant is left out
//! as an archived block is, but not binned. A branch names a choice of
//! variants across the story; adopting it keeps those and deletes the rest.
//!
//! The JSON of a [`Story`] is the file format, for the browser's storage as
//! for export and import.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::shared::Splice;

/// The version of the file format this code writes and reads.
pub const FORMAT: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Act,
    Scene,
    Beat,
}

impl Level {
    fn of_depth(depth: usize) -> Level {
        [Level::Act, Level::Scene, Level::Beat][depth]
    }

    pub fn child(self) -> Option<Level> {
        match self {
            Level::Act => Some(Level::Scene),
            Level::Scene => Some(Level::Beat),
            Level::Beat => None,
        }
    }

    /// Its name with the indefinite article: `un acte`.
    pub fn indefinite(self) -> &'static str {
        match self {
            Level::Act => "un acte",
            Level::Scene => "une scène",
            Level::Beat => "un beat",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Level::Act => "Acte",
            Level::Scene => "Scène",
            Level::Beat => "Beat",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: u64,
    #[serde(default)]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub archived: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Node>,
    /// For a variant, the scene it is a variant of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<u64>,
    /// For a variant, its name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// A variant not shown.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// For a scene, what happens in it, in a line.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub summary: String,
    /// For a scene, its colour in the plan, one of [`COLORS`].
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub color: String,
}

/// The colours a scene can take, as CSS names them.
pub const COLORS: [&str; 5] = ["#c94f4f", "#d9a03f", "#3f9a5a", "#4a7fc1", "#8e63b0"];

impl Node {
    /// A new block of `level`, and below it one new block of each lower
    /// level, so that it holds a beat to write in. Ids are drawn at random,
    /// below 2⁵³ so that JavaScript reads them exactly: blocks that several
    /// people add at once to a shared story must not share one.
    pub(crate) fn fresh(level: Level) -> Node {
        let id = fastrand::u64(1..1 << 53);
        let title = match level {
            Level::Act => "Nouvel acte",
            Level::Scene => "Nouvelle scène",
            Level::Beat => "",
        };
        let children = level.child().map(|l| vec![Node::fresh(l)]).unwrap_or_default();
        Node { id, title: title.into(), children, ..Node::default() }
    }

    /// Whether it counts: neither archived nor a hidden variant.
    pub fn counts(&self) -> bool {
        !self.archived && !self.hidden
    }

    /// A copy of it and of all below it, under new ids; the variants below
    /// it are variants of the copies.
    fn copy(&self) -> Node {
        let mut children: Vec<Node> = self.children.iter().map(Node::copy).collect();
        let new: HashMap<u64, u64> = self.children.iter().map(|c| c.id).zip(children.iter().map(|c| c.id)).collect();
        for c in &mut children {
            c.of = c.of.and_then(|first| new.get(&first).copied());
        }
        Node { id: fastrand::u64(1..1 << 53), children, ..self.clone() }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Story {
    pub format: u32,
    pub title: String,
    /// Who wrote it and how to reach them, for the title page.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub author: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub contact: String,
    pub acts: Vec<Node>,
    /// The readers' notes, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reviews: Vec<Review>,
    /// The choices of variants kept under a name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub branches: Vec<Branch>,
    /// The pages as they were numbered once locked, if they are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lock: Option<Lock>,
    /// Scenes set to answer each other, by hand, as on a Storyclock.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mirrors: Vec<(u64, u64)>,
}

/// Locked pages, as a production numbers them: each keeps its number, what
/// grows past it goes on A pages (`12A`), and what shrinks away leaves its
/// number on the page before (`12-13`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Lock {
    /// The version kept when the pages were locked: revisions are marked
    /// against it.
    pub version: u32,
    /// The block opening each page after the first, with its number.
    pub pages: Vec<(u64, u32)>,
    /// Each scene then there, by its first variant, with its number.
    #[serde(default)]
    pub scenes: Vec<(u64, String)>,
    /// How many revisions were handed out since: the one being written has
    /// the colour [`Lock::revision`] says.
    #[serde(default)]
    pub round: usize,
}

/// The revisions in the order productions hand them out: the name of each
/// one's paper and its colour, from 0 to 1.
const REVISIONS: [(&str, [f32; 3]); 6] = [
    ("bleue", [0.85, 0.92, 1.0]),
    ("rose", [1.0, 0.88, 0.92]),
    ("jaune", [1.0, 0.98, 0.8]),
    ("verte", [0.86, 0.96, 0.86]),
    ("dorée", [0.98, 0.9, 0.7]),
    ("saumon", [1.0, 0.86, 0.78]),
];

impl Lock {
    /// The revision being written, `ahead` revisions from now.
    pub fn revision(&self, ahead: usize) -> (&'static str, [f32; 3]) {
        REVISIONS[(self.round + ahead) % REVISIONS.len()]
    }
}

/// A scene's number once they are locked, and those of the scenes gone
/// that came before it; `scene` is `None` for those that came last.
#[derive(Clone, Debug, PartialEq)]
pub struct Numbered {
    pub scene: Option<u64>,
    pub number: String,
    pub gone: Vec<String>,
}

/// A choice of variants across the story, under a name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Branch {
    pub id: u64,
    pub name: String,
    /// The variant shown in each scene that has some.
    pub picks: Vec<u64>,
}

/// A reader's comment on a passage of a beat, open until someone resolves
/// it, or a reply to one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Review {
    pub id: u64,
    pub beat: u64,
    /// The comment this one replies to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<u64>,
    /// The passage commented, bytes of the beat's text; empty for a reply.
    #[serde(default)]
    pub from: usize,
    #[serde(default)]
    pub to: usize,
    #[serde(default)]
    pub author: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub done: bool,
    /// When it was written, in milliseconds since the epoch.
    #[serde(default)]
    pub at: f64,
    /// What a suggestion would put in the place of the passage, empty to cut
    /// it; `None` for a comment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggest: Option<String>,
    /// Once a suggestion is accepted, the passage it replaced.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub was: Option<String>,
}

impl Review {
    /// A comment on the bytes `from..to` of the beat `beat`.
    pub fn new(beat: u64, from: usize, to: usize, author: &str, text: &str, at: f64) -> Review {
        Review {
            id: fastrand::u64(1..1 << 53),
            beat,
            reply_to: None,
            from,
            to,
            author: author.into(),
            text: text.into(),
            done: false,
            at,
            suggest: None,
            was: None,
        }
    }

    /// A reply to `to`.
    pub fn reply(to: &Review, author: &str, text: &str, at: f64) -> Review {
        Review { reply_to: Some(to.id), from: 0, to: 0, ..Review::new(to.beat, 0, 0, author, text, at) }
    }
}

/// Where the bytes `from..to` of the text `then` stand in `now`, the same
/// letters rewritten around: where the edits between the two take them, else
/// where they read the same if at one place only.
pub fn locate(then: &str, from: usize, to: usize, now: &str) -> Option<(usize, usize)> {
    let passage = then.get(from..to).filter(|p| !p.is_empty())?;
    let drift = Splice::between(then, now);
    let (a, b) = (drift.map(from), drift.map(to));
    if now.get(a..b) == Some(passage) {
        return Some((a, b));
    }
    let mut hits = now.match_indices(passage);
    let (at, _) = hits.next()?;
    hits.next().is_none().then_some((at, at + passage.len()))
}

/// Before or after a block, where a moved block lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Before,
    After,
}

/// A block that exists, that is, neither archived nor below an archived one.
#[derive(Clone, Debug, PartialEq)]
pub struct Live {
    pub id: u64,
    pub level: Level,
    pub parent: Option<u64>,
    /// Its rank among the living blocks of its parent, from 1.
    pub number: usize,
    /// Its place in the story: `II`, `II.3`, `II.3.1`.
    pub label: String,
}

impl Story {
    /// One act holding one scene holding one empty beat.
    pub fn blank() -> Story {
        let mut story = Story { format: FORMAT, title: "Sans titre".into(), ..Story::default() };
        story.add(None, None);
        story
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("a story serializes")
    }

    /// Reads a story, refusing one this code cannot have written.
    pub fn from_json(json: &str) -> Result<Story, String> {
        let story: Story = serde_json::from_str(json).map_err(|e| format!("JSON illisible : {e}"))?;
        if story.format != FORMAT {
            return Err(format!("format {} inconnu (attendu : {FORMAT})", story.format));
        }
        fn check(nodes: &[Node], depth: usize, ids: &mut Vec<u64>) -> Result<(), String> {
            for n in nodes {
                if depth > 2 {
                    return Err("un beat ne contient pas de blocs".into());
                }
                if ids.contains(&n.id) {
                    return Err(format!("identifiant {} en double", n.id));
                }
                ids.push(n.id);
                check(&n.children, depth + 1, ids)?;
            }
            Ok(())
        }
        check(&story.acts, 0, &mut Vec::new())?;
        Ok(story)
    }

    /// The indices that lead from the acts to the block `id`.
    fn path(&self, id: u64) -> Option<Vec<usize>> {
        fn search(nodes: &[Node], id: u64, path: &mut Vec<usize>) -> bool {
            for (i, n) in nodes.iter().enumerate() {
                path.push(i);
                if n.id == id || search(&n.children, id, path) {
                    return true;
                }
                path.pop();
            }
            false
        }
        let mut path = Vec::new();
        search(&self.acts, id, &mut path).then_some(path)
    }

    fn at(&self, path: &[usize]) -> &Node {
        let mut node = &self.acts[path[0]];
        for &i in &path[1..] {
            node = &node.children[i];
        }
        node
    }

    /// The children of the block at `parent`, or the acts for the empty path.
    fn list_mut(&mut self, parent: &[usize]) -> &mut Vec<Node> {
        let mut list = &mut self.acts;
        for &i in parent {
            list = &mut list[i].children;
        }
        list
    }

    pub fn find(&self, id: u64) -> Option<&Node> {
        self.path(id).map(|p| self.at(&p))
    }

    pub(crate) fn find_mut(&mut self, id: u64) -> Option<&mut Node> {
        let path = self.path(id)?;
        let (&last, parent) = path.split_last()?;
        Some(&mut self.list_mut(parent)[last])
    }

    pub fn level(&self, id: u64) -> Option<Level> {
        self.path(id).map(|p| Level::of_depth(p.len() - 1))
    }

    pub fn parent(&self, id: u64) -> Option<u64> {
        let path = self.path(id)?;
        (path.len() > 1).then(|| self.at(&path[..path.len() - 1]).id)
    }

    /// The ids of `id` and of every block below it.
    pub fn subtree(&self, id: u64) -> Vec<u64> {
        fn collect(n: &Node, out: &mut Vec<u64>) {
            out.push(n.id);
            n.children.iter().for_each(|c| collect(c, out));
        }
        let mut out = Vec::new();
        if let Some(n) = self.find(id) {
            collect(n, &mut out);
        }
        out
    }

    /// What names a block in a list: its title, or for an untitled beat the
    /// start of its text.
    pub fn label(&self, id: u64) -> String {
        let Some(n) = self.find(id) else {
            return String::new();
        };
        if !n.title.trim().is_empty() {
            return n.title.clone();
        }
        let words: Vec<&str> = n.text.split_whitespace().collect();
        match words.len() {
            0 => "(beat vide)".into(),
            1..=5 => words.join(" "),
            _ => format!("{}…", words[..5].join(" ")),
        }
    }

    /// Adds a new block, with a beat below it, as the last child of `parent`
    /// (a new act when `None`), or right after its child `after`. Returns its
    /// id, or `None` when `parent` is a beat or does not exist.
    pub fn add(&mut self, parent: Option<u64>, after: Option<u64>) -> Option<u64> {
        let (level, path) = match parent {
            None => (Level::Act, Vec::new()),
            Some(p) => (self.level(p)?.child()?, self.path(p)?),
        };
        let node = Node::fresh(level);
        let id = node.id;
        let list = self.list_mut(&path);
        let at = after.and_then(|a| list.iter().position(|n| n.id == a)).map_or(list.len(), |i| i + 1);
        list.insert(at, node);
        Some(id)
    }

    /// Starts a scene in the middle of another: the bytes `heading` of the
    /// `beat` become its title, and what comes after, its beats. Returns the
    /// beat it opens on, new, with what was left of the text.
    /// shortcut: a comment on that rest stays on the first beat, without its
    /// passage; move it along if it happens.
    pub fn scene_from(&mut self, beat: u64, heading: std::ops::Range<usize>) -> Option<u64> {
        let path = self.path(beat).filter(|p| p.len() == 3)?;
        let text = self.at(&path).text.clone();
        let (act, scene) = (self.parent(self.parent(beat)?), self.parent(beat));
        let list = self.list_mut(&path[..2]);
        let mut beats = list.split_off(path[2] + 1);
        let first = Node { text: text[heading.end..].trim_start().into(), ..Node::fresh(Level::Beat) };
        let id = first.id;
        beats.insert(0, first);
        let before = text[..heading.start].trim_end();
        if before.is_empty() && list[..path[2]].iter().any(Node::counts) {
            list.pop();
        } else {
            list[path[2]].text = before.into();
        }
        let new = self.add(act, scene)?;
        let new = self.find_mut(new)?;
        (new.title, new.children) = (text[heading].trim().to_uppercase(), beats);
        Some(id)
    }

    pub fn set_archived(&mut self, id: u64, archived: bool) {
        if let Some(n) = self.find_mut(id) {
            n.archived = archived;
        }
    }

    /// Deletes a block and everything below it, for good.
    pub fn remove(&mut self, id: u64) -> Option<Node> {
        let path = self.path(id)?;
        let (&last, parent) = path.split_last()?;
        Some(self.list_mut(parent).remove(last))
    }

    /// Swaps a block with its nearest living sibling on `side`, skipping
    /// archived ones. Returns whether it moved.
    pub fn step(&mut self, id: u64, side: Side) -> bool {
        let Some(path) = self.path(id) else {
            return false;
        };
        let (&i, parent) = path.split_last().expect("a path is never empty");
        let list = self.list_mut(parent);
        let other = match side {
            Side::Before => (0..i).rev().find(|&j| !list[j].archived),
            Side::After => (i + 1..list.len()).find(|&j| !list[j].archived),
        };
        other.map(|j| list.swap(i, j)).is_some()
    }

    /// Whether `id` can be dropped on `target`: beside a block of its level,
    /// or into a block of the level above.
    pub fn can_place(&self, id: u64, target: u64) -> bool {
        match (self.level(id), self.level(target)) {
            (Some(l), Some(t)) => id != target && (l == t || t.child() == Some(l)),
            _ => false,
        }
    }

    /// Moves `id` to `side` of `target` when they share a level, or to the end
    /// of `target` when it is one level up. Returns whether it moved.
    pub fn place(&mut self, id: u64, target: u64, side: Side) -> bool {
        if !self.can_place(id, target) {
            return false;
        }
        let beside = self.level(id) == self.level(target);
        let node = self.remove(id).expect("can_place found it");
        let path = self.path(target).expect("target is not below id");
        if beside {
            let (&i, parent) = path.split_last().expect("a path is never empty");
            self.list_mut(parent).insert(i + (side == Side::After) as usize, node);
        } else {
            self.list_mut(&path).push(node);
        }
        true
    }

    /// The living blocks, in story order: each before its children.
    pub fn live(&self) -> Vec<Live> {
        fn walk(
            nodes: &[Node],
            depth: usize,
            parent: Option<u64>,
            prefix: &str,
            shadowed: &HashSet<u64>,
            out: &mut Vec<Live>,
        ) {
            let living = nodes.iter().filter(|n| n.counts() && !shadowed.contains(&n.id));
            for (number, n) in living.enumerate().map(|(i, n)| (i + 1, n)) {
                let label = if depth == 0 { roman(number) } else { format!("{prefix}.{number}") };
                out.push(Live { id: n.id, level: Level::of_depth(depth), parent, number, label: label.clone() });
                walk(&n.children, depth + 1, Some(n.id), &label, shadowed, out);
            }
        }
        let mut out = Vec::new();
        walk(&self.acts, 0, None, "", &self.shadowed(), &mut out);
        out
    }

    /// The variants not hidden that do not count all the same: when two
    /// people show two variants of a scene at once, both end up shown, and
    /// only the first, as [`Story::variants`] orders them, stands.
    pub fn shadowed(&self) -> HashSet<u64> {
        let mut groups: HashMap<u64, Vec<&Node>> = HashMap::new();
        let mut by_id: HashMap<u64, &Node> = HashMap::new();
        for n in self.subtree_all() {
            by_id.insert(n.id, n);
            if let Some(first) = n.of {
                groups.entry(first).or_default().push(n);
            }
        }
        let mut out = HashSet::new();
        for (first, variants) in groups {
            let mut shown = by_id.get(&first).into_iter().copied().chain(variants).filter(|n| !n.hidden);
            shown.next();
            out.extend(shown.map(|n| n.id));
        }
        out
    }

    /// The variants of the scene `id`, itself included, the first one
    /// first: one when it has none.
    pub fn variants(&self, id: u64) -> Vec<u64> {
        let Some(first) = self.find(id).map(|n| n.of.unwrap_or(id)) else { return Vec::new() };
        let mut out = vec![first];
        out.extend(self.subtree_all().filter(|n| n.of == Some(first)).map(|n| n.id));
        out
    }

    /// Every block, in story order, whatever its state.
    pub(crate) fn subtree_all(&self) -> impl Iterator<Item = &Node> {
        fn walk<'a>(nodes: &'a [Node], out: &mut Vec<&'a Node>) {
            for n in nodes {
                out.push(n);
                walk(&n.children, out);
            }
        }
        let mut out = Vec::new();
        walk(&self.acts, &mut out);
        out.into_iter()
    }

    /// The variant shown in each scene that has some.
    pub fn picks(&self) -> Vec<u64> {
        self.acts
            .iter()
            .flat_map(|a| &a.children)
            .filter(|n| n.of.is_none() && self.variants(n.id).len() > 1)
            .filter_map(|n| self.variants(n.id).into_iter().find(|&v| self.find(v).is_some_and(|v| !v.hidden)))
            .collect()
    }

    /// Adds a variant of the scene `id`, a copy of it, and shows it in its
    /// place. Returns its id.
    pub fn add_variant(&mut self, id: u64) -> Option<u64> {
        let first = self.variants(id).first().copied()?;
        let count = self.variants(id).len();
        let mut copy = self.find(id)?.copy();
        (copy.of, copy.name) = (Some(first), format!("Variante {}", count + 1));
        let new = copy.id;
        let path = self.path(id)?;
        let (&i, parent) = path.split_last()?;
        self.list_mut(parent).insert(i + 1, copy);
        self.hide_all_but(new);
        Some(new)
    }

    /// Names the variant `id`.
    pub fn name_variant(&mut self, id: u64, name: &str) {
        if let Some(n) = self.find_mut(id).filter(|n| n.of.is_some()) {
            n.name = name.into();
        }
    }

    /// Adds a variant of the scene `id`, as [`Story::add_variant`], and a
    /// branch of its name that holds the choice of variants made with it.
    pub fn branch_off(&mut self, id: u64) -> Option<u64> {
        let v = self.add_variant(id)?;
        let name = self.find(v)?.name.clone();
        self.branches.push(Branch { id: fastrand::u64(1..1 << 53), name, picks: self.picks() });
        Some(v)
    }

    pub fn set_summary(&mut self, id: u64, summary: &str) {
        if let Some(n) = self.find_mut(id) {
            n.summary = summary.into();
        }
    }

    /// Gives the scene `id` the colour after its own, or after the last, none.
    pub fn next_color(&mut self, id: u64) {
        if let Some(n) = self.find_mut(id) {
            let next = COLORS.iter().position(|c| *c == n.color).map_or(0, |i| i + 1);
            n.color = COLORS.get(next).copied().unwrap_or_default().into();
        }
    }

    /// Has the speech that opens the beat `id` said at once with the one
    /// before, or no longer.
    pub fn toggle_dual(&mut self, id: u64) {
        if let Some(text) = self.find(id).map(|n| n.text.clone()) {
            self.rewrite(id, 0, text.len(), &crate::fountain::toggle_dual(&text));
        }
    }

    /// Gives the element `key` these other names, in its first tag.
    pub fn set_aliases(&mut self, key: &str, aliases: &[String]) {
        let mut aliases = aliases;
        for n in self.live() {
            let Some(text) = self.find(n.id).map(|n| n.text.clone()) else { continue };
            if let Some(with) = crate::engine::with_aliases(&text, key, aliases) {
                self.rewrite(n.id, 0, text.len(), &with);
                aliases = &[];
            }
        }
    }

    /// Shows the variant `id` in the place of the one shown.
    pub fn show_variant(&mut self, id: u64) {
        let shown = self.variants(id).into_iter().find(|&v| self.find(v).is_some_and(|v| !v.hidden));
        let Some(shown) = shown.filter(|&s| s != id) else { return };
        let mut node = self.remove(id).expect("a variant of a scene there");
        node.hidden = false;
        let path = self.path(shown).expect("the variant shown");
        let (&i, parent) = path.split_last().expect("a path is never empty");
        self.list_mut(parent).insert(i + 1, node);
        self.hide_all_but(id);
    }

    /// Hides every variant of the scene of `id` but `id`.
    fn hide_all_but(&mut self, id: u64) {
        for v in self.variants(id).into_iter().filter(|&v| v != id) {
            if let Some(n) = self.find_mut(v) {
                n.hidden = true;
            }
        }
    }

    /// Shows each of the variants `picks` that is still there.
    pub fn show_branch(&mut self, picks: &[u64]) {
        for &p in picks {
            if self.find(p).is_some() {
                self.show_variant(p);
            }
        }
    }

    /// Keeps the variants `picks` for good: each is shown and becomes the
    /// scene, its other variants deleted. Branches lose the choices that no
    /// longer are, and go when none is left.
    pub fn adopt(&mut self, picks: &[u64]) {
        for &p in picks {
            if self.find(p).is_none() {
                continue;
            }
            self.show_variant(p);
            for v in self.variants(p).into_iter().filter(|&v| v != p) {
                self.remove(v);
            }
            let node = self.find_mut(p).expect("shown");
            (node.of, node.name) = (None, String::new());
        }
        let mut branches = std::mem::take(&mut self.branches);
        branches.retain_mut(|b| {
            b.picks.retain(|&p| self.variants(p).len() > 1);
            !b.picks.is_empty()
        });
        self.branches = branches;
    }

    /// Puts `with` in the place of the bytes `from..to` of the beat `beat`,
    /// the comments on it keeping to their passages.
    pub(crate) fn rewrite(&mut self, beat: u64, from: usize, to: usize, with: &str) {
        let Some(node) = self.find_mut(beat) else { return };
        let mut text = node.text.clone();
        text.replace_range(from..to, with);
        let edit = Splice::between(&node.text, &text);
        node.text = text;
        for r in self.reviews.iter_mut().filter(|r| r.beat == beat) {
            (r.from, r.to) = (edit.map(r.from), edit.map(r.to));
        }
    }

    /// Accepts the suggestion `id`: its text takes the place of the passage,
    /// which it keeps. Returns whether it could.
    pub fn accept(&mut self, id: u64) -> bool {
        let Some(r) = self.reviews.iter().find(|r| r.id == id && r.was.is_none()).cloned() else { return false };
        let was = self.find(r.beat).and_then(|n| n.text.get(r.from..r.to)).map(str::to_string);
        let (Some(with), Some(was)) = (r.suggest, was.filter(|w| !w.is_empty())) else { return false };
        self.rewrite(r.beat, r.from, r.to, &with);
        let review = self.reviews.iter_mut().find(|x| x.id == id).expect("found above");
        (review.from, review.to) = (r.from, r.from + with.len());
        (review.done, review.was) = (true, Some(was));
        true
    }

    /// Opens again a suggestion settled; accepted, the passage it replaced
    /// comes back, unless it was rewritten since. Returns whether it could.
    pub fn reopen(&mut self, id: u64) -> bool {
        let Some(r) = self.reviews.iter().find(|r| r.id == id).cloned() else { return false };
        if let Some(was) = &r.was {
            if self.find(r.beat).and_then(|n| n.text.get(r.from..r.to)) != r.suggest.as_deref() {
                return false;
            }
            self.rewrite(r.beat, r.from, r.to, was);
        }
        let review = self.reviews.iter_mut().find(|x| x.id == id).expect("found above");
        if let Some(was) = &r.was {
            (review.from, review.to) = (r.from, r.from + was.len());
        }
        (review.done, review.was) = (false, None);
        true
    }

    /// Takes in the thread of `head`, a comment on this story as it was in
    /// `then`, with its replies; its passage is found again if it can be.
    /// Returns whether it was.
    pub fn take_in(&mut self, then: &Story, head: u64) -> bool {
        let mut found = false;
        for r in then.reviews.iter().filter(|r| r.id == head || r.reply_to == Some(head)) {
            let mut r = r.clone();
            if r.id == head {
                let text = |s: &Story| s.find(r.beat).map(|n| n.text.clone()).unwrap_or_default();
                let at = locate(&text(then), r.from, r.to, &text(self));
                found = at.is_some();
                (r.from, r.to) = at.unwrap_or((0, 0));
            }
            if !self.reviews.iter().any(|x| x.id == r.id) {
                self.reviews.push(r);
            }
        }
        found
    }

    /// The scenes there, each by its first variant, with the numbers to lock:
    /// those they have, or their rank.
    pub fn numbered(&self) -> Vec<(u64, String)> {
        let has = self.scene_numbers();
        let scenes = self.live().into_iter().filter(|n| n.level == Level::Scene).enumerate();
        scenes
            .map(|(i, n)| {
                let number = has.iter().find(|s| s.scene == Some(n.id)).map(|s| s.number.clone());
                (self.first_variant(n.id), number.unwrap_or_else(|| (i + 1).to_string()))
            })
            .collect()
    }

    fn first_variant(&self, id: u64) -> u64 {
        self.find(id).and_then(|n| n.of).unwrap_or(id)
    }

    /// The numbers of the scenes, in reading order, once they are locked:
    /// each keeps its own, one added takes the next letter after the scene
    /// before it (`28A`).
    pub fn scene_numbers(&self) -> Vec<Numbered> {
        let locked = self.lock.as_ref().map_or(&[][..], |l| &l.scenes);
        if locked.is_empty() {
            return Vec::new();
        }
        let live: Vec<(u64, u64)> = self
            .live()
            .into_iter()
            .filter(|n| n.level == Level::Scene)
            .map(|n| (n.id, self.first_variant(n.id)))
            .collect();
        let there = |first: u64| live.iter().any(|l| l.1 == first);
        let mut taken: HashSet<String> = locked.iter().map(|l| l.1.clone()).collect();
        // The scenes gone, each waiting for the locked one that followed.
        let mut before: HashMap<Option<u64>, Vec<String>> = HashMap::new();
        for (i, (first, number)) in locked.iter().enumerate() {
            if !there(*first) {
                let next = locked[i..].iter().map(|l| l.0).find(|&f| there(f));
                before.entry(next).or_default().push(number.clone());
            }
        }
        let mut last = String::new();
        let mut out: Vec<Numbered> = Vec::new();
        for (id, first) in live {
            let number = match locked.iter().find(|l| l.0 == first) {
                Some((_, number)) => number.clone(),
                None => {
                    let base = last.trim_end_matches(|c: char| c.is_ascii_uppercase());
                    let base = if base.is_empty() { "0" } else { base };
                    // shortcut: past Z, a scene has its place and no letter; no script adds 26 at one place.
                    let free = ('A'..='Z').map(|c| format!("{base}{c}")).find(|n| !taken.contains(n));
                    free.unwrap_or_else(|| base.into())
                }
            };
            taken.insert(number.clone());
            last = number.clone();
            out.push(Numbered { scene: Some(id), number, gone: before.remove(&Some(first)).unwrap_or_default() });
        }
        if let Some(gone) = before.remove(&None) {
            out.push(Numbered { scene: None, number: String::new(), gone });
        }
        out
    }

    /// The archived blocks, as the bin lists them: each topmost one, not
    /// what lies below it.
    pub fn archived(&self) -> Vec<(u64, Level)> {
        fn walk(nodes: &[Node], depth: usize, out: &mut Vec<(u64, Level)>) {
            for n in nodes.iter().filter(|n| !n.hidden) {
                if n.archived {
                    out.push((n.id, Level::of_depth(depth)));
                } else {
                    walk(&n.children, depth + 1, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.acts, 0, &mut out);
        out
    }
}

/// Whether an act's title only says its number, `Acte II` for `II`: then
/// the number need not be shown beside it.
pub fn restates(label: &str, title: &str) -> bool {
    title.trim().to_lowercase() == format!("acte {}", label.to_lowercase())
}

/// `n` in Roman numerals, for acts.
fn roman(mut n: usize) -> String {
    const DIGITS: [(usize, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut out = String::new();
    for (value, digit) in DIGITS {
        while n >= value {
            out.push_str(digit);
            n -= value;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two acts; the first holds scenes 2 and 5, of beats 3, 4 and 6.
    fn story() -> Story {
        let beat = |id| Node { id, text: format!("beat {id}"), ..Node::default() };
        let node = |id, children| Node { id, title: format!("n{id}"), children, ..Node::default() };
        Story {
            format: FORMAT,
            title: "t".into(),
            acts: vec![node(1, vec![node(2, vec![beat(3), beat(4)]), node(5, vec![beat(6)])]), node(7, vec![])],
            ..Story::default()
        }
    }

    #[test]
    fn an_act_title_restates_its_number_only_when_that_is_all_it_says() {
        assert!(restates("II", "ACTE II") && restates("II", " acte ii "));
        assert!(!restates("II", "Acte II — La fuite") && !restates("I", "Acte II"));
    }

    #[test]
    fn a_variant_stands_in_the_place_of_its_scene_and_adopting_it_deletes_the_others() {
        let mut s = story();
        let v = s.add_variant(2).unwrap();
        assert_eq!(s.variants(2), [2, v]);
        assert_eq!(s.variants(v), [2, v]);
        assert_eq!(children(&s, 1)[..2], [2, v]);
        assert_eq!(labels(&s)[1], (v, "I.1".into()));
        assert!(s.find(v).unwrap().children[0].id != 3, "a variant's beats are its own");
        assert_eq!(s.picks(), [v]);
        assert!(s.archived().is_empty(), "a hidden variant is not in the bin");
        // Moved, the scene shown takes its variants' place along.
        s.step(5, Side::Before);
        assert_eq!(children(&s, 1), [2, 5, v]);
        s.show_variant(2);
        assert_eq!(children(&s, 1), [5, v, 2]);
        assert_eq!(s.picks(), [2]);
        assert_eq!(labels(&s)[1].0, 5);
        s.branches.push(Branch { id: 1, name: "b".into(), picks: vec![v] });
        s.show_branch(&[v, 99]);
        assert_eq!(s.picks(), [v]);
        s.adopt(&[v]);
        assert!(s.branches.is_empty(), "a branch with nothing left to choose goes");
        assert_eq!(children(&s, 1), [5, v]);
        assert_eq!(s.variants(v), [v]);
        assert!(s.picks().is_empty() && s.find(2).is_none());
    }

    /// A suggestion on the bytes `from..to` of the beat `beat`.
    fn suggestion(beat: u64, from: usize, to: usize, with: &str) -> Review {
        Review { suggest: Some(with.into()), ..Review::new(beat, from, to, "Ana", "", 1.0) }
    }

    #[test]
    fn an_accepted_suggestion_replaces_its_passage_and_reopened_gives_it_back() {
        let mut s = story();
        s.find_mut(3).unwrap().text = "Léa entre vite et sort.".into();
        let at = |s: &Story, w: &str| s.find(3).unwrap().text.find(w).unwrap();
        let (a, b) = (at(&s, "vite"), at(&s, " et sort"));
        let r = suggestion(3, a, b, "à pas lents");
        let id = r.id;
        s.reviews = vec![r, Review::new(3, b + 4, b + 8, "Bo", "Où ?", 2.0)];
        assert!(s.accept(id));
        assert_eq!(s.find(3).unwrap().text, "Léa entre à pas lents et sort.");
        assert_eq!(s.reviews[0].was.as_deref(), Some("vite"));
        let on = |s: &Story, i: usize| s.find(3).unwrap().text[s.reviews[i].from..s.reviews[i].to].to_string();
        assert_eq!((on(&s, 0).as_str(), on(&s, 1).as_str()), ("à pas lents", "sort"));
        assert!(!s.accept(id), "once");
        assert!(s.reopen(id));
        assert_eq!(s.find(3).unwrap().text, "Léa entre vite et sort.");
        assert_eq!((on(&s, 0).as_str(), on(&s, 1).as_str(), s.reviews[0].done), ("vite", "sort", false));
        // Rewritten since, it does not come back over what was written.
        s.accept(id);
        let from = s.reviews[0].from;
        s.find_mut(3).unwrap().text.replace_range(from..from + 2, "A");
        assert!(!s.reopen(id));
    }

    #[test]
    fn a_suggestion_can_cut_its_passage() {
        let mut s = story();
        let r = suggestion(3, 0, 5, "");
        let id = r.id;
        s.reviews.push(r);
        assert!(s.accept(id));
        assert_eq!(s.find(3).unwrap().text, "3");
        assert!(s.reopen(id));
        assert_eq!(s.find(3).unwrap().text, "beat 3");
    }

    #[test]
    fn a_comment_on_an_earlier_version_finds_its_passage_again() {
        assert_eq!(locate("a bc d", 2, 4, "a bc d"), Some((2, 4)));
        assert_eq!(locate("a bc d", 2, 4, "Là, a bc d !"), Some((7, 9)), "with text around");
        assert_eq!(locate("a bc d", 2, 4, "a bX d"), None, "rewritten");
        assert_eq!(locate("a bc d", 2, 4, "bc, X bc"), None, "at two places");
        let (mut then, mut now) = (story(), story());
        now.find_mut(3).unwrap().text = "Un beat 3 de plus".into();
        let r = suggestion(3, 0, 4, "BEAT");
        let id = r.id;
        then.reviews = vec![r.clone(), Review::reply(&r, "Bo", "Oui", 2.0)];
        assert!(now.take_in(&then, id) && now.reviews.len() == 2);
        assert!(now.accept(id));
        assert_eq!(now.find(3).unwrap().text, "Un BEAT 3 de plus");
    }

    fn labels(s: &Story) -> Vec<(u64, String)> {
        s.live().into_iter().map(|l| (l.id, l.label)).collect()
    }

    fn children(s: &Story, id: u64) -> Vec<u64> {
        s.find(id).unwrap().children.iter().map(|n| n.id).collect()
    }

    #[test]
    fn live_numbers_the_tree_and_skips_archived_blocks_with_their_children() {
        let mut s = story();
        assert_eq!(
            labels(&s),
            [(1, "I"), (2, "I.1"), (3, "I.1.1"), (4, "I.1.2"), (5, "I.2"), (6, "I.2.1"), (7, "II")]
                .map(|(i, l)| (i, l.to_string()))
        );
        s.set_archived(2, true);
        assert_eq!(labels(&s), [(1, "I"), (5, "I.1"), (6, "I.1.1"), (7, "II")].map(|(i, l)| (i, l.to_string())));
        assert_eq!(s.archived(), [(2, Level::Scene)]);
    }

    #[test]
    fn step_skips_archived_siblings() {
        let mut s = story();
        let new = s.add(Some(2), None).unwrap();
        s.set_archived(4, true);
        assert!(s.step(new, Side::Before));
        assert_eq!(children(&s, 2), [new, 4, 3]);
        assert!(!s.step(new, Side::Before));
    }

    #[test]
    fn place_beside_same_level_and_into_the_level_above() {
        let mut s = story();
        assert!(s.place(6, 3, Side::Before));
        assert_eq!(children(&s, 2), [6, 3, 4]);
        assert!(!s.place(3, 7, Side::After));
        assert!(s.place(5, 7, Side::Before));
        assert_eq!(children(&s, 7), [5]);
        assert!(s.place(4, 5, Side::After));
        assert_eq!(children(&s, 5), [4]);
        assert!(!s.place(1, 3, Side::After));
        assert!(!s.place(4, 4, Side::After));
    }

    #[test]
    fn add_makes_blocks_down_to_a_beat_after_the_given_sibling() {
        let mut s = story();
        let scene = s.add(Some(1), Some(2)).unwrap();
        assert_eq!(children(&s, 1), [2, scene, 5]);
        assert_eq!(s.find(scene).unwrap().children.len(), 1);
        assert_eq!(s.add(Some(3), None), None);
        let act = s.add(None, None).unwrap();
        assert_eq!(s.subtree(act).len(), 3);
    }

    #[test]
    fn a_heading_typed_in_a_beat_starts_a_scene_with_what_follows() {
        let mut s = story();
        s.find_mut(3).unwrap().text = "Un.\n\nint. quai\n\nDeux.".into();
        let first = s.scene_from(3, 5..14).unwrap();
        let scene = s.parent(first).unwrap();
        assert_eq!(children(&s, 1), [2, scene, 5]);
        assert_eq!((children(&s, 2), children(&s, scene)), (vec![3], vec![first, 4]));
        assert_eq!(s.find(scene).unwrap().title, "INT. QUAI");
        assert_eq!((s.find(3).unwrap().text.as_str(), s.find(first).unwrap().text.as_str()), ("Un.", "Deux."));
        // A beat that held the heading alone goes, unless its scene would be empty.
        s.find_mut(4).unwrap().text = "ext. port".into();
        s.scene_from(4, 0..9).unwrap();
        assert_eq!(children(&s, scene), [first]);
        s.find_mut(3).unwrap().text = "ext. mer".into();
        s.scene_from(3, 0..8).unwrap();
        assert_eq!((children(&s, 2), s.find(3).unwrap().text.as_str()), (vec![3], ""));
    }

    #[test]
    fn json_round_trips_and_rejects_what_it_cannot_have_written() {
        let s = story();
        assert_eq!(Story::from_json(&s.to_json()).unwrap(), s);
        assert!(Story::from_json(&s.to_json().replace("\"id\": 4", "\"id\": 3")).is_err());
        assert!(Story::from_json(&s.to_json().replace("\"format\": 1", "\"format\": 2")).is_err());
    }

    #[test]
    fn untitled_beats_are_labelled_by_their_text() {
        let mut s = story();
        s.find_mut(3).unwrap().text = "un deux trois quatre cinq six".into();
        assert_eq!(s.label(3), "un deux trois quatre cinq…");
        assert_eq!(s.label(2), "n2");
    }

    #[test]
    fn another_way_to_say_a_line_is_no_choice_of_scenes_and_a_copied_scene_has_its_own() {
        let mut s = Story::from_fountain("INT. A\n\nANNE\nOui.", true);
        let (scene, beat) = (s.acts[0].children[0].id, s.acts[0].children[0].children[0].id);
        let other = s.add_variant(beat).unwrap();
        let beats = |s: &Story| s.live().iter().filter(|n| n.level == Level::Beat).map(|n| n.id).collect::<Vec<_>>();
        assert_eq!(beats(&s), [other]);
        assert!(s.picks().is_empty());
        let copy = s.add_variant(scene).unwrap();
        let copied: Vec<&Node> = s.find(copy).unwrap().children.iter().collect();
        assert_eq!(copied[1].of, Some(copied[0].id));
        assert_eq!(beats(&s), [copied[1].id]);
        assert_eq!(crate::fountain::to_fountain(&s).matches("ANNE").count(), 1);
    }
}
