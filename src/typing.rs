//! Writing at the keyboard as screenwriting tools have it: what Enter and
//! Tab do where the caret stands, and the names, headings and transitions
//! offered to finish what is being typed. The text alone says what a line
//! is (see [`fountain::layout`]), but for a name not typed in capitals yet:
//! `cue` says the line is one.

use std::ops::Range;

use crate::fountain;

/// What a key does.
#[derive(Clone, Debug, PartialEq)]
pub enum Press {
    /// Types `text` over the bytes `over`, the caret `back` letters before its end.
    Type { over: Range<usize>, text: String, back: u32 },
    /// Goes on to a new paragraph after the line, which `cue` makes a name.
    Next { cue: bool },
    /// Offers the kinds of line to choose from.
    Choose,
    /// Makes the empty line a name, or an action again.
    Cue(bool),
    /// Starts a scene, the bytes of its heading given.
    Scene(Range<usize>),
}

#[derive(Clone, Copy, PartialEq)]
enum At {
    Blank,
    Cue,
    Parenthetical,
    Speech,
    Heading,
    Action,
}

/// The bytes of the line `caret` is on.
pub fn line(text: &str, caret: usize) -> Range<usize> {
    let start = text[..caret].rfind('\n').map_or(0, |i| i + 1);
    start..text[caret..].find('\n').map_or(text.len(), |i| caret + i)
}

/// What the line is that `caret` ends, or that it ends but for a `)`.
fn at(text: &str, caret: usize, cue: bool) -> Option<At> {
    let range = line(text, caret);
    let line = text[range.clone()].trim();
    let rest = text[caret..range.end].trim();
    if !(rest.is_empty() || rest == ")" && line.starts_with('(')) {
        return None;
    }
    let paragraph = text[..range.start].rfind("\n\n").map_or(0, |i| i + 2);
    let above = text[paragraph..range.start].trim();
    let names = |l: &str| fountain::layout(&format!("{l}\n.")) == "dialogue";
    Some(if !above.is_empty() {
        match above.lines().next().is_some_and(names) {
            true if line.starts_with('(') => At::Parenthetical,
            true => At::Speech,
            false => At::Action,
        }
    } else if line.is_empty() {
        At::Blank
    } else if cue {
        At::Cue
    } else if INTROS.iter().any(|i| line.to_uppercase().starts_with(i.trim_end())) {
        At::Heading
    } else if names(line) && !line.ends_with(['.', '!', '?', '…', ':']) {
        At::Cue
    } else {
        At::Action
    })
}

/// `text` typed over `over`, then the start of the line after: the one that
/// is there, if the paragraph goes on, else a new one.
fn onward(whole: &str, over: Range<usize>, text: &str) -> Press {
    let goes_on = whole[over.end..].strip_prefix('\n').is_some_and(|r| !r.is_empty() && !r.starts_with('\n'));
    Press::Type { over: over.start..over.end + usize::from(goes_on), text: format!("{text}\n"), back: 0 }
}

/// A name as a script has it, in capitals; a tag keeps its letters.
fn capitals(name: &str) -> String {
    if name.contains('@') { name.trim().into() } else { name.trim().to_uppercase() }
}

/// What Enter does at `caret`; `None` for a plain new line.
pub fn enter(text: &str, caret: usize, cue: bool) -> Option<Press> {
    let range = line(text, caret);
    let blank = text[range.clone()].trim().is_empty();
    match at(text, caret, cue)? {
        At::Blank => Some(Press::Choose),
        At::Heading => Some(Press::Scene(range)),
        At::Cue => Some(onward(text, range.clone(), &capitals(&text[range]))),
        At::Parenthetical => Some(onward(text, range.end..range.end, "")),
        At::Speech | At::Action if blank => None,
        At::Speech | At::Action => Some(Press::Next { cue: false }),
    }
}

/// What Tab does at `caret`; `None` leaves the field, as elsewhere.
pub fn tab(text: &str, caret: usize, cue: bool) -> Option<Press> {
    let range = line(text, caret);
    let blank = text[range.clone()].trim().is_empty();
    let aside = |over, before: String| Some(Press::Type { over, text: before + "()", back: 1 });
    match at(text, caret, cue)? {
        At::Blank => Some(Press::Cue(!cue)),
        At::Cue => aside(range.clone(), capitals(&text[range]) + "\n"),
        At::Speech if blank => aside(range, String::new()),
        At::Speech => aside(range.end..range.end, "\n".into()),
        At::Action if blank => None,
        At::Action => Some(Press::Next { cue: true }),
        At::Parenthetical | At::Heading => enter(text, caret, cue),
    }
}

/// What the line is, and what Enter and Tab bring there.
pub fn hint(text: &str, caret: usize, cue: bool) -> Option<[&'static str; 3]> {
    Some(match at(text, caret, cue)? {
        At::Blank if cue => ["Personnage", "choisir", "action"],
        At::Blank => ["Action", "choisir", "personnage"],
        At::Cue => ["Personnage", "réplique", "didascalie"],
        At::Parenthetical => ["Didascalie", "réplique", ""],
        At::Speech => ["Réplique", "action", "didascalie"],
        At::Heading => ["En-tête", "nouvelle scène", ""],
        At::Action => ["Action", "suite", "personnage"],
    })
}

const INTROS: [&str; 3] = ["INT./EXT. ", "INT. ", "EXT. "];
const TIMES: [&str; 6] = ["JOUR", "NUIT", "MATIN", "SOIR", "AUBE", "PLUS TARD"];
const TRANSITIONS: [&str; 3] = ["COUPE SUR :", "FONDU ENCHAÎNÉ :", "FONDU AU NOIR :"];

/// Those of `all` that `typed` starts, each once; none once it is whole.
fn starting<S: AsRef<str>>(typed: &str, all: impl IntoIterator<Item = S>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for one in all {
        let one = one.as_ref();
        if one == typed {
            return Vec::new();
        }
        if one.starts_with(typed) && !out.iter().any(|o| o == one) {
            out.push(one.into());
        }
    }
    out
}

/// What could finish `line`, the first of a paragraph: one of `names` when
/// it is a `cue`; in capitals, a name or a transition; else a heading.
pub fn offers(line: &str, cue: bool, names: &[String], headings: &[String]) -> Vec<String> {
    let typed = line.trim_start().to_uppercase();
    if cue {
        return starting(&typed, names);
    }
    if typed.chars().count() < 2 {
        return Vec::new();
    }
    let found = if line.chars().any(char::is_lowercase) {
        Vec::new()
    } else {
        starting(&typed, names.iter().map(String::as_str).chain(TRANSITIONS))
    };
    if found.is_empty() && typed.chars().count() > 2 { heading_offers(line, headings) } else { found }
}

/// What could finish the heading `line`: `INT.` or `EXT.`, then a place and
/// a time of the other `headings`.
pub fn heading_offers(line: &str, headings: &[String]) -> Vec<String> {
    let typed = line.trim_start().to_uppercase();
    if typed.is_empty() {
        return Vec::new();
    }
    let Some(intro) = INTROS.into_iter().find(|i| typed.starts_with(i)) else {
        return starting(&typed, ["INT. ", "EXT. ", "INT./EXT. "]);
    };
    let rest = &typed[intro.len()..];
    let used: Vec<(String, Option<String>)> = headings
        .iter()
        .filter_map(|h| {
            let h = h.trim().to_uppercase();
            let place = INTROS.into_iter().find_map(|i| h.strip_prefix(i))?;
            Some(match place.rsplit_once(" - ") {
                Some((place, time)) => (place.into(), Some(time.into())),
                None => (place.into(), None),
            })
        })
        .collect();
    let mut out = starting(rest, used.iter().map(|u| &u.0));
    if let Some((place, time)) = rest.rsplit_once(" - ") {
        let times = used.iter().filter_map(|u| u.1.as_deref()).chain(TIMES);
        out.extend(starting(time, times).into_iter().map(|t| format!("{place} - {t}")));
    }
    out.into_iter().map(|o| format!("{intro}{o}")).collect()
}

/// `cast` in the order they are likely to speak after `said`, who spoke in
/// the scene so far: who the last one answered first, that one after the
/// others of the scene, then the rest.
pub fn next_speakers(said: &[String], cast: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let last = said.last();
    for name in said.iter().rev().filter(|n| Some(*n) != last).chain(last).chain(cast) {
        if !out.contains(name) {
            out.push(name.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(over: Range<usize>, text: &str, back: u32) -> Option<Press> {
        Some(Press::Type { over, text: text.into(), back })
    }

    #[test]
    fn enter_goes_from_name_to_line_to_action() {
        let end = |t: &str, cue| enter(t, t.len(), cue);
        assert_eq!(end("", false), Some(Press::Choose));
        assert_eq!(end("anne", true), typed(0..4, "ANNE\n", 0));
        assert_eq!(end("Il pleut.\n\nANNE (V.O.)", false), typed(11..22, "ANNE (V.O.)\n", 0));
        assert_eq!(end("ANNE\nViens.", false), Some(Press::Next { cue: false }));
        assert_eq!(end("Il pleut.", false), Some(Press::Next { cue: false }));
        assert_eq!(end("BOUM.", false), Some(Press::Next { cue: false }));
        assert_eq!(end("int. quai - nuit", false), Some(Press::Scene(0..16)));
        assert_eq!(end("Intérieur nuit.", false), Some(Press::Next { cue: false }));
        // Out of the brackets, and onto the line that is there already.
        assert_eq!(enter("ANNE\n(bas)", 9, false), typed(10..10, "\n", 0));
        assert_eq!(enter("ANNE\nViens.", 4, false), typed(0..5, "ANNE\n", 0));
        // Within a line, and on an empty one under others, a plain new line.
        assert_eq!(enter("Il pleut.", 3, false), None);
        assert_eq!(end("ANNE\n", false), None);
    }

    #[test]
    fn tab_gives_the_word_then_opens_brackets() {
        let end = |t: &str, cue| tab(t, t.len(), cue);
        assert_eq!(end("", false), Some(Press::Cue(true)));
        assert_eq!(end("", true), Some(Press::Cue(false)));
        assert_eq!(end("Il pleut.", false), Some(Press::Next { cue: true }));
        assert_eq!(end("anne", true), typed(0..4, "ANNE\n()", 1));
        assert_eq!(end("ANNE\n", false), typed(5..5, "()", 1));
        assert_eq!(end("ANNE\nViens.", false), typed(11..11, "\n()", 1));
        assert_eq!(tab("Il pleut.", 3, false), None);
    }

    #[test]
    fn what_is_typed_is_finished_from_the_script() {
        let s = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let (names, used) =
            (s(&["ANNE", "ANTOINE", "COCO"]), s(&["INT. QUAI - NUIT", "Le phare", "EXT. QUAI - ORAGE"]));
        assert_eq!(offers("an", true, &names, &used), ["ANNE", "ANTOINE"]);
        assert_eq!(offers("", true, &names, &used).len(), 3);
        assert!(offers("An", false, &names, &used).is_empty(), "a sentence");
        assert!(offers("ANNE", false, &names, &used).is_empty(), "whole");
        assert_eq!(offers("CO", false, &names, &used), ["COCO", "COUPE SUR :"]);
        assert_eq!(offers("int", false, &names, &used), ["INT. ", "INT./EXT. "]);
        assert_eq!(heading_offers("int. q", &used), ["INT. QUAI"]);
        assert_eq!(
            heading_offers("INT. QUAI - ", &used)[..3],
            ["INT. QUAI - NUIT", "INT. QUAI - ORAGE", "INT. QUAI - JOUR"]
        );
        assert_eq!(heading_offers("INT. BAR - NU", &used), ["INT. BAR - NUIT"]);
        assert!(heading_offers("Le pha", &used).is_empty());
    }

    #[test]
    fn two_who_talk_take_turns() {
        let s = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            next_speakers(&s(&["LÉA", "ANNE", "JO", "ANNE"]), &s(&["ANNE", "MAX"])),
            ["JO", "LÉA", "ANNE", "MAX"]
        );
        assert_eq!(next_speakers(&[], &s(&["MAX"])), ["MAX"]);
    }
}
