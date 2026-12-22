//! Final Draft's file format, `.fdx`: XML in which each paragraph of the
//! script says its element. Written from the lines the PDF prints; read by
//! way of Fountain, so that both imports cut acts, scenes and beats alike.
//!
//! Acts are left out of the file, as they are of the PDF.

use std::collections::HashSet;

use crate::engine;
use crate::fountain;
use crate::model::{Level, Story};

/// The story as a Final Draft script, with its title page.
pub fn to_fdx(story: &Story) -> String {
    let mut script = String::new();
    let numbers = story.scene_numbers();
    // Where the speech that ends the script so far starts, if one does.
    let mut speech = None;
    for n in story.live() {
        let Some(node) = story.find(n.id) else { continue };
        match n.level {
            Level::Act => {}
            Level::Scene => {
                speech = None;
                let number = numbers.iter().find(|s| s.scene == Some(n.id));
                let number = number.map_or(String::new(), |s| format!(" Number=\"{}\"", s.number));
                script += &paragraph("Scene Heading", &number, &node.title.trim().to_uppercase());
            }
            Level::Beat => {
                let text = engine::plain(&node.text);
                let mut dual = false;
                for (class, range) in fountain::elements(&text) {
                    let line = text[range.clone()].trim();
                    if !matches!(class, "character" | "parenthetical" | "dialogue") && (dual || !line.is_empty()) {
                        if std::mem::take(&mut dual) {
                            script += DUAL_END;
                        }
                        speech = None;
                    }
                    let (kind, align) = match class {
                        "character" => {
                            if let Some(at) = speech.filter(|_| text[range.end..].trim_start().starts_with('^')) {
                                script.insert_str(at, DUAL);
                                (dual, speech) = (true, None);
                            } else {
                                speech = Some(script.len());
                            }
                            ("Character", "")
                        }
                        "parenthetical" => ("Parenthetical", ""),
                        "dialogue" => ("Dialogue", ""),
                        "transition" => ("Transition", ""),
                        "centered" => ("Action", CENTER),
                        _ => ("Action", ""),
                    };
                    if !line.is_empty() {
                        script += &paragraph(kind, align, line);
                    }
                }
                if dual {
                    script += DUAL_END;
                }
            }
        }
    }
    let line = |text: &str| paragraph("General", CENTER, text);
    let mut title = line("").repeat(18) + &line(story.title.trim());
    if !story.author.trim().is_empty() {
        title += &[line(""), line(WRITTEN_BY[0]), line(""), line(story.author.trim())].concat();
    }
    if !story.contact.trim().is_empty() {
        title += &line("").repeat(12);
        title.extend(story.contact.trim().lines().map(|l| paragraph("General", "", l.trim())));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\" ?>\n\
         <FinalDraft DocumentType=\"Script\" Template=\"No\" Version=\"1\">\n\
         <Content>\n{script}</Content>\n<TitlePage>\n<Content>\n{title}</Content>\n</TitlePage>\n</FinalDraft>\n"
    )
}

const CENTER: &str = " Alignment=\"Center\"";
/// What holds two speeches said at once.
const DUAL: &str = "<Paragraph><DualDialogue>\n";
const DUAL_END: &str = "</DualDialogue></Paragraph>\n";
/// What a title page says before the author.
const WRITTEN_BY: [&str; 6] = ["Écrit par", "Written by", "Scénario de", "Screenplay by", "By", "de"];

fn paragraph(kind: &str, with: &str, text: &str) -> String {
    // XML has no place for control characters, escaped or not.
    let text: String = text.chars().filter(|c| !c.is_control()).collect();
    let text = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!("<Paragraph{with} Type=\"{kind}\"><Text>{text}</Text></Paragraph>\n")
}

/// The story a Final Draft script tells; see [`Story::from_fountain`].
pub fn from_fdx(xml: &str, per_paragraph: bool) -> Result<Story, String> {
    let (front, script) = paragraphs(xml).ok_or("ce fichier .fdx est illisible")?;
    let by = |l: &String| WRITTEN_BY.iter().any(|w| w.to_lowercase() == l.trim_end_matches(':').trim().to_lowercase());
    let author = front.iter().position(by).and_then(|i| front.get(i + 1));
    let mut out = format!("Title: {}\n", front.first().map_or("Sans titre", String::as_str));
    if let Some(author) = author {
        out += &format!("Author: {author}\n");
    }
    let mut speaking = false;
    for Paragraph { kind, centered, text, dual } in script {
        let text = text.trim();
        let spoken = matches!(kind.as_str(), "Parenthetical" | "Dialogue");
        out += if spoken && speaking { "\n" } else { "\n\n" };
        speaking = kind == "Character" || spoken && speaking;
        out += &match kind.as_str() {
            "Scene Heading" if fountain::scene_heading(text).is_none() => format!(".{text}"),
            "New Act" => format!("# {text}"),
            "Character" => text.to_uppercase() + if dual { " ^" } else { "" },
            "Transition" if fountain::layout(text) != "transition" => format!("> {text}"),
            _ if centered && !spoken => format!("> {text} <"),
            _ => text.into(),
        };
    }
    Ok(Story::from_fountain(&out, per_paragraph))
}

#[derive(Default)]
struct Paragraph {
    kind: String,
    centered: bool,
    text: String,
    /// Whether it is of the second speech of a dual dialogue.
    dual: bool,
}

/// The lines of the title page and the paragraphs of the script in `xml`,
/// but for the empty ones; `None` if it is not one. Paragraphs nest: a dual
/// dialogue holds two speeches, while the summary and the notes
/// a paragraph holds are not the script.
fn paragraphs(xml: &str) -> Option<(Vec<String>, Vec<Paragraph>)> {
    let script: HashSet<&str> = ["FinalDraft", "Content", "Paragraph", "DualDialogue", "Text"].into();
    let (mut front, mut out) = (Vec::new(), Vec::<Paragraph>::new());
    // The speeches of the dual dialogue open here.
    let mut speeches = 0;
    // The elements open here, and the paragraphs among them.
    let (mut path, mut open): (Vec<&str>, Vec<Paragraph>) = (Vec::new(), Vec::new());
    let mut rest = xml.trim_start_matches('\u{feff}').trim_start();
    let mut root = false;
    while !rest.is_empty() {
        let Some(tag) = rest.strip_prefix('<') else {
            let end = rest.find('<').unwrap_or(rest.len());
            if path.last() == Some(&"Text")
                && let Some(p) = open.last_mut()
            {
                p.text += &unescape(&rest[..end]);
            }
            rest = &rest[end..];
            continue;
        };
        if let Some(comment) = tag.strip_prefix("!--") {
            rest = &comment[comment.find("-->")? + 3..];
            continue;
        }
        let end = tag_end(tag)?;
        let (tag, after) = (&tag[..end], &tag[end + 1..]);
        rest = after;
        if tag.starts_with(['?', '!']) {
            continue;
        }
        if let Some(name) = tag.strip_prefix('/') {
            if path.pop()? != name.trim() {
                return None;
            }
            if name.trim() == "Paragraph" {
                let mut p = open.pop()?;
                if path.contains(&"DualDialogue") && p.kind == "Character" {
                    speeches += 1;
                    p.dual = speeches == 2;
                }
                if p.text.trim().is_empty() {
                } else if path.iter().all(|e| script.contains(e)) {
                    out.push(p);
                } else if path == ["FinalDraft", "TitlePage", "Content"] {
                    front.push(p.text.split_whitespace().collect::<Vec<_>>().join(" "));
                }
            }
            continue;
        }
        let name = tag.split(|c: char| c.is_whitespace() || c == '/').next()?;
        root |= path.is_empty() && name == "FinalDraft";
        if tag.ends_with('/') {
            continue;
        }
        path.push(name);
        if name == "DualDialogue" {
            speeches = 0;
        }
        if name == "Paragraph" {
            let kind = attribute(tag, "Type").unwrap_or_default();
            let centered = attribute(tag, "Alignment").as_deref() == Some("Center");
            open.push(Paragraph { kind, centered, ..Paragraph::default() });
        }
    }
    (root && path.is_empty()).then_some((front, out))
}

/// Where the `>` that closes a tag is: not one within quotes.
fn tag_end(tag: &str) -> Option<usize> {
    let mut quote = None;
    tag.char_indices().find_map(|(i, c)| {
        match quote {
            Some(q) if c == q => quote = None,
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == '>' => return Some(i),
            _ => {}
        }
        None
    })
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let value = tag.split_once(&format!(" {name}=\""))?.1;
    Some(unescape(value.split('"').next()?))
}

fn unescape(text: &str) -> String {
    let mut parts = text.split('&');
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let (entity, after) = part.split_once(';').unwrap_or((part, ""));
        let code = entity.strip_prefix("#x").map(|h| u32::from_str_radix(h, 16));
        let code = code.or_else(|| entity.strip_prefix('#').map(str::parse));
        match (entity, code) {
            ("amp", _) => out.push('&'),
            ("lt", _) => out.push('<'),
            ("gt", _) => out.push('>'),
            ("quot", _) => out.push('"'),
            ("apos", _) => out.push('\''),
            (_, Some(Ok(n))) => out.extend(char::from_u32(n)),
            _ => {
                out.push('&');
                out += part;
                continue;
            }
        }
        out += after;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_goes_to_final_draft_and_back() {
        let source = "Title: Le Phare & <moi>\nAuthor: Anne\n\nINT. QUAI - NUIT\n\nIl pleut.\n\nANNE (V.O.)\n(bas)\nViens.\n\nLÉA ^\nNon.\n\n\
                      COUPE SUR :\n\n> FIN <\n\n.LE PHARE\n\nLe @objet:pistolet(arme) brille.\n";
        let story = Story::from_fountain(source, true);
        let fdx = to_fdx(&story);
        assert!(fdx.contains("<Paragraph Type=\"Parenthetical\"><Text>(bas)</Text></Paragraph>"));
        assert!(fdx.contains("<Text>Le pistolet brille.</Text>"));
        let back = from_fdx(&fdx, true).unwrap();
        let plain = source.replace("@objet:pistolet(arme)", "pistolet");
        assert_eq!(fountain::to_fountain(&back), fountain::to_fountain(&Story::from_fountain(&plain, true)));
    }

    #[test]
    fn what_final_draft_adds_to_a_paragraph_is_not_the_script() {
        let xml = r##"<?xml version="1.0" encoding="UTF-8" standalone="no" ?><!-- a > b -->
            <FinalDraft DocumentType="Script" Version="5"><Content>
            <Paragraph Number="1" Type="Scene Heading"><SceneProperties Length="1/8" Title="a > b">
              <Summary><Paragraph Type="General"><Text>Résumé</Text></Paragraph></Summary></SceneProperties>
              <Text AdornmentStyle="0">Int. quai</Text><Text> - nuit</Text></Paragraph>
            <Paragraph Type="Action"><Text>Il dit &quot;non&quot; &#233;mu.</Text><ScriptNote ID="1">
              <Paragraph><Text>Note</Text></Paragraph></ScriptNote></Paragraph>
            <Paragraph><DualDialogue>
              <Paragraph Type="Character"><Text>Anne</Text></Paragraph>
              <Paragraph Type="Dialogue"><Text>Oui.</Text></Paragraph>
              <Paragraph Type="Character"><Text>Léa</Text></Paragraph>
              <Paragraph Type="Dialogue"><Text>Non.</Text></Paragraph></DualDialogue></Paragraph>
            <Paragraph Type="Transition"><Text>Noir.</Text></Paragraph><Paragraph Type="Action"/>
            </Content><TitlePage><Content><Paragraph><Text></Text></Paragraph>
            <Paragraph Alignment="Center"><Text>Le Phare</Text></Paragraph>
            <Paragraph><Text>Robin</Text></Paragraph></Content></TitlePage></FinalDraft>"##;
        let story = from_fdx(xml, false).unwrap();
        assert_eq!(
            fountain::to_fountain(&story),
            "Title: Le Phare\n\n# Nouvel acte\n\nInt. quai - nuit\n\nIl dit \"non\" ému.\n\nANNE\nOui.\n\nLÉA ^\nNon.\n\n> Noir.\n\n"
        );
    }

    #[test]
    fn what_is_not_a_script_is_refused() {
        for bad in ["", "Bonjour", "<html></html>", "<FinalDraft><Content>", "<FinalDraft></Content>"] {
            assert!(from_fdx(bad, false).is_err(), "{bad}");
        }
    }
}
