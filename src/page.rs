//! The story set in pages, line by line: what the PDF prints, and where the
//! editor shows the sheets cut.
//!
//! A page breaks between beats, but in one that would leave much of the
//! page blank, or that no page holds: between its paragraphs, else within
//! one, two lines at least on each side; a speech cut says so, and who
//! speaks is named again.

use crate::fountain::{self, LINES_PER_PAGE};
use crate::model::{Level, Story};

/// The lines a page may leave blank rather than cut the beat that follows.
const BLANK: usize = 12;
/// The columns of a dual dialogue.
const DUAL: usize = 28;

/// A line of the script.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    /// Its element, as [`fountain::elements`] names it.
    pub class: &'static str,
    /// Empty for a blank line.
    pub text: String,
    /// What is said beside it at the same time, in the same way.
    pub right: Option<(&'static str, String)>,
    /// The number of the scene it opens, once numbers are locked.
    pub number: Option<String>,
}

impl Row {
    fn new(class: &'static str, text: impl Into<String>) -> Row {
        Row { class, text: text.into(), ..Row::default() }
    }

    fn is_blank(&self) -> bool {
        self.text.is_empty() && self.right.is_none()
    }

    fn is_spoken(&self) -> bool {
        matches!(self.class, "character" | "parenthetical" | "dialogue")
    }
}

/// A scene's heading or a beat, with the blank line after it.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub id: u64,
    pub heading: bool,
    pub rows: Vec<Row>,
}

/// A page after the first: the block and the row of it that open it, and
/// its number.
#[derive(Clone, Debug, PartialEq)]
pub struct Break {
    pub block: u64,
    pub row: usize,
    /// How many rows the block has.
    pub of: usize,
    pub number: String,
}

/// The scenes and beats that exist, in reading order, as the page sets them.
pub fn blocks(story: &Story) -> Vec<Block> {
    let numbers = story.scene_numbers();
    let mut out: Vec<Block> = Vec::new();
    for n in story.live().into_iter().filter(|n| n.level != Level::Act) {
        let Some(node) = story.find(n.id) else { continue };
        if n.level == Level::Scene {
            let own = numbers.iter().find(|s| s.scene == Some(n.id));
            let mut rows = Vec::new();
            for gone in own.iter().flat_map(|s| &s.gone) {
                rows.push(omitted(gone));
                rows.push(Row::default());
            }
            let number = own.map(|s| s.number.clone());
            rows.push(Row { number, ..Row::new("", node.title.trim().to_uppercase()) });
            rows.push(Row::default());
            out.push(Block { id: n.id, heading: true, rows });
        } else {
            let mut block = Block { id: n.id, heading: false, rows: Vec::new() };
            let mut rows = fountain::typeset(&node.text).into_iter().chain([("", String::new(), false)]).peekable();
            while let Some((class, text, dual)) = rows.next() {
                let mut speech = vec![Row::new(class, text)];
                if !dual {
                    block.rows.append(&mut speech);
                    continue;
                }
                while let Some((class, text, _)) = rows.next_if(|r| !r.1.is_empty()) {
                    speech.push(Row::new(class, text));
                }
                let before =
                    if block.rows.is_empty() { out.last_mut().filter(|b| !b.heading) } else { Some(&mut block) };
                if before.is_some_and(|b| beside(&mut b.rows, &speech)) {
                    // The blank line after it is the one after the first speech.
                    rows.next();
                } else {
                    block.rows.append(&mut speech);
                }
            }
            out.push(block);
        }
    }
    let gone = numbers.iter().filter(|s| s.scene.is_none()).flat_map(|s| &s.gone);
    if let Some(last) = out.last_mut() {
        last.rows.extend(gone.flat_map(|n| [omitted(n), Row::default()]));
    }
    out
}

fn omitted(number: &str) -> Row {
    Row { number: Some(number.into()), ..Row::new("", "SCÈNE SUPPRIMÉE") }
}

/// Sets `speech` beside the one that ends `rows`, if one does.
fn beside(rows: &mut Vec<Row>, speech: &[Row]) -> bool {
    let end = rows.len().saturating_sub(1);
    let start = rows[..end].iter().rposition(|r| !r.is_spoken() || r.right.is_some()).map_or(0, |i| i + 1);
    if start == end || rows[start].class != "character" {
        return false;
    }
    let (left, right) = (narrow(&rows[start..end]), narrow(speech));
    let row = |i: usize| {
        let (class, text) = left.get(i).cloned().unwrap_or_default();
        Row { right: Some(right.get(i).cloned().unwrap_or_default()), ..Row::new(class, text) }
    };
    let both: Vec<Row> = (0..left.len().max(right.len())).map(row).collect();
    rows.splice(start..end, both);
    true
}

/// A speech broken anew to a column of a dual dialogue.
fn narrow(speech: &[Row]) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    for lines in speech.chunk_by(|a, b| a.class == b.class) {
        let text = lines.iter().map(|r| r.text.as_str()).collect::<Vec<_>>().join(" ");
        out.extend(fountain::wrap(&text, DUAL).into_iter().map(|l| (lines[0].class, l)));
    }
    out
}

/// Where the last cut stands that leaves `room` lines at most before it.
fn cut(rows: &[Row], room: usize) -> Option<usize> {
    (1..=room.min(rows.len().saturating_sub(2))).rev().find(|&k| {
        if rows[k - 1].is_blank() {
            return true;
        }
        let from = rows[..k].iter().rposition(Row::is_blank).map_or(0, |i| i + 1);
        let to = rows[k..].iter().position(Row::is_blank).map_or(rows.len(), |i| k + i);
        if rows[k].is_blank() || rows[from..to].iter().any(|r| r.right.is_some() || r.number.is_some()) {
            return false;
        }
        match rows[from].class {
            // A line said on each side at least, room left to say it goes on.
            "character" => k < room && rows[k - 1].class == "dialogue" && k - from > 2 && to - k > 1,
            _ => k - from > 1 && to - k > 1,
        }
    })
}

/// The name to say again over the rest of the speech cut at `row`.
fn goes_on(rows: &[Row], row: usize) -> Option<&str> {
    let cue = rows[..row].iter().rev().take_while(|r| r.is_spoken()).last()?;
    (row > 0 && rows[row].is_spoken()).then_some(cue.text.as_str())
}

/// Where the pages start after the first. A heading never ends a page: it
/// goes over with its first line.
///
/// With `locked` pages, the blocks that opened them, with their numbers,
/// still do: a page that overflows goes on A pages (`12A`, `12B`), and the
/// numbers of pages gone are taken by the page before (`12-13`). Past the
/// last locked page, numbers go on as usual.
pub fn breaks(blocks: &[Block], locked: &[(u64, u32)]) -> Vec<Break> {
    let last = locked.iter().map(|l| l.1).max().unwrap_or(0);
    let (mut used, mut page, mut extra) = (0, 1, 0);
    let mut out: Vec<Break> = Vec::new();
    for Block { id, heading, rows } in blocks {
        let mut from = 0;
        if let Some(&(_, n)) = locked.iter().find(|l| l.0 == *id && l.1 > page) {
            if n > page + 1
                && extra == 0
                && let Some(before) = out.last_mut()
            {
                before.number = format!("{page}-{}", n - 1);
            }
            (page, extra, used) = (n, 0, 0);
            out.push(Break { block: *id, row: 0, of: rows.len(), number: n.to_string() });
        }
        loop {
            let left = &rows[from..];
            let room = LINES_PER_PAGE.saturating_sub(used);
            // On a page of its own, the blank line after it may fall off.
            let needs = left.len() + usize::from(*heading) - usize::from(used == 0 && !*heading);
            if needs <= room || left.is_empty() {
                used += left.len();
                break;
            }
            let at = match cut(left, room) {
                Some(k) if used == 0 || room > BLANK => k,
                _ if used > 0 => 0,
                _ => room,
            };
            from += at;
            // A page that opened within a beat has no block to its name, so
            // its number is free: it is no A page.
            if page >= last || !locked.iter().any(|l| l.1 == page + 1) {
                (page, extra) = (page + 1, 0);
            } else {
                extra += 1;
            }
            // shortcut: past Z, letters go on in ASCII; no page grows by 26.
            let letter = if extra > 0 { ((b'A' + extra - 1) as char).to_string() } else { String::new() };
            out.push(Break { block: *id, row: from, of: rows.len(), number: format!("{page}{letter}") });
            used = usize::from(from > 0 && goes_on(rows, from).is_some());
        }
    }
    out
}

/// Where the pages of `story` start after the first.
pub fn starts(story: &Story) -> Vec<Break> {
    breaks(&blocks(story), story.lock.as_ref().map_or(&[][..], |l| &l.pages))
}

/// The script's pages: each its number and its lines from the top, with
/// the block each is of.
pub fn pages(story: &Story) -> Vec<(String, Vec<(u64, Row)>)> {
    let blocks = blocks(story);
    let mut breaks = starts(story).into_iter().peekable();
    let mut pages = vec![("1".to_string(), Vec::new())];
    for Block { id, rows, .. } in &blocks {
        for (i, row) in rows.iter().enumerate() {
            if let Some(b) = breaks.next_if(|b| b.block == *id && b.row == i) {
                let mut top = Vec::new();
                if let Some(name) = goes_on(rows, i) {
                    pages.last_mut().expect("there is a page").1.push((*id, Row::new("character", "(À SUIVRE)")));
                    top.push((*id, Row::new("character", format!("{name} (SUITE)"))));
                }
                pages.push((b.number, top));
            }
            pages.last_mut().expect("there is a page").1.push((*id, row.clone()));
        }
    }
    pages
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Lock;

    fn block(id: u64, lines: usize, heading: bool) -> Block {
        let mut rows = vec![Row::new("", "a"); lines];
        rows[lines - 1] = Row::default();
        Block { id, heading, rows }
    }

    fn cuts(blocks: &[Block], locked: &[(u64, u32)]) -> Vec<(u64, usize, String)> {
        breaks(blocks, locked).into_iter().map(|b| (b.block, b.row, b.number)).collect()
    }

    fn s(v: &[(u64, usize, &str)]) -> Vec<(u64, usize, String)> {
        v.iter().map(|&(id, row, n)| (id, row, n.to_string())).collect()
    }

    #[test]
    fn pages_break_between_blocks_and_keep_headings_with_their_text() {
        // 53 lines, then a heading that would end the page: it opens page 2.
        let blocks =
            [block(1, 2, true), block(2, 51, false), block(3, 2, true), block(4, 42, false), block(5, 20, false)];
        assert_eq!(cuts(&blocks, &[]), s(&[(3, 0, "2"), (5, 0, "3")]));
        // Too long for a page, or leaving much of one blank: cut.
        assert_eq!(cuts(&[block(1, 70, false), block(2, 2, false)], &[]), s(&[(1, 55, "2")]));
        assert_eq!(cuts(&[block(1, 30, false), block(2, 40, false)], &[]), s(&[(2, 25, "2")]));
    }

    #[test]
    fn locked_pages_keep_their_numbers_and_take_a_pages_or_join() {
        let locked = [(2, 2), (3, 3), (4, 4)];
        // As locked: one block a page.
        let of = |ids: &[u64]| ids.iter().map(|&id| block(id, 50, false)).collect::<Vec<_>>();
        assert_eq!(cuts(&of(&[1, 2, 3, 4]), &locked), s(&[(2, 0, "2"), (3, 0, "3"), (4, 0, "4")]));
        // Page 2 grows by a block: it goes on 2A, and 3 stays 3.
        assert_eq!(cuts(&of(&[1, 2, 9, 3, 4]), &locked), s(&[(2, 0, "2"), (9, 0, "2A"), (3, 0, "3"), (4, 0, "4")]));
        // Page 3 is gone: page 2 takes its number. Pages after the last go on.
        assert_eq!(cuts(&of(&[1, 2, 4, 5, 6]), &locked), s(&[(2, 0, "2-3"), (4, 0, "4"), (5, 0, "5"), (6, 0, "6")]));
        // Page 2 opened within a beat when the pages were locked: still 2.
        let long = [block(1, 70, false), block(2, 50, false)];
        assert_eq!(cuts(&long, &[(2, 3)]), s(&[(1, 55, "2"), (2, 0, "3")]));
    }

    #[test]
    fn no_line_is_lost_and_a_speech_cut_names_its_speaker_again() {
        let words = |n| vec!["mot"; n].join(" ");
        let text = format!("INT. A\n\n{}\n\nANNE (V.O.)\n{}\n\n{}", words(680), words(150), words(500));
        let story = Story::from_fountain(&text, false);
        let pages = pages(&story);
        assert!(pages.len() == 2 && pages.iter().all(|p| p.1.len() <= LINES_PER_PAGE + 1));
        let said = |p: &(String, Vec<(u64, Row)>)| p.1.iter().map(|r| r.1.text.clone()).collect::<Vec<_>>();
        let all: Vec<String> = pages.iter().flat_map(said).collect();
        assert_eq!(all.iter().map(|l| l.matches("mot").count()).sum::<usize>(), 1330);
        let at = all.iter().position(|l| l == "(À SUIVRE)").expect("the speech is cut");
        assert_eq!(all[at + 1], "ANNE (V.O.) (SUITE)");
    }

    #[test]
    fn speeches_said_at_once_stand_side_by_side() {
        let story = Story::from_fountain("INT. A\n\nANNE\nOui.\n\nLÉA ^\n(bas)\nNon.\n\nElles rient.", true);
        let blocks = blocks(&story);
        let row = |l: (&'static str, &str), r: (&'static str, &str)| Row {
            right: Some((r.0, r.1.into())),
            ..Row::new(l.0, l.1)
        };
        assert_eq!(
            blocks[1].rows,
            [
                row(("character", "ANNE"), ("character", "LÉA")),
                row(("dialogue", "Oui."), ("parenthetical", "(bas)")),
                row(("", ""), ("dialogue", "Non.")),
                Row::default()
            ]
        );
        assert!(blocks[2].rows.is_empty());
        // With no one speaking before, it is a speech as any other.
        let alone = Story::from_fountain("INT. A\n\nLÉA ^\nNon.", true);
        assert_eq!(super::blocks(&alone)[1].rows[0], Row::new("character", "LÉA"));
    }

    #[test]
    fn locked_scenes_keep_their_numbers_new_ones_take_letters_gone_ones_say_so() {
        let mut story = Story::from_fountain("INT. A\n\na\n\nINT. B\n\nb\n\nINT. C\n\nc", true);
        let ids: Vec<u64> = story.acts[0].children.iter().map(|s| s.id).collect();
        assert!(story.scene_numbers().is_empty());
        story.lock = Some(Lock { scenes: story.numbered(), ..Lock::default() });
        let act = story.acts[0].id;
        let new = story.add(Some(act), Some(ids[0])).unwrap();
        story.set_archived(ids[1], true);
        let numbers: Vec<_> = story.scene_numbers().into_iter().map(|n| (n.scene, n.number, n.gone)).collect();
        assert_eq!(
            numbers,
            [
                (Some(ids[0]), "1".into(), vec![]),
                (Some(new), "1A".into(), vec![]),
                (Some(ids[2]), "3".into(), vec!["2".to_string()]),
            ]
        );
        let text: Vec<_> =
            blocks(&story).into_iter().flat_map(|b| b.rows).filter_map(|r| r.number.zip(Some(r.text))).collect();
        assert_eq!(text[2], ("2".into(), "SCÈNE SUPPRIMÉE".into()));
        // The last one gone is still said, and a variant keeps the number.
        story.set_archived(ids[2], true);
        assert_eq!(story.scene_numbers().last().unwrap().gone, ["2", "3"]);
        let variant = story.add_variant(ids[0]).unwrap();
        assert_eq!(story.scene_numbers()[0].number, "1");
        assert_eq!(story.scene_numbers()[0].scene, Some(variant));
    }
}
