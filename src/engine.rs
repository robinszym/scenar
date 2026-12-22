//! The elements engine: what comes back in the story, and where.
//!
//! A beat tags an element with `@`: `@pistolet`, with its type
//! `@objet:pistolet`, `@concept:courage` or `@personnage:anne`, and maybe
//! aliases: `@objet:pistolet(flingue, arme)`. `!` tags as `@` does, for the
//! stories written when it meant a payoff. Any other occurrence of the name
//! or of an alias, as whole words, regardless of case but not of accents, is
//! a mention. Plurals are not guessed: a variant is an alias.
//!
//! The one warning is an element that appears only once. The engine sees
//! only the texts of the beats, in order: the caller leaves archived beats
//! out, so they count as nonexistent.

use std::collections::HashMap;
use std::ops::Range;

/// What an occurrence does to its element.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// Written with `@` (or `!`).
    Tagged,
    Mention,
}

/// What an element is, as its tag says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    Object,
    Concept,
    Character,
}

impl Category {
    pub const ALL: [Category; 3] = [Category::Object, Category::Concept, Category::Character];

    /// The prefix that gives it in a tag, `objet` in `@objet:pistolet`.
    pub fn prefix(self) -> &'static str {
        match self {
            Category::Object => "objet",
            Category::Concept => "concept",
            Category::Character => "personnage",
        }
    }

    pub fn plural(self) -> &'static str {
        match self {
            Category::Object => "Objets",
            Category::Concept => "Concepts",
            Category::Character => "Personnages",
        }
    }
}

/// Where an occurrence stands in the story: the beat's index, then the byte
/// offset in its text. Ordering positions orders the story.
pub type Position = (usize, usize);

#[derive(Clone, Debug, PartialEq)]
pub struct Occurrence {
    pub kind: Kind,
    pub at: Position,
    /// The byte offset, in the beat's text, where it ends.
    pub end: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    /// The name as first written.
    pub name: String,
    /// The lowercase words that identify it.
    pub key: String,
    pub aliases: Vec<String>,
    /// The first type a tag of it gives.
    pub category: Option<Category>,
    /// In story order.
    pub occurrences: Vec<Occurrence>,
}

/// What is worth a second look about an element.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rule {
    /// It never comes back.
    Once,
}

impl Rule {
    pub fn message(self) -> &'static str {
        match self {
            Rule::Once => "n'apparaît qu'une fois",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Warning {
    pub rule: Rule,
    /// Index into [`Analysis::elements`].
    pub element: usize,
    /// The beat it points at.
    pub beat: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Analysis {
    /// In order of first occurrence.
    pub elements: Vec<Element>,
    /// In story order.
    pub warnings: Vec<Warning>,
}

impl Analysis {
    /// The elements that `beat` holds, each once per kind, in text order.
    pub fn in_beat(&self, beat: usize) -> Vec<(usize, Kind)> {
        let mut found: Vec<(usize, usize, Kind)> = self
            .elements
            .iter()
            .enumerate()
            .flat_map(|(e, el)| el.occurrences.iter().filter(move |o| o.at.0 == beat).map(move |o| (o.at.1, e, o.kind)))
            .collect();
        found.sort();
        let mut seen = Vec::new();
        found.retain(|&(_, e, k)| {
            let new = !seen.contains(&(e, k));
            seen.push((e, k));
            new
        });
        found.into_iter().map(|(_, e, k)| (e, k)).collect()
    }

    /// The element whose key is `key`.
    pub fn element(&self, key: &str) -> Option<usize> {
        self.elements.iter().position(|e| e.key == key)
    }

    /// Each element from where it appears to where it comes back next, in
    /// another beat: in order of elements, then of the story.
    pub fn dependencies(&self) -> Vec<Dependency> {
        self.elements
            .iter()
            .enumerate()
            .flat_map(|(element, el)| {
                let mut beats: Vec<Position> = el.occurrences.iter().map(|o| o.at).collect();
                beats.dedup_by_key(|at| at.0);
                beats.windows(2).map(|w| Dependency { element, from: w[0], to: w[1] }).collect::<Vec<_>>()
            })
            .collect()
    }
}

/// An element coming back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dependency {
    /// Index into [`Analysis::elements`].
    pub element: usize,
    pub from: Position,
    pub to: Position,
}

/// Checks the beats of a story, given in story order.
pub fn analyze<'a>(texts: impl IntoIterator<Item = &'a str>) -> Analysis {
    let beats: Vec<(Vec<Marker>, Vec<Word>)> = texts
        .into_iter()
        .map(|text| {
            let marks = markers(text);
            let free =
                words(text).into_iter().filter(|(at, _)| !marks.iter().any(|m| m.span.contains(&at.start))).collect();
            (marks, free)
        })
        .collect();

    let mut elements: Vec<Element> = Vec::new();
    let mut index: HashMap<Vec<String>, usize> = HashMap::new();

    // Tags first, so that every name and alias is known before mentions
    // are looked for, wherever they stand.
    let mut phrases: Vec<(Vec<String>, usize)> = Vec::new();
    for (b, (marks, _)) in beats.iter().enumerate() {
        for m in marks {
            let e = intern(&mut elements, &mut index, &m.name);
            phrases.push((key(&m.name), e));
            elements[e].category = elements[e].category.or(m.category);
            elements[e].occurrences.push(Occurrence { kind: Kind::Tagged, at: (b, m.span.start), end: m.span.end });
            for alias in &m.aliases {
                let words = key(alias);
                if words.is_empty() || phrases.iter().any(|(p, _)| *p == words) {
                    continue;
                }
                index.entry(words.clone()).or_insert(e);
                phrases.push((words, e));
                elements[e].aliases.push(alias.clone());
            }
        }
    }
    let declared: HashMap<Vec<String>, usize> = phrases.into_iter().rev().collect();

    // Mentions, longest phrase first, so that an alias of two words is not
    // also counted as its last word.
    let longest = declared.keys().map(Vec::len).max().unwrap_or(0);
    for (b, (_, free)) in beats.iter().enumerate() {
        let mut i = 0;
        while i < free.len() {
            let found = (1..=longest.min(free.len() - i)).rev().find_map(|n| {
                let phrase: Vec<String> = free[i..i + n].iter().map(|(_, w)| w.clone()).collect();
                declared.get(&phrase).map(|&e| (e, n))
            });
            match found {
                Some((e, n)) => {
                    let (start, end) = (free[i].0.start, free[i + n - 1].0.end);
                    elements[e].occurrences.push(Occurrence { kind: Kind::Mention, at: (b, start), end });
                    i += n;
                }
                None => i += 1,
            }
        }
    }

    for el in &mut elements {
        el.occurrences.sort_by_key(|o| o.at);
    }
    elements.sort_by_key(|el| el.occurrences.first().map(|o| o.at));

    let mut warnings: Vec<Warning> = elements
        .iter()
        .enumerate()
        .filter(|(_, el)| el.occurrences.len() == 1)
        .map(|(e, el)| Warning { rule: Rule::Once, element: e, beat: el.occurrences[0].at.0 })
        .collect();
    warnings.sort_by_key(|w| (w.beat, w.element));

    Analysis { elements, warnings }
}

/// The element that `phrase` names, made on first sight.
fn intern(elements: &mut Vec<Element>, index: &mut HashMap<Vec<String>, usize>, phrase: &str) -> usize {
    let words = key(phrase);
    *index.entry(words.clone()).or_insert_with(|| {
        elements.push(Element {
            name: phrase.to_string(),
            key: words.join(" "),
            aliases: Vec::new(),
            category: None,
            occurrences: Vec::new(),
        });
        elements.len() - 1
    })
}

/// A tag written in a text.
struct Marker {
    category: Option<Category>,
    name: String,
    /// Bytes of the name.
    at: Range<usize>,
    aliases: Vec<String>,
    /// Bytes of the whole marker, aliases included.
    span: Range<usize>,
}

/// Letters and digits make words; everything else separates them.
fn is_word(c: char) -> bool {
    c.is_alphanumeric()
}

/// A word of a text: its bytes, and itself in lowercase.
type Word = (Range<usize>, String);

/// The words of `text`.
fn words(text: &str) -> Vec<Word> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in text.char_indices().chain([(text.len(), ' ')]) {
        match (is_word(c), start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                out.push((s..i, text[s..i].to_lowercase()));
                start = None;
            }
            _ => {}
        }
    }
    out
}

/// What identifies a name or an alias: its lowercase words.
fn key(phrase: &str) -> Vec<String> {
    words(phrase).into_iter().map(|(_, w)| w).collect()
}

/// The length of the name that starts `s`: words joined by `-` or `_`.
fn name_length(s: &str) -> usize {
    let mut end = 0;
    for (i, c) in s.char_indices() {
        if is_word(c) {
            end = i + c.len_utf8();
        } else if !((c == '-' || c == '_') && i > 0 && end == i) {
            break;
        }
    }
    end
}

/// `text` as it reads on the page: each tag by its name alone, without its
/// sign, its type or its aliases.
pub fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut at = 0;
    for m in markers(text) {
        out.push_str(&text[at..m.span.start]);
        out.push_str(&m.name);
        at = m.span.end;
    }
    out + &text[at..]
}

/// `text` with `aliases` in its first tag of the element `of`, a key, and
/// in no other; `None` if it does not tag it.
pub fn with_aliases(text: &str, of: &str, aliases: &[String]) -> Option<String> {
    let tags: Vec<Marker> = markers(text).into_iter().filter(|m| key(&m.name).join(" ") == of).collect();
    let mut out = text.to_string();
    for (i, m) in tags.iter().enumerate().rev() {
        let list = if i == 0 && !aliases.is_empty() { format!("({})", aliases.join(", ")) } else { String::new() };
        out.replace_range(m.at.end..m.span.end, &list);
    }
    (!tags.is_empty()).then_some(out)
}

/// Where `text` holds its tags: each element's name as `"name"`, and what
/// [`plain`] drops, its sign, type and aliases, as `"sign"`.
pub fn marks(text: &str) -> Vec<(Range<usize>, &'static str)> {
    let mut out = Vec::new();
    for m in markers(text) {
        let name = m.at.clone();
        out.push((m.span.start..name.start, "sign"));
        if name.end < m.span.end {
            out.push((name.end..m.span.end, "sign"));
        }
        out.push((name, "name"));
    }
    out
}

/// The tags of `text`. A tag starts a word: `@` or `!` right after a
/// letter, as in an address or `Bang!`, is plain text.
fn markers(text: &str) -> Vec<Marker> {
    let mut out = Vec::new();
    let mut after_word = false;
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        let sign = matches!(c, '@' | '!') && !after_word;
        // The type, if the tag gives one: `objet:` in `@objet:pistolet`.
        let (category, skip) = if sign {
            let rest = &text[i + 1..];
            Category::ALL
                .into_iter()
                .find_map(|k| {
                    let p = k.prefix();
                    (rest.get(..p.len()).is_some_and(|h| h.eq_ignore_ascii_case(p)) && rest[p.len()..].starts_with(':'))
                        .then_some((Some(k), p.len() + 1))
                })
                .unwrap_or((None, 0))
        } else {
            (None, 0)
        };
        let len = if sign { name_length(&text[i + 1 + skip..]) } else { 0 };
        if len > 0 {
            let start = i + 1 + skip;
            let mut end = start + len;
            let mut aliases = Vec::new();
            if let Some(inner) = text[end..].strip_prefix('(')
                && let Some(close) = inner.find([')', '\n'])
                && inner[close..].starts_with(')')
            {
                aliases =
                    inner[..close].split(',').map(str::trim).filter(|a| !a.is_empty()).map(String::from).collect();
                end += close + 2;
            }
            out.push(Marker {
                category,
                name: text[start..start + len].to_string(),
                at: start..start + len,
                aliases,
                span: i..end,
            });
            while chars.next_if(|&(j, _)| j < end).is_some() {}
            after_word = text[..end].chars().next_back().is_some_and(is_word);
            continue;
        }
        after_word = is_word(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn warnings(texts: &[&str]) -> Vec<(Rule, String, usize)> {
        let a = analyze(texts.iter().copied());
        a.warnings.iter().map(|w| (w.rule, a.elements[w.element].name.clone(), w.beat)).collect()
    }

    fn kinds(texts: &[&str], name: &str) -> Vec<(Kind, usize)> {
        let a = analyze(texts.iter().copied());
        let e = a.element(name).expect("element");
        a.elements[e].occurrences.iter().map(|o| (o.kind, o.at.0)).collect()
    }

    #[test]
    fn an_element_that_comes_back_is_clean_and_one_that_never_does_warns() {
        let t = ["Un @objet:pistolet dans le tiroir.", "Le pistolet brille.", "Une @lettre."];
        assert_eq!(warnings(&t), [(Rule::Once, "lettre".into(), 2)]);
        assert_eq!(kinds(&t, "pistolet"), [(Kind::Tagged, 0), (Kind::Mention, 1)]);
        let a = analyze(t);
        assert_eq!(a.elements.iter().map(|e| e.category).collect::<Vec<_>>(), [Some(Category::Object), None]);
    }

    #[test]
    fn a_bang_tags_as_an_at_does_and_order_does_not_matter() {
        assert_eq!(warnings(&["!radio", "@radio"]), []);
        assert_eq!(
            kinds(&["La radio.", "@radio", "!radio"], "radio"),
            [(Kind::Mention, 0), (Kind::Tagged, 1), (Kind::Tagged, 2)]
        );
    }

    #[test]
    fn the_type_is_the_first_given_and_is_not_part_of_the_name() {
        let a = analyze(["@Chien", "@personnage:chien", "@concept:Chien"]);
        assert_eq!(a.elements.len(), 1);
        assert_eq!(a.elements[0].category, Some(Category::Character));
        assert_eq!(plain("Du @concept:courage(cran)."), "Du courage.");
        assert_eq!(analyze(["@vide:rien"]).elements[0].name, "vide");
    }

    #[test]
    fn aliases_resolve_tags_and_mentions() {
        let t = [
            "Un @pistolet(flingue, vieux revolver, arme) caché.",
            "Le FLINGUE, ce vieux revolver.",
            "Elle prend l'!arme.",
        ];
        assert!(warnings(&t).is_empty());
        assert_eq!(
            kinds(&t, "pistolet"),
            [(Kind::Tagged, 0), (Kind::Mention, 1), (Kind::Mention, 1), (Kind::Tagged, 2)]
        );
        let a = analyze(t);
        assert_eq!(a.elements[0].aliases, ["flingue", "vieux revolver", "arme"]);
    }

    #[test]
    fn mentions_are_whole_words_with_accents_and_no_plurals() {
        let t = ["La @clé.", "Les clés, la cle, le porte-clé, CLÉ !clé"];
        assert_eq!(kinds(&t, "clé"), [(Kind::Tagged, 0), (Kind::Mention, 1), (Kind::Mention, 1), (Kind::Tagged, 1)]);
    }

    #[test]
    fn plain_text_keeps_names_and_drops_signs_and_aliases() {
        assert_eq!(
            plain("Un @pistolet(flingue, arme) caché. Bang! Le !pistolet tire."),
            "Un pistolet caché. Bang! Le pistolet tire."
        );
    }

    #[test]
    fn marks_cover_signs_and_aliases_apart_from_names() {
        let text = "Un @objet:pistolet(arme) ici, !pistolet.";
        let mut marks: Vec<(&str, &str)> = marks(text).into_iter().map(|(r, k)| (&text[r], k)).collect();
        marks.sort();
        assert_eq!(
            marks,
            [("!", "sign"), ("(arme)", "sign"), ("@objet:", "sign"), ("pistolet", "name"), ("pistolet", "name")]
        );
    }

    #[test]
    fn markers_need_a_word_start() {
        assert!(analyze(["robin@geiger.ink", "Bang! Pan!", "@ seul, ! seul"]).elements.is_empty());
    }

    #[test]
    fn names_join_words_with_hyphens() {
        let t = ["Un @porte-clé.", "Le porte-clé tombe.", "!porte-clé"];
        assert!(warnings(&t).is_empty());
        assert_eq!(kinds(&t, "porte clé").len(), 3);
    }

    #[test]
    fn dependencies_run_from_each_beat_an_element_is_in_to_the_next() {
        let a = analyze(["@x", "rien", "x et x", "!x"]);
        let d: Vec<_> = a.dependencies().iter().map(|d| (d.from.0, d.to.0)).collect();
        assert_eq!(d, [(0, 2), (2, 3)]);
    }

    #[test]
    fn occurrences_span_their_words() {
        let t = "Un @vieux-revolver(arme) ; l'Arme ; !arme.";
        let a = analyze([t]);
        let spans: Vec<&str> = a.elements[0].occurrences.iter().map(|o| &t[o.at.1..o.end]).collect();
        assert_eq!(spans, ["@vieux-revolver(arme)", "Arme", "!arme"]);
    }

    #[test]
    fn beat_lists_each_element_once_per_kind_in_text_order() {
        let a = analyze(["La @lettre, le @pistolet, la lettre, la lettre."]);
        let names: Vec<_> = a.in_beat(0).iter().map(|&(e, k)| (a.elements[e].name.clone(), k)).collect();
        assert_eq!(
            names,
            [("lettre".into(), Kind::Tagged), ("pistolet".into(), Kind::Tagged), ("lettre".into(), Kind::Mention)]
        );
    }

    #[test]
    fn other_names_go_to_the_first_tag_alone() {
        let text = "La @objet:clé(sésame) brille. @clé(clef) !";
        let with = |a: &[&str]| with_aliases(text, "clé", &a.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(with(&["clé dorée", "clef"]).unwrap(), "La @objet:clé(clé dorée, clef) brille. @clé !");
        assert_eq!(with(&[]).unwrap(), "La @objet:clé brille. @clé !");
        assert_eq!(with_aliases(text, "phare", &[]), None);
        assert_eq!(analyze(["@clé(clé dorée)", "Une clé dorée."]).elements[0].occurrences.len(), 2);
    }
}
