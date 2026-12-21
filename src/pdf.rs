//! The story as a PDF in the standard screenplay format: A4, Courier 12,
//! 55 lines a page, headings and action from 1.5in, dialogue from 2.5in,
//! parentheticals from 3.1in, characters from 3.7in, transitions flush
//! right, the page number top right from page 2, and a title page.
//!
//! Courier is one of the fonts every PDF reader carries, and it is
//! monospaced: placing each line is all the typesetting there is, so the
//! file is written by hand, without a library. The pages break where the
//! editor shows them break: both lay beats out with [`fountain::set`] and
//! break pages with [`fountain::page_starts`].
//!
//! Acts are left out, as Fountain's sections are; archived blocks too.

use std::collections::HashSet;

use crate::fountain;
use crate::model::Story;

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

/// The script's pages, each its lines from the top: where each starts, and
/// its text, empty for a blank line.
pub fn pages(story: &Story) -> Vec<Vec<(f32, String)>> {
    let blocks = fountain::blocks(story);
    let starts: HashSet<u64> = fountain::page_starts(blocks.iter().copied()).into_iter().map(|s| s.0).collect();
    let mut pages = vec![Vec::new()];
    for (id, _, heading) in blocks {
        if starts.contains(&id) {
            pages.push(Vec::new());
        }
        let page = pages.last_mut().expect("there is a page");
        let Some(node) = story.find(id) else { continue };
        if heading {
            page.push((LEFT, node.title.trim().to_uppercase()));
        } else {
            page.extend(fountain::set(&node.text).into_iter().map(|(class, line)| (x(class, &line), line)));
        }
        page.push((LEFT, String::new()));
    }
    pages
}

/// `text` as a PDF string in WinAnsiEncoding, the encoding of the built-in
/// fonts: Latin-1, plus the typographic quotes, dashes, ellipsis, œ and the
/// euro; any other character prints as `?`.
fn string(text: &str) -> Vec<u8> {
    let mut out = vec![b'('];
    for c in text.chars() {
        let byte = match c {
            '(' | ')' | '\\' => {
                out.push(b'\\');
                c as u8
            }
            ' '..='~' | '\u{a0}'..='\u{ff}' => c as u32 as u8,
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
            _ => b'?',
        };
        out.push(byte);
    }
    out.push(b')');
    out
}

/// The drawing of a page: each line of text at `(x, y)`.
fn content(lines: &[(f32, f32, String)]) -> Vec<u8> {
    let mut out = b"BT /F1 12 Tf\n".to_vec();
    for (x, y, text) in lines.iter().filter(|l| !l.2.is_empty()) {
        out.extend(format!("1 0 0 1 {x:.2} {y:.2} Tm ").as_bytes());
        out.extend(string(text));
        out.extend(b" Tj\n");
    }
    out.extend(b"ET\n");
    out
}

/// The script as a PDF file: a title page with the title and `subtitle`
/// (a version, a date), then the script.
pub fn pdf(story: &Story, subtitle: &str) -> Vec<u8> {
    let centered = |text: &str, y: f32| ((WIDTH - text.chars().count() as f32 * CHAR) / 2.0, y, text.to_string());
    let title = story.title.trim().to_uppercase();
    let mut drawn = vec![content(&[centered(&title, HEIGHT * 0.6), centered(subtitle, HEIGHT * 0.6 - 3.0 * LINE)])];
    for (n, page) in pages(story).iter().enumerate() {
        let mut lines: Vec<(f32, f32, String)> =
            page.iter().enumerate().map(|(row, (x, text))| (*x, TOP - row as f32 * LINE, text.clone())).collect();
        if n > 0 {
            let number = format!("{}.", n + 1);
            lines.push((WIDTH - 72.0 - number.len() as f32 * CHAR, HEIGHT - 36.0 - 9.0, number));
        }
        drawn.push(content(&lines));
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
        let file = pdf(&story, "v1");
        let pages = pages(&story).len();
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
        let page = &pages(&story)[0];
        assert_eq!(page[0], (LEFT, "INT. QUAI - NUIT".into()));
        assert!(page.contains(&(LEFT, "Léa voit le phare.".into())));
        assert!(page.contains(&(266.4, "ANNE".into())));
        assert!(page.contains(&(223.2, "(bas)".into())));
        assert_eq!(string("Œuvre « là » (1)"), b"(\x8cuvre \xab l\xe0 \xbb \\(1\\))".to_vec());
    }
}
