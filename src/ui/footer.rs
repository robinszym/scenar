//! The footer: one line that counts the elements, opening the panel, and
//! how many of them are worth a second look, quietly: the panel lists them.

use leptos::prelude::*;

use crate::state::{Popup, State};

#[component]
pub fn Footer() -> impl IntoView {
    let st = expect_context::<State>();
    let count = move || st.analysis.with(|a| a.elements.len());
    let warnings = move || st.analysis.with(|a| a.warnings.len());
    view! {
        <footer class="footer">
            <button class="btn" on:click=move |ev| st.toggle_popup(Popup::Panel, &ev)>
                {move || format!("{} élément{}", count(), if count() == 1 { "" } else { "s" })}
                {move || match warnings() {
                    0 => String::new(),
                    n => format!(" · {n} à revoir"),
                }}
            </button>
        </footer>
    }
}
