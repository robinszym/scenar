//! The circle, as on a Storyclock: the scenes around a dial, each as long
//! as its text, the acts in its quarters; across it, a line from each
//! appearance to the next, and dashed, the scenes set to answer each other.
//! A click on a scene goes to it in the script.

use std::collections::HashMap;

use leptos::prelude::*;
use scenar::model::Level;

use crate::state::State;

/// The length, in characters, below which no scene goes, so that a short
/// one stays in sight and in reach.
const LEAST: f64 = 200.0;
const C: f64 = 220.0;
const R: f64 = 160.0;

/// A scene on the dial: where it starts and ends, from 0 to 1.
#[derive(Clone, PartialEq)]
struct Arc {
    id: u64,
    act: u64,
    number: String,
    from: f64,
    to: f64,
}

impl Arc {
    fn middle(&self) -> f64 {
        (self.from + self.to) / 2.0
    }
}

/// The point at `f` of the way round, from the top, clockwise, `r` from the centre.
fn at(f: f64, r: f64) -> (f64, f64) {
    let a = f * std::f64::consts::TAU - std::f64::consts::FRAC_PI_2;
    (C + r * a.cos(), C + r * a.sin())
}

/// The scenes in reading order, each its share of the dial.
fn arcs(st: State) -> Vec<Arc> {
    let scenes: Vec<(u64, u64, String, f64)> = st.live.with(|l| {
        let mut weight: HashMap<u64, f64> = HashMap::new();
        st.story.with(|s| {
            for n in l.iter().filter(|n| n.level == Level::Beat) {
                let chars = s.find(n.id).map_or(0, |b| b.text.chars().count());
                *weight.entry(n.parent.unwrap_or_default()).or_default() += chars as f64;
            }
        });
        l.iter()
            .filter(|n| n.level == Level::Scene)
            .map(|n| {
                (
                    n.id,
                    n.parent.unwrap_or_default(),
                    n.label.clone(),
                    weight.get(&n.id).copied().unwrap_or(0.0).max(LEAST),
                )
            })
            .collect()
    });
    let total: f64 = scenes.iter().map(|s| s.3).sum::<f64>().max(1.0);
    let mut start = 0.0;
    scenes
        .into_iter()
        .map(|(id, act, number, w)| {
            let from = start / total;
            start += w;
            Arc { id, act, number, from, to: start / total }
        })
        .collect()
}

/// The scene at `f` of the way round.
fn scene_at(arcs: &[Arc], f: f64) -> Option<&Arc> {
    arcs.iter().find(|a| a.from <= f && f < a.to).or(arcs.last())
}

#[component]
pub fn Circle() -> impl IntoView {
    let st = expect_context::<State>();
    let arcs = Memo::new(move |_| arcs(st));
    // The scene each beat is in, by the engine's index.
    let scene_of = Memo::new(move |_| {
        st.beats.with(|b| {
            st.live
                .with(|l| b.iter().map(|id| l.iter().find(|n| n.id == *id).and_then(|n| n.parent)).collect::<Vec<_>>())
        })
    });
    // Each element from one scene it is in to the next, one line per element and pair.
    let ties = Memo::new(move |_| {
        let mut out: Vec<(u64, u64, String)> = Vec::new();
        st.analysis.with(|a| {
            scene_of.with(|s| {
                for d in a.dependencies() {
                    let (Some(Some(x)), Some(Some(y))) = (s.get(d.from.0), s.get(d.to.0)) else { continue };
                    let name = a.elements.get(d.element).map(|e| e.name.clone()).unwrap_or_default();
                    if x != y && !out.iter().any(|t| t.0 == *x && t.1 == *y && t.2 == name) {
                        out.push((*x, *y, name));
                    }
                }
            })
        });
        out
    });
    let pointed = RwSignal::new(None::<u64>);
    let linking = RwSignal::new(None::<u64>);
    let show_ties = RwSignal::new(true);
    let show_mirrors = RwSignal::new(true);
    // The scene shown on the side: the one pointed, else the one selected.
    let shown = move || {
        pointed.get().or_else(|| {
            let sel = st.selected.get()?;
            st.live.with(|l| {
                let mut id = sel;
                while let Some(n) = l.iter().find(|n| n.id == id) {
                    if n.level == Level::Scene {
                        return Some(id);
                    }
                    id = n.parent?;
                }
                None
            })
        })
    };
    let middle = move |id: u64| arcs.with(|a| a.iter().find(|s| s.id == id).map(Arc::middle));
    let chord = move |x: u64, y: u64| -> Option<String> {
        let ((x1, y1), (x2, y2)) = (at(middle(x)?, R - 12.0), at(middle(y)?, R - 12.0));
        Some(format!("M {x1:.1} {y1:.1} Q {C} {C} {x2:.1} {y2:.1}"))
    };
    let lit = move |x: u64, y: u64| shown().is_some_and(|s| s == x || s == y);
    let click = move |id: u64| match linking.get_untracked() {
        Some(a) if a != id => {
            st.edit(|s| {
                if !s.mirrors.iter().any(|&(p, q)| (p, q) == (a, id) || (q, p) == (a, id)) {
                    s.mirrors.push((a, id));
                }
            });
            linking.set(None);
        }
        Some(_) => linking.set(None),
        None => {
            st.circle.set(false);
            st.reveal(id);
        }
    };
    let ring = move || {
        arcs.get()
            .into_iter()
            .map(|a| {
                let (x0, y0) = at(a.from + 0.002, R);
                let (x1, y1) = at(a.to - 0.002, R);
                let large = if a.to - a.from > 0.5 { 1 } else { 0 };
                let (tx, ty) = at(a.middle(), R + 22.0);
                let id = a.id;
                let title = move || st.story.with(|s| s.label(id));
                let number = a.number.clone();
                let tip = move || format!("{} {}", number, title());
                view! {
                    <path class="scene" class:on=move || shown() == Some(id)
                        class:warns=move || st.scene_warns(id)
                        d=format!("M {x0:.1} {y0:.1} A {R} {R} 0 {large} 1 {x1:.1} {y1:.1}")
                        on:mouseenter=move |_| pointed.set(Some(id))
                        on:mouseleave=move |_| pointed.set(None)
                        on:click=move |_| click(id)>
                        <title>{tip}</title>
                    </path>
                    {(a.to - a.from > 0.03).then(|| view! {
                        <text class="number" x=format!("{tx:.1}") y=format!("{:.1}", ty + 4.0) text-anchor="middle">{a.number.clone()}</text>
                    })}
                }
            })
            .collect_view()
    };
    // The acts in their quarters: a mark where one starts, its name inside.
    let acts = move || {
        let arcs = arcs.get();
        let mut seen: Vec<u64> = Vec::new();
        arcs.iter()
            .filter(|a| {
                let first = !seen.contains(&a.act);
                seen.push(a.act);
                first
            })
            .map(|a| {
                let end = arcs.iter().filter(|b| b.act == a.act).map(|b| b.to).fold(a.from, f64::max);
                let ((x1, y1), (x2, y2)) = (at(a.from, R - 8.0), at(a.from, R + 8.0));
                let (tx, ty) = at((a.from + end) / 2.0, R - 44.0);
                let act = a.act;
                let name = move || {
                    let label = st.live.with(|l| l.iter().find(|n| n.id == act).map(|n| n.label.clone())).unwrap_or_default();
                    let title = st.story.with(|s| s.label(act));
                    if scenar::model::restates(&label, &title) { title } else { format!("Acte {label}") }
                };
                view! {
                    <line class="act-mark" x1=format!("{x1:.1}") y1=format!("{y1:.1}") x2=format!("{x2:.1}") y2=format!("{y2:.1}")/>
                    <text class="act-name" x=format!("{tx:.1}") y=format!("{ty:.1}") text-anchor="middle">{name}</text>
                }
            })
            .collect_view()
    };
    // The quarters, as a Storyclock marks them, without hours.
    let quarters = (0..4)
        .map(|q| {
            let ((x1, y1), (x2, y2)) = (at(q as f64 / 4.0, R + 34.0), at(q as f64 / 4.0, R + 44.0));
            view! { <line class="quarter" x1=format!("{x1:.1}") y1=format!("{y1:.1}") x2=format!("{x2:.1}") y2=format!("{y2:.1}")/> }
        })
        .collect_view();
    let lines = move || {
        let ties = if show_ties.get() { ties.get() } else { Vec::new() };
        let ties = ties.into_iter().filter_map(|(x, y, name)| {
            let d = chord(x, y)?;
            Some(view! { <path class="tie" class:lit=move || lit(x, y) d=d><title>{name}</title></path> })
        });
        let mirrors = if show_mirrors.get() { st.story.with(|s| s.mirrors.clone()) } else { Vec::new() };
        let mirrors = mirrors.into_iter().filter_map(|(x, y)| {
            let d = chord(x, y)?;
            Some(view! { <path class="mirror" class:lit=move || lit(x, y) d=d/> })
        });
        view! { {ties.collect_view()} {mirrors.collect_view()} }
    };
    let name = move |id: u64| {
        let number = st.live.with(|l| l.iter().find(|n| n.id == id).map(|n| n.label.clone())).unwrap_or_default();
        format!("{number} · {}", st.story.with(|s| s.label(id)))
    };
    let side = move || {
        let Some(id) = shown() else {
            return view! { <p class="hint">"Survole une scène pour voir ses liens."</p> }.into_any();
        };
        let ties = ties.get().into_iter().filter(|t| t.0 == id || t.1 == id).map(|(x, y, el)| {
            let (sign, other) = if x == id { ("→", y) } else { ("←", x) };
            view! { <div>{format!("{el} {sign} {}", name(other))}</div> }
        });
        let mirrors =
            st.story.with(|s| s.mirrors.clone()).into_iter().filter(|m| m.0 == id || m.1 == id).map(|(x, y)| {
                let other = if x == id { y } else { x };
                view! {
                    <div>{format!("miroir ↔ {}", name(other))}" "
                        <button class="at" title="Défaire ce miroir"
                            on:click=move |_| st.edit(|s| s.mirrors.retain(|&m| m != (x, y)))>"×"</button>
                    </div>
                }
            });
        view! {
            <div class="scene-name">{name(id)}</div>
            <h3 class="heading">"Liens"</h3>
            <div class="links">{ties.collect_view()}{mirrors.collect_view()}</div>
            {(!st.reader).then(|| view! {
                <button class="btn" on:click=move |_| linking.set(Some(id))>"Relier à une scène en miroir"</button>
            })}
        }
        .into_any()
    };
    // Which scene stands at each turning point of the Storyclock.
    let marks = move || {
        let arcs = arcs.get();
        [(0.25, "Premier tournant"), (0.5, "Point milieu"), (0.75, "Crise")]
            .into_iter()
            .filter_map(|(f, what)| {
                scene_at(&arcs, f).map(|a| view! { <div>{format!("{what} : {}", name(a.id))}</div> })
            })
            .collect_view()
    };
    view! {
        <div class="circle-view" class:linking=move || linking.get().is_some()>
            <svg class="circle" viewBox="0 0 440 440" role="img" aria-label="Les scènes en cercle et leurs liens">
                <circle cx=C cy=C r=R class="rim"/>
                {quarters}
                {lines}
                {ring}
                {acts}
            </svg>
            <aside class="circle-side">
                {move || linking.get().map(|a| view! {
                    <p class="hint linking">{format!("Clique la scène qui répond à {}. ", name(a))}
                        <button class="at" on:click=move |_| linking.set(None)>"Annuler"</button></p>
                })}
                {side}
                <h3 class="heading">"Repères"</h3>
                <div class="links">{marks}</div>
                <h3 class="heading">"Afficher"</h3>
                <label class="option"><input type="checkbox" prop:checked=show_ties
                    on:change=move |ev| show_ties.set(event_target_checked(&ev))/>" réapparitions"</label>
                <label class="option"><input type="checkbox" prop:checked=show_mirrors
                    on:change=move |ev| show_mirrors.set(event_target_checked(&ev))/>" miroirs"</label>
            </aside>
        </div>
    }
}
