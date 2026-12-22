//! The story as a PDF in the standard screenplay format: A4, Courier 12,
//! 55 lines a page, headings and action from 1.5in, dialogue from 2.5in,
//! parentheticals from 3.1in, characters from 3.7in, transitions flush
//! right, the page number top right from page 2, and a title page.
//!
//! Courier is one of the fonts every PDF reader carries, and it is
//! monospaced: placing each line is all the typesetting there is, so the
//! file is written by hand, without a library. The pages break where the
//! editor shows them break, as [`crate::page`] says.
//!
//! Acts are left out, as Fountain's sections are; archived blocks too.
//! Locked pages keep their numbers, as scenes do, printed on both sides; the
//! lines of beats revised since are starred in the right margin, on a page
//! in the colour of the revision.

use std::collections::HashSet;

use crate::fountain;
use crate::model::Story;
use crate::page::{self, Row};

/// An A4 page, in points.
const WIDTH: f32 = 595.28;
const HEIGHT: f32 = 841.89;
/// A character of Courier 12, and a line.
const CHAR: f32 = 7.2;
const LINE: f32 = 12.0;
/// Where headings and action start, 1.5in from the left edge.
const LEFT: f32 = 108.0;
/// The baseline of a page's first line: a 1in top margin, and the line's
/// ascent.
const TOP: f32 = HEIGHT - 72.0 - 9.0;

/// Where a line of the element `class` starts.
fn x(class: &str, text: &str) -> f32 {
    let len = text.chars().count() as f32;
    match class {
        "character" => 266.4,
        "parenthetical" => 223.2,
        "dialogue" => 180.0,
        "transition" => LEFT + (60.0 - len).max(0.0) * CHAR,
        "centered" => LEFT + (60.0 - len).max(0.0) * CHAR / 2.0,
        _ => LEFT,
    }
}

/// Something printed on a page.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// The row it is on, from the top, and where it starts.
    pub row: usize,
    pub x: f32,
    pub text: String,
    /// Whether it is of a revised beat.
    pub revised: bool,
    /// Whether the speaker says it.
    pub said: bool,
}

/// The script's pages, each its number and its lines from the top, those
/// of the beats `revised` marked, those `speaker` says too.
pub fn pages(story: &Story, revised: &HashSet<u64>, speaker: Option<&str>) -> Vec<(String, Vec<Line>)> {
    let speaks = |class: &str, text: &str, now: bool| match class {
        "character" => speaker.is_some_and(|s| fountain::cue(text) == s),
        "parenthetical" | "dialogue" => now,
        _ => false,
    };
    let page = |(number, rows): (String, Vec<(u64, Row)>)| {
        let (mut said, mut beside) = (false, false);
        let mut out = Vec::new();
        for (i, (id, row)) in rows.into_iter().enumerate() {
            let mut print = |x: f32, text: String, said: bool| {
                if !text.is_empty() {
                    out.push(Line { row: i, x, text, revised: revised.contains(&id), said });
                }
            };
            said = speaks(row.class, &row.text, said);
            if let Some((class, text)) = row.right {
                beside = speaks(class, &text, beside);
                print(LEFT + inset(row.class), row.text, said);
                print(LEFT + 32.0 * CHAR + inset(class), text, beside);
                continue;
            }
            if let Some(n) = row.number {
                print(LEFT - (n.chars().count() + 2) as f32 * CHAR, n.clone(), false);
                print(LEFT + 61.0 * CHAR, n, false);
            }
            print(x(row.class, &row.text), row.text, said);
        }
        (number, out)
    };
    page::pages(story).into_iter().map(page).collect()
}

/// How far into its column a line of a dual dialogue starts.
fn inset(class: &str) -> f32 {
    match class {
        "character" => 9.0 * CHAR,
        "parenthetical" => 4.0 * CHAR,
        _ => 0.0,
    }
}

/// `c` in WinAnsiEncoding, the encoding of the built-in fonts: Latin-1,
/// plus the typographic quotes, dashes, ellipsis, œ and the euro; `None`
/// for a character the PDF cannot print.
pub(crate) fn byte(c: char) -> Option<u8> {
    Some(match c {
        ' '..='~' | '\u{a0}'..='\u{ff}' => c as u32 as u8,
        // The narrow no-break space French sets before `; ? !`.
        '\u{202f}' => 0xa0,
        '€' => 0x80,
        '…' => 0x85,
        'Œ' => 0x8c,
        '‘' => 0x91,
        '’' => 0x92,
        '“' => 0x93,
        '”' => 0x94,
        '–' => 0x96,
        '—' => 0x97,
        'œ' => 0x9c,
        _ => return None,
    })
}

/// `text` as a PDF string; a character it cannot print shows as `?`.
fn string(text: &str) -> Vec<u8> {
    let mut out = vec![b'('];
    for c in text.chars() {
        if matches!(c, '(' | ')' | '\\') {
            out.push(b'\\');
        }
        out.push(byte(c).unwrap_or(b'?'));
    }
    out.push(b')');
    out
}

/// The drawing of a page: each line of text at `(x, y)`, over a yellow band
/// for those `lit`, on `paper` when it has a colour.
fn content(lines: &[(f32, f32, String)], lit: &[(f32, f32, usize)], paper: Option<[f32; 3]>) -> Vec<u8> {
    let mut out = Vec::new();
    if let Some([r, g, b]) = paper {
        out.extend(format!("{r} {g} {b} rg 0 0 {WIDTH} {HEIGHT} re f\n").as_bytes());
    }
    for (x, y, chars) in lit {
        let width = *chars as f32 * CHAR + 4.0;
        out.extend(format!("1 0.93 0.45 rg {:.2} {:.2} {width:.2} {LINE} re f\n", x - 2.0, y - 3.0).as_bytes());
    }
    out.extend(b"0 g BT /F1 12 Tf\n");
    for (x, y, text) in lines.iter().filter(|l| !l.2.is_empty()) {
        out.extend(format!("1 0 0 1 {x:.2} {y:.2} Tm ").as_bytes());
        out.extend(string(text));
        out.extend(b" Tj\n");
    }
    out.extend(b"ET\n");
    out
}

/// The script as a PDF file: a title page with the title and `subtitle`
/// (a version, a date), then the script, the lines of the beats `revised`
/// starred, and those of `speaker` highlighted, for who plays them.
pub fn pdf(story: &Story, subtitle: &str, revised: &HashSet<u64>, speaker: Option<&str>) -> Vec<u8> {
    let centered = |text: &str, y: f32| ((WIDTH - text.chars().count() as f32 * CHAR) / 2.0, y, text.to_string());
    let title = story.title.trim().to_uppercase();
    let mut front = vec![centered(&title, HEIGHT * 0.6)];
    let author = story.author.trim();
    if !author.is_empty() {
        front.push(centered("Écrit par", HEIGHT * 0.6 - 3.0 * LINE));
        front.push(centered(author, HEIGHT * 0.6 - 5.0 * LINE));
    }
    front.push(centered(subtitle, HEIGHT * 0.6 - if author.is_empty() { 3.0 } else { 9.0 } * LINE));
    let contact = story.contact.trim().lines().rev().enumerate();
    front.extend(contact.map(|(i, l)| (LEFT, 72.0 + i as f32 * LINE, l.trim().to_string())));
    let mut drawn = vec![content(&front, &[], None)];
    let revision = story.lock.as_ref().map(|l| l.revision(0));
    for (n, (number, page)) in pages(story, revised, speaker).iter().enumerate() {
        let y = |l: &Line| TOP - l.row as f32 * LINE;
        let mut lines: Vec<(f32, f32, String)> = page.iter().map(|l| (l.x, y(l), l.text.clone())).collect();
        let lit: Vec<_> = page.iter().filter(|l| l.said).map(|l| (l.x, y(l), l.text.chars().count())).collect();
        // A revision mark right of the text, one a row.
        let mut starred: Vec<&Line> = page.iter().filter(|l| l.revised).collect();
        starred.dedup_by_key(|l| l.row);
        lines.extend(starred.iter().map(|l| (LEFT + 65.0 * CHAR, y(l), "*".to_string())));
        let revision = revision.filter(|_| !starred.is_empty());
        if let Some((name, _)) = revision {
            lines.push((LEFT, HEIGHT - 45.0, format!("Révision {name}")));
        }
        if n > 0 {
            let number = format!("{number}.");
            lines.push((WIDTH - 72.0 - number.len() as f32 * CHAR, HEIGHT - 36.0 - 9.0, number));
        }
        drawn.push(content(&lines, &lit, revision.map(|r| r.1)));
    }

    // Objects: 1 the catalog, 2 the page tree, 3 the font, then for each
    // page its dictionary and its drawing.
    let kids: Vec<String> = (0..drawn.len()).map(|i| format!("{} 0 R", 4 + 2 * i)).collect();
    let mut objects: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), drawn.len()).into_bytes(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>".to_vec(),
    ];
    for (i, stream) in drawn.into_iter().enumerate() {
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {WIDTH} {HEIGHT}] \
                 /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
                5 + 2 * i
            )
            .into_bytes(),
        );
        let mut body = format!("<< /Length {} >>\nstream\n", stream.len()).into_bytes();
        body.extend(stream);
        body.extend(b"endstream");
        objects.push(body);
    }
    let mut out = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend(object);
        out.extend(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for offset in offsets {
        out.extend(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend(
        format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes(),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(hay: &[u8], needle: &[u8]) -> usize {
        hay.windows(needle.len()).filter(|w| *w == needle).count()
    }

    #[test]
    fn a_pdf_holds_a_title_page_then_the_script_and_an_exact_index() {
        let story = crate::example::kerlaz();
        let file = pdf(&story, "v1", &HashSet::new(), None);
        let pages = pages(&story, &HashSet::new(), None).len();
        assert!(file.starts_with(b"%PDF-1.4"));
        assert_eq!(count(&file, b"/Type /Page "), pages + 1);
        // Every entry of the index points at its object.
        let text = String::from_utf8_lossy(&file);
        let xref = text.rfind("xref\n").unwrap();
        for (n, line) in text[xref..].lines().skip(3).take(3 + 2 * (pages + 1)).enumerate() {
            let at: usize = line[..10].parse().unwrap();
            assert!(file[at..].starts_with(format!("{} 0 obj", n + 1).as_bytes()));
        }
    }

    #[test]
    fn lines_go_to_their_column_without_signs_and_in_winansi() {
        let story = Story::from_fountain("INT. QUAI - NUIT\n\nLéa voit le @phare.\n\nANNE\n(bas)\nŒuvre « là ».", true);
        let page: Vec<(f32, String)> =
            pages(&story, &HashSet::new(), None)[0].1.iter().map(|l| (l.x, l.text.clone())).collect();
        assert_eq!(page[0], (LEFT, "INT. QUAI - NUIT".into()));
        assert!(page.contains(&(LEFT, "Léa voit le phare.".into())));
        assert!(page.contains(&(266.4, "ANNE".into())));
        assert!(page.contains(&(223.2, "(bas)".into())));
        assert_eq!(string("Œuvre « là » (1)"), b"(\x8cuvre \xab l\xe0 \xbb \\(1\\))".to_vec());
    }

    #[test]
    fn revised_beats_are_starred_and_locked_pages_keep_their_numbers() {
        let mut story = crate::example::kerlaz();
        let beat = story.acts[0].children[0].children[0].id;
        let revised = HashSet::from([beat]);
        let marked = pages(&story, &revised, None);
        let starred = marked[0].1.iter().filter(|l| l.revised).count();
        assert_eq!(starred, crate::fountain::set(&story.find(beat).unwrap().text).len());
        assert!(count(&pdf(&story, "", &revised, None), b"(*) Tj") == starred);
        // Locked on a page 7 that opens with the second scene.
        let second = story.acts[0].children[1].id;
        story.lock = Some(crate::model::Lock { version: 1, pages: vec![(second, 7)], ..Default::default() });
        let numbers: Vec<String> = pages(&story, &HashSet::new(), None).into_iter().map(|p| p.0).collect();
        assert_eq!(numbers[1], "7");
    }

    #[test]
    fn a_speaker_has_their_speeches_highlighted_and_no_one_elses() {
        let story = Story::from_fountain("INT. QUAI\n\nANNE (V.O.)\n(bas)\nViens.\n\nLÉA\nNon.\n\nElle sort.", false);
        let lit: Vec<String> = pages(&story, &HashSet::new(), Some("ANNE"))
            .remove(0)
            .1
            .into_iter()
            .filter(|l| l.said)
            .map(|l| l.text)
            .collect();
        assert_eq!(lit, ["ANNE (V.O.)", "(bas)", "Viens."]);
        assert_eq!(count(&pdf(&story, "", &HashSet::new(), Some("ANNE")), b" re f"), 3);
        assert_eq!(count(&pdf(&story, "", &HashSet::new(), None), b" re f"), 0);
    }

    #[test]
    fn the_title_page_says_who_and_a_revision_has_its_colour() {
        let mut story =
            Story::from_fountain("Title: A\nAuthor: Léa\nContact:\n    12, rue B\n    l@b.fr\n\nINT. A\n\na", true);
        let beat = HashSet::from([story.acts[0].children[0].children[0].id]);
        let file = pdf(&story, "v1", &beat, None);
        assert!(count(&file, &string("Léa")) == 1 && count(&file, b"(l@b.fr)") == 1 && count(&file, b"rg 0 0") == 0);
        story.lock = Some(crate::model::Lock { scenes: story.numbered(), round: 1, ..Default::default() });
        let file = pdf(&story, "v1", &beat, None);
        assert_eq!((count(&file, &string("Révision rose")), count(&file, b"1 0.88 0.92 rg 0 0")), (1, 1));
        assert_eq!(count(&file, b"(1) Tj"), 2);
    }

    #[test]
    fn who_speaks_at_once_is_highlighted_alone() {
        let story = Story::from_fountain("INT. A\n\nANNE\nOui.\n\nLÉA ^\nNon.", true);
        let page = pages(&story, &HashSet::new(), Some("LÉA")).remove(0).1;
        let said: Vec<_> = page.iter().filter(|l| l.said).map(|l| (l.row, l.text.as_str())).collect();
        assert_eq!(said, [(2, "LÉA"), (3, "Non.")]);
        assert_eq!(page.iter().filter(|l| l.row == 3).count(), 2);
    }
}
