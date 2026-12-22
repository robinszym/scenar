//! What to put right before a script leaves: what a reader would trip on, or
//! the PDF print wrong. Each is a slip, never a matter of taste.

use std::collections::HashSet;

use crate::model::{Level, Story};
use crate::{engine, fountain, pdf};

/// A slip, and the block it is in; `None` for the title of the story.
#[derive(Clone, Debug, PartialEq)]
pub struct Fault {
    pub block: Option<u64>,
    pub what: String,
}

/// The slips of `story`, in reading order.
pub fn check(story: &Story) -> Vec<Fault> {
    let live = story.live();
    let text = |id| story.find(id).map(|n| engine::plain(&n.text)).unwrap_or_default();
    let title = |id| story.find(id).map(|n| n.title.trim().to_string()).unwrap_or_default();
    let beats = || live.iter().filter(|n| n.level == Level::Beat);
    let cast: HashSet<String> = beats().flat_map(|n| fountain::characters(&text(n.id))).collect();

    let mut out = Vec::new();
    let mut fault = |block, what: String| out.push(Fault { block, what });
    if matches!(story.title.trim(), "" | "Sans titre") {
        fault(None, "Le scénario n'a pas de titre".into());
    }
    if let Some(c) = unprintable(&story.title) {
        fault(None, misprint(c));
    }
    // Who spoke last in the scene, no action since.
    let mut last: Option<String> = None;
    for n in &live {
        match n.level {
            Level::Act => {}
            Level::Scene => {
                last = None;
                let title = title(n.id);
                if matches!(title.as_str(), "" | "Nouvelle scène") {
                    fault(Some(n.id), "Scène sans titre".into());
                }
                if let Some(c) = unprintable(&title) {
                    fault(Some(n.id), misprint(c));
                }
            }
            Level::Beat => {
                let text = text(n.id);
                if text.trim().is_empty() {
                    fault(Some(n.id), "Beat vide".into());
                    continue;
                }
                for paragraph in text.split("\n\n").filter(|p| !p.trim().is_empty()) {
                    let mut lines = paragraph.trim().lines();
                    let first = lines.next().unwrap_or_default().trim().trim_start_matches('@');
                    let cue = fountain::cue(first);
                    let speaks = fountain::character(paragraph);
                    // A name with nothing under it, not an action that opens
                    // with one: `ANNE (V.O.)`, never `ANNE (40 ans) entre.`
                    let bare = first.starts_with(&cue) && (first == cue || first.ends_with(')'));
                    let alone = bare && lines.clone().next().is_none() && (cast.contains(&cue) || cue == "PERSONNAGE");
                    if cue == "PERSONNAGE" && (speaks.is_some() || alone) {
                        fault(Some(n.id), "« PERSONNAGE » attend un nom".into());
                    } else if alone
                        || speaks.is_some() && lines.all(|l| l.trim().is_empty() || l.trim().starts_with('('))
                    {
                        fault(Some(n.id), format!("{cue} n'a pas de réplique"));
                    } else if speaks.is_some() && speaks == last {
                        fault(Some(n.id), format!("{cue} parle deux fois de suite"));
                    }
                    last = speaks;
                }
                if let Some(c) = unprintable(&text) {
                    fault(Some(n.id), misprint(c));
                }
            }
        }
    }
    out
}

/// The first character of `text` the PDF cannot print.
fn unprintable(text: &str) -> Option<char> {
    text.chars().find(|&c| !c.is_whitespace() && pdf::byte(c).is_none())
}

fn misprint(c: char) -> String {
    format!("« {c} » s'imprimerait « ? » dans le PDF")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn faults(fountain: &str) -> Vec<String> {
        let story = Story::from_fountain(&format!("Title: T\n\n{fountain}"), true);
        check(&story).into_iter().map(|f| f.what).collect()
    }

    #[test]
    fn each_slip_is_found_once() {
        assert_eq!(
            faults("INT. QUAI\n\nANNE\nViens.\n\nANNE\nVite.\n\nANNE\n(bas)\n\nLéa sort.\n\nANNE"),
            ["ANNE parle deux fois de suite", "ANNE n'a pas de réplique", "ANNE n'a pas de réplique"]
        );
        assert_eq!(faults("INT. QUAI\n\nPERSONNAGE\nOui."), ["« PERSONNAGE » attend un nom"]);
        assert_eq!(faults("INT. QUAI\n\nIl rit 😀 fort."), ["« 😀 » s'imprimerait « ? » dans le PDF"]);
        assert_eq!(check(&Story::blank()).len(), 3, "no title, a scene untitled, an empty beat");
    }

    #[test]
    fn what_is_right_is_left_alone() {
        // Action between two speeches, a shout in capitals, free titles, French spaces.
        assert!(
            faults("INT. QUAI\n\nANNE\nViens\u{202f}!\n\nElle court.\n\nANNE\nVite.\n\nBOUM.\n\nCOUPE SUR :")
                .is_empty()
        );
        assert!(faults("INT. QUAI\n\nANNE\nViens.\n\nANNE (40 ans, grande) entre.\n\n.MONTAGE\n\nUn.").is_empty());
        assert!(faults(".Le quai\n\nUn.\n\n.La plage\n\nDeux.").is_empty());
        assert_eq!(check(&crate::example::kerlaz()), []);
    }
}
