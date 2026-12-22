//! Who and what is in each scene: a table, scene by scene, and its CSV.

use crate::engine::Category;
use crate::model::{Level, Story};
use crate::{engine, fountain, replace};

/// What a scene holds of a column: how many times they speak, or the
/// object comes, and whether it is there at all.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cell {
    pub count: usize,
    pub there: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grid {
    /// The characters who speak, the most present first, then the objects.
    pub columns: Vec<String>,
    /// How many of the columns are characters.
    pub cast: usize,
    /// Each scene: its id, its place, its title and a cell a column.
    pub rows: Vec<(u64, String, String, Vec<Cell>)>,
}

pub fn grid(story: &Story) -> Grid {
    let live = story.live();
    let text = |id: u64| story.find(id).map_or("", |n| n.text.as_str());
    let scenes: Vec<_> = live.iter().filter(|n| n.level == Level::Scene).collect();
    let beats: Vec<_> = live.iter().filter(|n| n.level == Level::Beat).collect();
    let mut columns: Vec<(String, Vec<Cell>)> = Vec::new();
    for (i, scene) in scenes.iter().enumerate() {
        for b in beats.iter().filter(|b| b.parent == Some(scene.id)) {
            for name in fountain::characters(&engine::plain(text(b.id))) {
                let at = columns.iter().position(|c| c.0 == name).unwrap_or_else(|| {
                    columns.push((name, vec![Cell::default(); scenes.len()]));
                    columns.len() - 1
                });
                columns[at].1[i].count += 1;
            }
        }
    }
    // Named in a scene without a word: there all the same.
    for (name, cells) in &mut columns {
        for (cell, scene) in cells.iter_mut().zip(&scenes) {
            let named = |id| {
                replace::find(text(id), name, true).iter().any(|r| text(id)[r.clone()].starts_with(char::is_uppercase))
            };
            cell.there = cell.count > 0 || beats.iter().any(|b| b.parent == Some(scene.id) && named(b.id));
        }
    }
    columns.sort_by_key(|(_, cells)| std::cmp::Reverse(cells.iter().filter(|c| c.there).count()));
    let cast = columns.len();
    for e in engine::analyze(beats.iter().map(|b| text(b.id))).elements {
        if e.category != Some(Category::Object) {
            continue;
        }
        let mut cells = vec![Cell::default(); scenes.len()];
        for o in &e.occurrences {
            if let Some(i) = scenes.iter().position(|s| beats[o.at.0].parent == Some(s.id)) {
                cells[i] = Cell { count: cells[i].count + 1, there: true };
            }
        }
        columns.push((e.name, cells));
    }
    let rows = scenes.iter().enumerate().map(|(i, s)| {
        let title = story.find(s.id).map(|n| n.title.trim().to_string()).unwrap_or_default();
        (s.id, s.label.clone(), title, columns.iter().map(|c| c.1[i]).collect())
    });
    Grid { rows: rows.collect(), cast, columns: columns.into_iter().map(|c| c.0).collect() }
}

impl Grid {
    /// The table for a spreadsheet, as a French one opens it: `;` between
    /// cells, and a mark that says the text is UTF-8.
    pub fn csv(&self) -> String {
        // A cell that starts as a formula would be run as one.
        let cell = |s: &str| {
            let guard = if s.starts_with(['=', '+', '-', '@']) { "'" } else { "" };
            format!("\"{guard}{}\"", s.replace('"', "\"\""))
        };
        let head = ["Scène", "Titre"].into_iter().chain(self.columns.iter().map(String::as_str)).map(cell);
        let mut lines = vec![head.collect::<Vec<_>>().join(";")];
        for (_, label, title, cells) in &self.rows {
            let shown = cells.iter().map(|c| match c {
                Cell { there: false, .. } => String::new(),
                Cell { count: 0, .. } => "x".into(),
                c => c.count.to_string(),
            });
            lines.push([cell(label), cell(title)].into_iter().chain(shown).collect::<Vec<_>>().join(";"));
        }
        format!("\u{feff}{}\r\n", lines.join("\r\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scene_counts_who_speaks_marks_who_is_there_and_the_objects() {
        let s = Story::from_fountain(
            "INT. \"A\"\n\nANNE\nLe @objet:phare.\n\nLÉA\nOui.\n\nANNE\nNon.\n\n.=B\n\nLéa regarde le phare. On dit anne.",
            true,
        );
        let g = grid(&s);
        assert_eq!((g.columns.as_slice(), g.cast), (["LÉA", "ANNE", "phare"].map(String::from).as_slice(), 2));
        let cells: Vec<Vec<(usize, bool)>> =
            g.rows.iter().map(|r| r.3.iter().map(|c| (c.count, c.there)).collect()).collect();
        assert_eq!(cells, [vec![(1, true), (2, true), (1, true)], vec![(0, true), (0, false), (1, true)]]);
        let csv = g.csv();
        assert!(csv.contains("\"I.1\";\"INT. \"\"A\"\"\";1;2;1\r\n\"I.2\";\"'=B\";x;;1"), "{csv}");
    }
}
