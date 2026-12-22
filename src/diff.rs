//! What changed since a version, as git shows it: beat by beat for the bar
//! beside the script, and word by word within a beat once it is opened.

use std::collections::{HashMap, HashSet};

use crate::model::{Level, Story};

#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Added,
    /// The text it had then.
    Changed(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Changes {
    /// The beats new or rewritten since.
    pub beats: HashMap<u64, Change>,
    /// The texts of the beats gone since, each under the beat now there that
    /// came before it then (`None`: before the first).
    pub removed: HashMap<Option<u64>, Vec<String>>,
}

impl Changes {
    /// How many beats changed: new, rewritten or gone.
    pub fn count(&self) -> usize {
        self.beats.len() + self.removed.values().map(Vec::len).sum::<usize>()
    }
}

/// The beats in reading order, archived ones left out, with their text.
fn beats(s: &Story) -> Vec<(u64, &str)> {
    s.live()
        .into_iter()
        .filter(|n| n.level == Level::Beat)
        .map(|n| (n.id, s.find(n.id).map_or("", |b| b.text.as_str())))
        .collect()
}

/// What changed from `then` to `now`.
/// shortcut: titles of acts and scenes, and moves, are not shown; add them if
/// someone misses them.
pub fn changes(then: &Story, now: &Story) -> Changes {
    let (old, new) = (beats(then), beats(now));
    let was: HashMap<u64, &str> = old.iter().copied().collect();
    let here: HashSet<u64> = new.iter().map(|b| b.0).collect();
    let mut out = Changes::default();
    for (id, text) in &new {
        match was.get(id) {
            None => _ = out.beats.insert(*id, Change::Added),
            Some(t) if t != text => _ = out.beats.insert(*id, Change::Changed(t.to_string())),
            Some(_) => {}
        }
    }
    let mut before = None;
    for (id, text) in old {
        if here.contains(&id) {
            before = Some(id);
        } else {
            out.removed.entry(before).or_default().push(text.to_string());
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Same,
    Gone,
    New,
}

/// `then` turned into `now`, word by word: the longest run of words in
/// common kept, the rest gone or new.
pub fn words(then: &str, now: &str) -> Vec<(Part, String)> {
    let (a, b) = (tokens(then), tokens(now));
    // Past this, a beat is rewritten rather than edited: no need to say where.
    if a.len() * b.len() > 1_000_000 {
        return [(Part::Gone, then), (Part::New, now)]
            .into_iter()
            .filter(|p| !p.1.is_empty())
            .map(|(p, t)| (p, t.into()))
            .collect();
    }
    let mut out: Vec<(Part, String)> = Vec::new();
    for (part, t) in lcs(&a, &b) {
        match out.last_mut() {
            Some((p, s)) if *p == part => s.push_str(t),
            _ => out.push((part, t.to_string())),
        }
    }
    out
}

/// A line of a side-by-side comparison.
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Same(String),
    /// A line before, a line after, or both side by side.
    Changed(Option<String>, Option<String>),
}

/// `then` against `now`, line by line, as GitHub sets them side by side:
/// the lines in common aligned, and in each run of changes the lines gone
/// paired with the lines new, in order.
pub fn rows(then: &str, now: &str) -> Vec<Row> {
    let mut out = Vec::new();
    let (mut gone, mut new) = (Vec::new(), Vec::new());
    let flush = |gone: &mut Vec<String>, new: &mut Vec<String>, out: &mut Vec<Row>| {
        let n = gone.len().max(new.len());
        let (mut g, mut w) = (gone.drain(..), new.drain(..));
        out.extend((0..n).map(|_| Row::Changed(g.next(), w.next())));
    };
    for (part, line) in lcs(&then.lines().collect::<Vec<_>>(), &now.lines().collect::<Vec<_>>()) {
        match part {
            Part::Same => {
                flush(&mut gone, &mut new, &mut out);
                out.push(Row::Same(line.to_string()));
            }
            Part::Gone => gone.push(line.to_string()),
            Part::New => new.push(line.to_string()),
        }
    }
    flush(&mut gone, &mut new, &mut out);
    out
}

/// The longest run of items in common between `a` and `b`, and the rest of
/// each, gone or new, in order.
fn lcs<'a>(a: &[&'a str], b: &[&'a str]) -> Vec<(Part, &'a str)> {
    // Past this, the texts are rewritten rather than edited: no need to say where.
    if a.len() * b.len() > 4_000_000 {
        return a.iter().map(|t| (Part::Gone, *t)).chain(b.iter().map(|t| (Part::New, *t))).collect();
    }
    // lcs[i][j]: the longest common run of a[i..] and b[j..].
    let mut lcs = vec![vec![0u32; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            lcs[i][j] = if a[i] == b[j] { lcs[i + 1][j + 1] + 1 } else { lcs[i + 1][j].max(lcs[i][j + 1]) };
        }
    }
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            out.push((Part::Same, a[i]));
            (i, j) = (i + 1, j + 1);
        } else if i < a.len() && (j == b.len() || lcs[i + 1][j] >= lcs[i][j + 1]) {
            out.push((Part::Gone, a[i]));
            i += 1;
        } else {
            out.push((Part::New, b[j]));
            j += 1;
        }
    }
    out
}

/// Words and the spaces between them, in turn.
fn tokens(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut space = None;
    for (i, c) in s.char_indices() {
        let is = c.is_whitespace();
        if space.is_some_and(|w| w != is) {
            out.push(&s[start..i]);
            start = i;
        }
        space = Some(is);
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_changed_shows_alone() {
        let w = words("Léa ouvre la porte.", "Léa ferme la porte.");
        assert_eq!(
            w,
            [
                (Part::Same, "Léa ".into()),
                (Part::Gone, "ouvre".into()),
                (Part::New, "ferme".into()),
                (Part::Same, " la porte.".into())
            ]
        );
        assert_eq!(words("", "Neuf"), [(Part::New, "Neuf".into())]);
    }

    #[test]
    fn lines_align_side_by_side_and_changes_pair_up() {
        let r = rows("A\nB\nC\nD", "A\nB2\nC\nE\nF");
        let s = |t: &str| Some(t.to_string());
        assert_eq!(
            r,
            [
                Row::Same("A".into()),
                Row::Changed(s("B"), s("B2")),
                Row::Same("C".into()),
                Row::Changed(s("D"), s("E")),
                Row::Changed(None, s("F")),
            ]
        );
        assert_eq!(rows("A", "A"), [Row::Same("A".into())]);
    }

    #[test]
    fn beats_new_rewritten_and_gone() {
        let then = crate::example::kerlaz();
        let mut now = then.clone();
        let beats: Vec<u64> = beats(&then).iter().map(|b| b.0).collect();
        let (first, second) = (beats[0], beats[1]);
        let gone_text = then.find(second).unwrap().text.clone();
        now.remove(second);
        let was = then.find(first).unwrap().text.clone();
        now.acts[0].children[0].children[0].text.push_str(" Encore.");
        let added = now.add(now.parent(first), Some(first)).unwrap();
        let c = changes(&then, &now);
        assert_eq!(c.beats[&first], Change::Changed(was));
        assert_eq!(c.beats[&added], Change::Added);
        assert_eq!(c.removed[&Some(first)], [gone_text]);
        assert_eq!(c.count(), 3);
        assert_eq!(changes(&then, &then), Changes::default());
    }
}
