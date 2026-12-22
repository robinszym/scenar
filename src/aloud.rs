//! The script as it is read aloud: who says what, in order.

use crate::model::{Level, Story};
use crate::{engine, fountain};

/// Something to say: the block it is of, who says it (`None`: the
/// narrator), and the words.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub block: u64,
    pub who: Option<String>,
    pub text: String,
}

/// What there is to say from the block `from` on; names and parentheticals
/// are left to the voices.
pub fn said(story: &Story, from: u64) -> Vec<Said> {
    let mut out: Vec<Said> = Vec::new();
    for n in story.live().into_iter().skip_while(|n| n.id != from).filter(|n| n.level != Level::Act) {
        let Some(node) = story.find(n.id) else { continue };
        if n.level == Level::Scene {
            let title = node.title.trim();
            let spoken = [("INT./EXT.", "Intérieur, extérieur."), ("INT.", "Intérieur."), ("EXT.", "Extérieur.")];
            let title = spoken
                .iter()
                .find_map(|(sign, said)| title.to_uppercase().strip_prefix(sign).map(|r| format!("{said}{r}")))
                .unwrap_or_else(|| title.into());
            // Capitals would be spelled out.
            out.push(Said { block: n.id, who: None, text: title.to_lowercase().replace(" - ", ", ") });
            continue;
        }
        let text = engine::plain(&node.text);
        let mut who = None;
        for (class, line) in fountain::elements(&text) {
            let line = text[line].trim();
            who = match class {
                "character" => Some(fountain::cue(line)),
                "dialogue" | "parenthetical" => who,
                _ => None,
            };
            if line.is_empty() || matches!(class, "character" | "parenthetical") {
                continue;
            }
            match out.last_mut().filter(|s| s.block == n.id && s.who == who && class == "dialogue") {
                Some(same) => same.text += &format!(" {line}"),
                None => out.push(Said { block: n.id, who: who.clone(), text: line.into() }),
            }
        }
    }
    out.retain(|s| s.text.chars().any(char::is_alphanumeric));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_read_from_a_block_on_by_who_says_it() {
        let s = Story::from_fountain("INT. QUAI - NUIT\n\nElle entre.\n\nANNE (V.O.)\n(bas)\nViens\nici.\n\n...", true);
        let scene = s.acts[0].children[0].clone();
        let all: Vec<_> = said(&s, scene.id).into_iter().map(|s| (s.who, s.text)).collect();
        assert_eq!(
            all,
            [
                (None, "intérieur. quai, nuit".into()),
                (None, "Elle entre.".into()),
                (Some("ANNE".into()), "Viens ici.".to_string())
            ]
        );
        assert_eq!(said(&s, scene.children[1].id).len(), 1);
    }
}
