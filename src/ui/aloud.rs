//! The script read aloud by the browser's voices: a narrator, and for each
//! character a voice of their own, or their own pitch when voices lack.

use leptos::prelude::*;
use scenar::aloud::{Said, said};
use wasm_bindgen::prelude::*;
use web_sys::{SpeechSynthesis, SpeechSynthesisUtterance, SpeechSynthesisVoice};

use crate::state::State;

fn synthesis() -> Option<SpeechSynthesis> {
    web_sys::window()?.speech_synthesis().ok()
}

/// Reads from the block `from` on, or from the scene one is in.
pub fn read(st: State, from: Option<u64>) {
    let Some(from) = from.or_else(|| super::tools::current(st, scenar::model::Level::Scene)) else { return };
    let Some(voice) = synthesis() else {
        return crate::storage::alert("Ce navigateur ne sait pas lire à voix haute.");
    };
    stop(st);
    let lines = st.story.with_untracked(|s| said(s, from));
    let mut cast: Vec<String> = Vec::new();
    for who in lines.iter().filter_map(|l| l.who.clone()) {
        if !cast.contains(&who) {
            cast.push(who);
        }
    }
    let turn = st.reading_turn.get_value();
    say(st, voice, StoredValue::new_local((lines, cast)), 0, turn);
}

pub fn stop(st: State) {
    st.reading_turn.update_value(|t| *t += 1);
    st.aloud.set(None);
    if let Some(voice) = synthesis() {
        voice.cancel();
    }
}

type Script = StoredValue<(Vec<Said>, Vec<String>), LocalStorage>;

/// Says the line `i`, then the next, until `turn` is over.
fn say(st: State, synthesis: SpeechSynthesis, script: Script, i: usize, turn: u32) {
    // `None` too once the page moved on.
    if st.reading_turn.try_get_value() != Some(turn) {
        return;
    }
    let line = script.with_value(|(lines, cast)| {
        let line = lines.get(i)?.clone();
        let rank = line.who.as_ref().and_then(|w| cast.iter().position(|c| c == w));
        Some((line, rank))
    });
    let Some((line, rank)) = line else { return st.aloud.set(None) };
    let Ok(words) = SpeechSynthesisUtterance::new_with_text(&line.text) else { return stop(st) };
    words.set_lang("fr-FR");
    let voices: Vec<SpeechSynthesisVoice> =
        synthesis.get_voices().iter().filter_map(|v| v.dyn_into().ok()).filter(french).collect();
    // The first voice tells; the others are shared out, each time around
    // at another pitch.
    let others = voices.len().saturating_sub(1).max(1);
    let at = rank.map_or(0, |r| if voices.len() > 1 { 1 + r % others } else { 0 });
    words.set_voice(voices.get(at));
    if let Some(r) = rank {
        words.set_pitch([1.0, 0.75, 1.3, 0.6, 1.5][if voices.len() > 1 { r / others } else { r + 1 } % 5]);
    }
    if st.aloud.get_untracked() != Some(line.block) {
        st.aloud.set(Some(line.block));
        st.reveal(line.block);
    }
    let next = synthesis.clone();
    let then = Closure::once_into_js(move || say(st, next, script, i + 1, turn));
    words.set_onend(Some(then.unchecked_ref()));
    // Stopping ends in an error too, but then the turn is over.
    let fail = Closure::once_into_js(move || {
        if st.reading_turn.try_get_value() == Some(turn) {
            stop(st);
        }
    });
    words.set_onerror(Some(fail.unchecked_ref()));
    synthesis.speak(&words);
}

fn french(v: &SpeechSynthesisVoice) -> bool {
    v.lang().to_lowercase().starts_with("fr")
}

/// While it is read, a way to stop, in the footer.
pub fn playing(st: State) -> impl IntoView {
    move || {
        st.aloud.get().map(|_| {
            view! { <button class="btn playing" on:click=move |_| stop(st)>"Arrêter la lecture"</button> }
        })
    }
}
