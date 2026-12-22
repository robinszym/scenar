//! Reading a Fountain screenplay (fountain.io) into a story: a `#` section
//! starts an act, a scene heading a scene, and the paragraphs of a scene make
//! one beat, or one beat each when asked, kept as written. The title page gives the story its title; the
//! boneyard (`/* … */`) and page breaks (`===`) are dropped.
//!
//! shortcut: a line forced with Fountain's `@` (character) or `!` (action)
//! keeps its sign, which Scenar reads as a tag; strip them if
//! imported scripts use them often.

use std::ops::Range;

use crate::model::{FORMAT, Level, Node, Story};

impl Story {
    /// The story `text` tells; `per_paragraph` makes each paragraph a beat
    /// of its own, else a scene's paragraphs make one.
    pub fn from_fountain(text: &str, per_paragraph: bool) -> Story {
        let text = without_boneyard(&text.replace("\r\n", "\n").replace('\r', "\n"));
        let mut lines = text.lines().peekable();

        let mut title = Vec::new();
        if lines.peek().is_some_and(|l| key(l).is_some()) {
            let mut in_title = false;
            while let Some(line) = lines.next_if(|l| !l.trim().is_empty()) {
                match key(line) {
                    Some((k, v)) => {
                        in_title = k.eq_ignore_ascii_case("title");
                        if in_title && !v.is_empty() {
                            title.push(v);
                        }
                    }
                    None if in_title => title.push(line.trim()),
                    None => {}
                }
            }
        }
        let title = title.join(" ").replace(['*', '_'], "");

        let mut acts: Vec<Node> = Vec::new();
        let mut paragraph: Vec<&str> = Vec::new();
        for line in lines.chain([""]) {
            if !line.trim().is_empty() {
                paragraph.push(line);
                continue;
            }
            if paragraph.is_empty() {
                continue;
            }
            let first = paragraph[0].trim();
            if let Some(name) = first.strip_prefix('#').filter(|r| !r.starts_with('#')) {
                acts.push(node(name.trim(), ""));
                paragraph.drain(..1);
            } else if let Some(name) = scene_heading(first) {
                if acts.is_empty() {
                    acts.push(node("Nouvel acte", ""));
                }
                acts.last_mut().unwrap().children.push(node(&name, ""));
                paragraph.drain(..1);
            }
            paragraph.retain(|l| !(l.trim().len() >= 3 && l.trim().chars().all(|c| c == '=')));
            if !paragraph.is_empty() {
                let text = paragraph.join("\n");
                let scene = scene(&mut acts);
                match scene.children.last_mut() {
                    Some(beat) if !per_paragraph => beat.text = format!("{}\n\n{text}", beat.text),
                    _ => scene.children.push(node("", &text)),
                }
            }
            paragraph.clear();
        }

        // Every act holds a scene and every scene a beat, as a new block does.
        for act in &mut acts {
            if act.children.is_empty() {
                act.children.push(Node::fresh(Level::Scene));
            }
            for scene in &mut act.children {
                if scene.children.is_empty() {
                    scene.children.push(Node::fresh(Level::Beat));
                }
            }
        }
        let mut story = if acts.is_empty() {
            Story::blank()
        } else {
            Story {
                format: FORMAT,
                title: String::new(),
                acts,
                reviews: Vec::new(),
                branches: Vec::new(),
                lock: None,
                mirrors: Vec::new(),
            }
        };
        story.title = if title.is_empty() { "Sans titre".into() } else { title };
        story
    }
}

fn node(title: &str, text: &str) -> Node {
    Node { id: fastrand::u64(1..1 << 53), title: title.into(), text: text.into(), ..Node::default() }
}

/// The scene beats go to: the last one, made first if there is none.
fn scene(acts: &mut Vec<Node>) -> &mut Node {
    if acts.is_empty() {
        acts.push(node("Nouvel acte", ""));
    }
    let act = acts.last_mut().unwrap();
    if act.children.is_empty() {
        act.children.push(node("Nouvelle scène", ""));
    }
    act.children.last_mut().unwrap()
}

/// A title-page line `Key: value`, as its key and value.
fn key(line: &str) -> Option<(&str, &str)> {
    let (k, v) = line.split_once(':')?;
    let ok = !line.starts_with(char::is_whitespace)
        && !k.trim().is_empty()
        && k.chars().all(|c| c.is_alphabetic() || c == ' ');
    ok.then(|| (k.trim(), v.trim()))
}

/// The heading of a scene, without its scene number: `INT. MAISON - NUIT`,
/// or any line forced with a leading `.`.
pub(crate) fn scene_heading(line: &str) -> Option<String> {
    let forced = line.strip_prefix('.').filter(|r| !r.starts_with('.') && !r.trim().is_empty());
    let heading = match forced {
        Some(rest) => rest.trim(),
        None => {
            let upper = line.to_uppercase();
            let standard = ["INT", "EXT", "EST", "I/E"]
                .iter()
                .any(|p| upper.strip_prefix(p).is_some_and(|r| r.starts_with(['.', ' ', '/'])));
            if !standard {
                return None;
            }
            line
        }
    };
    let numbered = heading.strip_suffix('#').and_then(|h| h.rfind('#').map(|i| h[..i].trim_end()));
    Some(numbered.unwrap_or(heading).to_string())
}

fn without_boneyard(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        rest = rest[start..].find("*/").map_or("", |end| &rest[start + end + 2..]);
    }
    out + rest
}

/// How a beat is laid out, read as Fountain: `"dialogue"` for a character
/// in capitals over their lines, `"transition"` for `CUT TO:` or `COUPE SUR :`,
/// `"centered"` for `>text<`, `""` for action.
pub fn layout(text: &str) -> &'static str {
    let text = text.trim();
    let caps = |s: &str| s.chars().any(char::is_alphabetic) && !s.chars().any(char::is_lowercase);
    if text.starts_with('>') {
        return if text.ends_with('<') { "centered" } else { "transition" };
    }
    let Some((first, _)) = text.split_once('\n') else {
        return if caps(text) && text.ends_with(':') { "transition" } else { "" };
    };
    let name = first.trim().trim_start_matches('@').split('(').next().unwrap_or("");
    if caps(name) && scene_heading(first.trim()).is_none() { "dialogue" } else { "" }
}

/// The lines of a beat as a screenplay sets them: each line's element
/// (`"character"`, `"parenthetical"`, `"dialogue"`, `"transition"`,
/// `"centered"` or `""` for action) and the bytes of `text` it shows, the
/// `>` `<` of a forced transition or a centered line left out.
/// Each paragraph, between blank lines, is laid out on its own: a beat may
/// hold a whole scene.
pub fn elements(text: &str) -> Vec<(&'static str, Range<usize>)> {
    let mut out = Vec::new();
    let mut start = 0;
    for (i, paragraph) in text.split("\n\n").enumerate() {
        if i > 0 {
            out.push(("", start - 1..start - 1));
        }
        out.extend(paragraph_elements(paragraph).into_iter().map(|(c, r)| (c, r.start + start..r.end + start)));
        start += paragraph.len() + 2;
    }
    out
}

fn paragraph_elements(text: &str) -> Vec<(&'static str, Range<usize>)> {
    let kind = layout(text);
    let mut named = false;
    let mut start = 0;
    let mut out = Vec::new();
    for line in text.split('\n') {
        let mut range = start..start + line.len();
        start = range.end + 1;
        let class = match kind {
            "dialogue" if !named && !line.trim().is_empty() => {
                named = true;
                "character"
            }
            "dialogue" if line.trim_start().starts_with('(') => "parenthetical",
            "transition" | "centered" => {
                let head = line.trim_start();
                let head = head.strip_prefix('>').unwrap_or(head).trim_start();
                let body = head.trim_end();
                let body = body.strip_suffix('<').unwrap_or(body).trim_end();
                range.start += line.len() - head.len();
                range.end = range.start + body.len();
                kind
            }
            k => k,
        };
        out.push((class, range));
    }
    out
}

/// The characters who speak in a beat, one per line of dialogue, in
/// capitals and without their extension: `MARIE` for `MARIE (V.O.)`.
pub fn characters(text: &str) -> Vec<String> {
    text.split("\n\n").filter_map(character).collect()
}

/// The character whose name stands at `byte` of `text`, over their line.
pub fn cue_at(text: &str, byte: usize) -> Option<String> {
    let mut start = 0;
    for paragraph in text.split("\n\n") {
        let first = paragraph.trim_start_matches('\n');
        let cue_start = start + paragraph.len() - first.len();
        let cue_end = cue_start + first.find('\n').unwrap_or(first.len());
        if (cue_start..=cue_end).contains(&byte) {
            return character(paragraph);
        }
        start += paragraph.len() + 2;
    }
    None
}

/// The first line `name` says in each of their speeches in `text`.
pub fn lines_of(text: &str, name: &str) -> Vec<String> {
    text.split("\n\n")
        .filter(|p| character(p).as_deref() == Some(name))
        .filter_map(|p| p.trim().lines().skip(1).find(|l| !l.trim().starts_with('(')).map(|l| l.trim().to_string()))
        .collect()
}

/// The bytes of each speech of `name` in `text`, their name over it included.
pub fn speeches(text: &str, name: &str) -> Vec<Range<usize>> {
    let mut start = 0;
    let mut out = Vec::new();
    for p in text.split("\n\n") {
        if character(p).as_deref() == Some(name) {
            out.push(start..start + p.len());
        }
        start += p.len() + 2;
    }
    out
}

pub(crate) fn character(paragraph: &str) -> Option<String> {
    let first = paragraph.lines().find(|l| !l.trim().is_empty())?;
    let name = cue(first);
    (layout(paragraph) == "dialogue" && !name.is_empty()).then_some(name)
}

/// The character a cue names: `MARIE` for `@Marie (V.O.)`.
pub(crate) fn cue(line: &str) -> String {
    line.trim().trim_start_matches('@').split(['(', '^']).next().unwrap_or("").trim().to_uppercase()
}

/// The width, in characters of Courier 12, of each element's column: an
/// action line, a heading or a transition takes 60, a dialogue 35, a
/// parenthetical 25.
fn width(class: &str) -> usize {
    match class {
        "dialogue" => 35,
        "parenthetical" => 25,
        _ => 60,
    }
}

/// `line` broken between words into lines of `width` characters at most; a
/// word longer than that is cut. The space French sets before `: ; ? !` and
/// inside `« »` holds, as a no-break space.
fn wrap(line: &str, width: usize) -> Vec<String> {
    let mut line = line.to_string();
    for (from, to) in [
        (" :", "\u{a0}:"),
        (" ;", "\u{a0};"),
        (" ?", "\u{a0}?"),
        (" !", "\u{a0}!"),
        (" »", "\u{a0}»"),
        ("« ", "«\u{a0}"),
    ] {
        line = line.replace(from, to);
    }
    let mut out: Vec<String> = Vec::new();
    let mut now = String::new();
    for word in line.split([' ', '\t']).filter(|w| !w.is_empty()) {
        let mut word: Vec<char> = word.chars().collect();
        let used = now.chars().count();
        if used > 0 && used + 1 + word.len() <= width {
            now.push(' ');
        } else if used > 0 {
            out.push(std::mem::take(&mut now));
        }
        while word.len() > width {
            out.push(word.drain(..width).collect());
        }
        now.extend(word);
    }
    out.push(now);
    out
}

/// A beat as the page sets it, line by line: each line's element (see
/// [`elements`]) and its text, without the signs of tags,
/// broken to the element's column. The editor counts pages by it and the
/// PDF prints it, so both break pages alike.
pub fn set(text: &str) -> Vec<(&'static str, String)> {
    let plain = crate::engine::plain(text);
    elements(&plain)
        .into_iter()
        .flat_map(|(class, range)| wrap(plain[range].trim(), width(class)).into_iter().map(move |l| (class, l)))
        .collect()
}

/// Lines a page holds, in Courier 12 with standard margins: a page is
/// about a minute of screen time.
pub const LINES_PER_PAGE: usize = 55;

/// The lines a beat takes on a page, the blank line after it included, and
/// how many of them are dialogue (character, parenthetical, lines).
pub fn lines(text: &str) -> (usize, usize) {
    let set = set(text);
    let dialogue = set.iter().filter(|(c, _)| matches!(*c, "character" | "parenthetical" | "dialogue")).count();
    (set.len() + 1, dialogue)
}

/// The scenes and beats that exist, in reading order, as [`page_starts`]
/// takes them: a scene's heading and the blank line after it, a beat's
/// [`lines`].
pub fn blocks(story: &Story) -> Vec<(u64, usize, bool)> {
    story
        .live()
        .into_iter()
        .filter(|n| n.level != Level::Act)
        .map(|n| match n.level {
            Level::Scene => (n.id, 2, true),
            _ => (n.id, story.find(n.id).map_or(2, |b| lines(&b.text).0), false),
        })
        .collect()
}

/// Where pages start: for each block, in reading order, its id, the lines
/// it takes and whether it is a scene heading, gives the blocks that open a
/// page after the first, with that page's number. A heading never ends a
/// page: it goes over with its first line.
///
/// With `locked` pages, the blocks that opened them, with their numbers,
/// still do: a page that overflows goes on A pages (`12A`, `12B`), and the
/// numbers of pages gone are taken by the page before (`12-13`). Past the
/// last locked page, numbers go on as usual.
/// shortcut: breaks fall between beats, never inside one as a typeset
/// script would; a page can run a few lines long or short.
pub fn page_starts(blocks: impl IntoIterator<Item = (u64, usize, bool)>, locked: &[(u64, u32)]) -> Vec<(u64, String)> {
    let last = locked.iter().map(|l| l.1).max().unwrap_or(0);
    let (mut used, mut page, mut extra, mut starts) = (0, 1, 0, Vec::<(u64, String)>::new());
    for (id, lines, heading) in blocks {
        let needs = if heading { lines + 1 } else { lines };
        match locked.iter().find(|l| l.0 == id) {
            Some(&(_, n)) if n > page => {
                if n > page + 1
                    && extra == 0
                    && let Some(before) = starts.last_mut()
                {
                    before.1 = format!("{page}-{}", n - 1);
                }
                (page, extra, used) = (n, 0, 0);
                starts.push((id, n.to_string()));
            }
            _ if used > 0 && used + needs > LINES_PER_PAGE => {
                used = 0;
                if page < last {
                    extra += 1;
                    // shortcut: past Z, letters go on in ASCII; no page grows by 26.
                    starts.push((id, format!("{page}{}", (b'A' + extra - 1) as char)));
                } else {
                    page += 1;
                    starts.push((id, page.to_string()));
                }
            }
            _ => {}
        }
        used += lines;
    }
    starts
}

/// The story as a Fountain screenplay, archived blocks left out: acts as
/// `#` sections, scenes as headings (forced with `.` when they do not read
/// as one), beats as paragraphs.
/// shortcut: a beat holding a blank line comes back as two beats when read
/// per paragraph, and one that starts like a heading or a section is read as
/// one; escape them if it matters.
pub fn to_fountain(story: &Story) -> String {
    let mut out = format!("Title: {}\n\n", story.title);
    let shadowed = story.shadowed();
    for act in story.acts.iter().filter(|n| n.counts()) {
        out += &format!("# {}\n\n", act.title);
        for scene in act.children.iter().filter(|n| n.counts() && !shadowed.contains(&n.id)) {
            let forced = if scene_heading(&scene.title).is_some_and(|h| h == scene.title) { "" } else { "." };
            out += &format!("{forced}{}\n\n", scene.title);
            for beat in scene.children.iter().filter(|n| n.counts() && !n.text.trim().is_empty()) {
                out += &format!("{}\n\n", beat.text.trim());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outline(s: &Story) -> Vec<(usize, String)> {
        fn walk(nodes: &[Node], depth: usize, out: &mut Vec<(usize, String)>) {
            for n in nodes {
                out.push((depth, if depth == 2 { n.text.clone() } else { n.title.clone() }));
                walk(&n.children, depth + 1, out);
            }
        }
        let mut out = Vec::new();
        walk(&s.acts, 0, &mut out);
        out
    }

    #[test]
    fn a_click_on_a_cue_names_the_character_and_their_lines_follow() {
        let text = "Il entre.\n\nJOJO (V.O.)\n(bas)\nOh non.\n\nFEMME\nMerci.";
        let at = |w: &str| text.find(w).unwrap();
        assert_eq!(cue_at(text, at("JOJO") + 2).as_deref(), Some("JOJO"));
        assert_eq!(cue_at(text, at("FEMME")).as_deref(), Some("FEMME"));
        assert_eq!(cue_at(text, at("Oh non")), None, "a line is not the cue");
        assert_eq!(cue_at(text, at("entre")), None, "action has no speaker");
        assert_eq!(lines_of(text, "JOJO"), ["Oh non."]);
        let said: Vec<&str> = speeches(text, "FEMME").into_iter().map(|r| &text[r]).collect();
        assert_eq!(said, ["FEMME\nMerci."]);
    }

    #[test]
    fn sections_scenes_and_paragraphs_become_acts_scenes_and_beats() {
        let fountain = "Title:\r\n    _Le Phare_\r\nAuthor: Robin\r\n\r\nUn prologue.\r\n\r\n# L'arrivée\r\n\r\n\
            INT. QUAI - NUIT #1#\r\n\r\nLéa descend.\r\n\r\nANNE\r\nBienvenue.\r\n\r\n===\r\n\r\n\
            /* coupé\r\n\r\nau montage */.flashback\r\n\r\n# Vide\r\n";
        let s = Story::from_fountain(fountain, true);
        assert_eq!(s.title, "Le Phare");
        let o = outline(&s);
        assert_eq!(
            o.iter().map(|(d, t)| (*d, t.as_str())).collect::<Vec<_>>(),
            [
                (0, "Nouvel acte"),
                (1, "Nouvelle scène"),
                (2, "Un prologue."),
                (0, "L'arrivée"),
                (1, "INT. QUAI - NUIT"),
                (2, "Léa descend."),
                (2, "ANNE\nBienvenue."),
                (1, "flashback"),
                (2, ""),
                (0, "Vide"),
                (1, "Nouvelle scène"),
                (2, ""),
            ]
        );
        assert_eq!(Story::from_json(&s.to_json()).unwrap(), s);
    }

    #[test]
    fn beats_are_laid_out_by_what_they_hold() {
        assert_eq!(layout("MARIE (V.O.)\nIl est vide."), "dialogue");
        assert_eq!(layout("@ANNE\n(bas)\nViens."), "dialogue");
        assert_eq!(layout("Marie entre.\nElle s'assoit."), "");
        assert_eq!(layout("COUPE SUR :"), "transition");
        assert_eq!(layout("CUT TO:"), "transition");
        assert_eq!(layout("> FIN <"), "centered");
        assert_eq!(layout("BOUM."), "");
    }

    #[test]
    fn a_dialogue_splits_into_character_parenthetical_and_lines() {
        let shown = |text: &str| -> Vec<(&str, String)> {
            elements(text).into_iter().map(|(c, r)| (c, text[r].to_string())).collect()
        };
        assert_eq!(
            shown("ANNE\n(bas)\nViens.\nVite."),
            [
                ("character", "ANNE".into()),
                ("parenthetical", "(bas)".into()),
                ("dialogue", "Viens.".into()),
                ("dialogue", "Vite.".into())
            ]
        );
        assert_eq!(shown("> FIN <"), [("centered", "FIN".into())]);
        assert_eq!(shown(">NOIR."), [("transition", "NOIR.".into())]);
        assert_eq!(shown("Il pleut.\nÉlise court."), [("", "Il pleut.".into()), ("", "Élise court.".into())]);
        assert_eq!(
            shown("Il pleut.\n\nANNE\nViens."),
            [("", "Il pleut.".into()), ("", "".into()), ("character", "ANNE".into()), ("dialogue", "Viens.".into())]
        );
    }

    #[test]
    fn export_reads_back_as_the_same_story() {
        let s = Story::from_fountain(
            "Title: Le Phare\n\nUn prologue.\n\n# L'arrivée\n\nINT. QUAI - NUIT\n\nLéa descend.\n\n\
             ANNE\n(bas)\nBienvenue.\n\n.flashback\n\nCOUPE SUR :\n",
            false,
        );
        let back = Story::from_fountain(&to_fountain(&s), false);
        assert_eq!(back.title, "Le Phare");
        assert_eq!(outline(&back), outline(&s));
        assert_eq!(outline(&s)[5].1, "Léa descend.\n\nANNE\n(bas)\nBienvenue.");
    }

    #[test]
    fn lines_break_between_words_at_the_column_of_their_element() {
        assert_eq!(wrap("un deux trois", 7), vec!["un deux", "trois"]);
        assert_eq!(wrap("abcdefghij", 4), vec!["abcd", "efgh", "ij"]);
        assert_eq!(
            wrap("Il dit « oui » : tu viens ?", 11),
            vec!["Il dit", "«\u{a0}oui\u{a0}»\u{a0}:", "tu viens\u{a0}?"]
        );
        let set = set("MARIE\n(bas)\nJe pars demain, avec le @train(TGV) de six heures du matin, seule.");
        assert_eq!(set[0], ("character", "MARIE".into()));
        assert_eq!(set[1], ("parenthetical", "(bas)".into()));
        assert_eq!(set[2], ("dialogue", "Je pars demain, avec le train de".into()));
        assert!(set[2..].iter().all(|(c, l)| *c == "dialogue" && l.chars().count() <= 35));
    }

    #[test]
    fn pages_break_between_blocks_and_keep_headings_with_their_text() {
        // 53 lines, then a heading that would end the page: it opens page 2.
        let blocks = [(1, 2, true), (2, 51, false), (3, 2, true), (4, 4, false), (5, 50, false)];
        assert_eq!(page_starts(blocks, &[]), [(3, "2".into()), (5, "3".into())]);
        assert_eq!(page_starts([(1, 70, false), (2, 1, false)], &[]), [(2, "2".into())]);
    }

    #[test]
    fn locked_pages_keep_their_numbers_and_take_a_pages_or_join() {
        let locked = [(2, 2), (3, 3), (4, 4)];
        // As locked: one block a page.
        let page = |id| (id, 50, false);
        let s = |v: &[(u64, &str)]| v.iter().map(|&(id, n)| (id, n.to_string())).collect::<Vec<_>>();
        assert_eq!(page_starts([page(1), page(2), page(3), page(4)], &locked), s(&[(2, "2"), (3, "3"), (4, "4")]));
        // Page 2 grows by a block: it goes on 2A, and 3 stays 3.
        assert_eq!(
            page_starts([page(1), page(2), page(9), page(3), page(4)], &locked),
            s(&[(2, "2"), (9, "2A"), (3, "3"), (4, "4")])
        );
        // Page 3 is gone: page 2 takes its number. Pages after the last go on.
        assert_eq!(
            page_starts([page(1), page(2), page(4), page(5), page(6)], &locked),
            s(&[(2, "2-3"), (4, "4"), (5, "5"), (6, "6")])
        );
    }

    #[test]
    fn characters_and_page_lines() {
        assert_eq!(characters("@MARIE (V.O.)\nIl est vide."), ["MARIE"]);
        assert_eq!(characters("Marie entre.\n\nANNE\nOui.\n\nMARIE\nNon."), ["ANNE", "MARIE"]);
        assert!(characters("Marie entre.").is_empty());
        // An action of 61 characters wraps on two lines, then the blank line.
        assert_eq!(lines(&"a".repeat(61)), (3, 0));
        // Character, parenthetical, 36 characters of dialogue on two lines, blank.
        assert_eq!(lines(&format!("ANNE\n(bas)\n{}", "a".repeat(36))), (5, 4));
    }

    #[test]
    fn a_script_without_title_page_or_heading_still_makes_a_story() {
        let s = Story::from_fountain("EXTÉRIEUR du phare.\nNote: rien.", false);
        assert_eq!(s.title, "Sans titre");
        assert_eq!(outline(&s)[2].1, "EXTÉRIEUR du phare.\nNote: rien.");
        assert_eq!(Story::from_fountain("", false).acts.len(), 1);
    }
}
