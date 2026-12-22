//! Finding words across the story and writing others in their place, to
//! rename a character as to put right a word, and to undo it.

use std::ops::Range;

use crate::model::{Level, Story};
use crate::shared::Field;

/// A text a replacement rewrote: what it read, and what it reads.
#[derive(Clone, Debug, PartialEq)]
pub struct Rewritten {
    pub field: Field,
    pub was: String,
    pub now: String,
}

/// Where `text` holds `find`, regardless of case; `whole`, as whole words.
pub fn find(text: &str, find: &str, whole: bool) -> Vec<Range<usize>> {
    let wanted: Vec<char> = find.trim().to_lowercase().chars().collect();
    let mut out: Vec<Range<usize>> = Vec::new();
    if wanted.is_empty() {
        return out;
    }
    let mut before = None;
    for (start, c) in text.char_indices() {
        let free = out.last().is_none_or(|r| r.end <= start);
        if free && let Some(end) = matched(&text[start..], &wanted).map(|n| start + n) {
            let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
            if !whole || !word(before) && !word(text[end..].chars().next()) {
                out.push(start..end);
            }
        }
        before = Some(c);
    }
    out
}

/// The bytes of `text` that its start takes to read `wanted`, in lowercase.
fn matched(text: &str, wanted: &[char]) -> Option<usize> {
    let mut left = wanted;
    for (i, c) in text.char_indices() {
        if left.is_empty() {
            return Some(i);
        }
        for l in c.to_lowercase() {
            left = left.strip_prefix(&[l])?;
        }
    }
    left.is_empty().then_some(text.len())
}

/// `with` as `was` is written: in capitals, or with one first.
fn dressed(was: &str, with: &str) -> String {
    let mut letters = was.chars().filter(|c| c.is_alphabetic());
    let first = letters.next().is_some_and(char::is_uppercase);
    let rest: Vec<char> = letters.collect();
    if first && !rest.is_empty() && rest.iter().all(|c| c.is_uppercase()) {
        return with.to_uppercase();
    }
    let mut chars = with.chars();
    match chars.next() {
        Some(c) if first => c.to_uppercase().chain(chars).collect(),
        _ => with.into(),
    }
}

impl Story {
    /// Where each text holds `words`, as [`find`] does, in reading order:
    /// titles and beats that exist.
    pub fn find_all(&self, words: &str, whole: bool) -> Vec<(u64, Range<usize>)> {
        let live = self.live().into_iter();
        live.flat_map(|n| {
            let text = self.find(n.id).map_or("", |b| if n.level == Level::Beat { &b.text } else { &b.title });
            find(text, words, whole).into_iter().map(move |r| (n.id, r))
        })
        .collect()
    }

    /// Writes `with` wherever a title or a beat holds `words`, in capitals
    /// where they were; archived blocks and variants too, so that they come
    /// back alike. Comments keep to their passages.
    pub fn replace_all(&mut self, words: &str, with: &str, whole: bool) -> Vec<Rewritten> {
        self.replace(words, with, whole, |_| true)
    }

    /// Renames the character `name`; the same letters in lowercase are a
    /// word of the language, a `rose` that is not Rose.
    pub fn rename(&mut self, name: &str, with: &str) -> Vec<Rewritten> {
        self.replace(name, with, true, |found| found.chars().any(char::is_uppercase))
    }

    fn replace(&mut self, words: &str, with: &str, whole: bool, takes: impl Fn(&str) -> bool) -> Vec<Rewritten> {
        let texts: Vec<(Field, String)> = self
            .subtree_all()
            .flat_map(|n| [(Field::Title(n.id), n.title.clone()), (Field::Text(n.id), n.text.clone())])
            .collect();
        let mut out = Vec::new();
        for (field, was) in texts {
            let mut now = was.clone();
            for r in find(&was, words, whole).into_iter().rev().filter(|r| takes(&was[r.clone()])) {
                let with = dressed(&was[r.clone()], with);
                now.replace_range(r.clone(), &with);
                // One by one, for the comments between two of them.
                if let Field::Text(id) = field {
                    self.rewrite(id, r.start, r.end, &with);
                }
            }
            if let Field::Title(id) = field
                && now != was
                && let Some(n) = self.find_mut(id)
            {
                n.title = now.clone();
            }
            if now != was {
                out.push(Rewritten { field, was, now });
            }
        }
        out
    }

    /// Puts back the texts a replacement rewrote, but those changed since;
    /// returns how many of those there are.
    pub fn put_back(&mut self, done: &[Rewritten]) -> usize {
        let mut left = 0;
        for Rewritten { field, was, now } in done {
            match *field {
                Field::Text(id) if self.find(id).is_some_and(|n| n.text == *now) => {
                    self.rewrite(id, 0, now.len(), was);
                }
                Field::Title(id) if self.find(id).is_some_and(|n| n.title == *now) => {
                    self.find_mut(id).expect("found above").title = was.clone();
                }
                _ => left += 1,
            }
        }
        left
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Review;

    #[test]
    fn words_are_found_whole_or_not_whatever_their_case() {
        assert_eq!(find("Élan, élan ; élancé", "ÉLAN", true), [0..5, 7..12]);
        assert_eq!(find("Élan, élan ; élancé", "élan", false).len(), 3);
        assert_eq!(find("aaa", "aa", false), [0..2]);
        assert!(find("texte", " ", false).is_empty());
    }

    #[test]
    fn a_character_renamed_is_so_everywhere_and_can_be_undone() {
        let mut s = Story::from_fountain("INT. CHEZ ROSE\n\nRose sent la rose.\n\nROSE (V.O.)\nMoi, Rose.", true);
        let before = s.clone();
        let beat = s.acts[0].children[0].children[1].id;
        let last = s.find(beat).unwrap().text.rfind("Rose").unwrap();
        s.reviews.push(Review::new(beat, last, last + 4, "", "?", 0.0));
        let done = s.rename("ROSE", "Marcelle");
        let texts: Vec<&str> = s.acts[0].children[0].children.iter().map(|b| b.text.as_str()).collect();
        assert_eq!(texts, ["Marcelle sent la rose.", "MARCELLE (V.O.)\nMoi, Marcelle."]);
        assert_eq!(s.acts[0].children[0].title, "INT. CHEZ MARCELLE");
        let r = &s.reviews[0];
        assert_eq!(&s.find(beat).unwrap().text[r.from..r.to], "Marcelle");
        assert_eq!(done.len(), 3);
        // What someone changed meanwhile stays as they left it.
        s.find_mut(beat).unwrap().text = "Autre.".into();
        assert_eq!(s.put_back(&done), 1);
        assert_eq!(s.acts[0].children[0].title, before.acts[0].children[0].title);
        assert_eq!(s.acts[0].children[0].children[0].text, "Rose sent la rose.");
        assert_eq!(s.find(beat).unwrap().text, "Autre.");
    }
}
