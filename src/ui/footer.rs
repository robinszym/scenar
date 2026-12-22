//! The footer: one line that counts the elements, opening the panel, and
//! how many of them are worth a second look, quietly: the panel lists them.

use leptos::prelude::*;

use crate::state::{State, Tab};

#[component]
pub fn Footer() -> impl IntoView {
    let st = expect_context::<State>();
    let count = move || st.analysis.with(|a| a.elements.len());
    let warnings = move || st.analysis.with(|a| a.warnings.len());
    view! {
        <footer class="footer">
            <button class="btn" title="Ce qui est semé (@) puis récolté (!) dans le scénario" on:click=move |_| st.show_tab(Tab::Elements)>
                {move || format!("{} élément{} semé{}", count(), plural(count()), plural(count()))}
                {move || match warnings() {
                    0 => String::new(),
                    n => format!(" · {n} à revoir"),
                }}
            </button>
            {move || {
                // Always there on a link the writer keeps: the changes become a version.
                let first = st.versions.with(Vec::is_empty);
                let n = st.changes.with(|c| c.count());
                (st.link.is_some() && !st.reader).then(|| {
                    // The count goes on a phone, where the line has no room for it.
                    let label = if first {
                        view! { "Créer la première version" }.into_any()
                    } else if n == 0 {
                        view! { <span class="count">"Aucun changement · "</span> "Créer une version" }.into_any()
                    } else {
                        let count = format!("{n} changement{} · ", if n > 1 { "s" } else { "" });
                        view! { <span class="count">{count}</span> "Créer une version" }.into_any()
                    };
                    view! { <button class="btn version-now" class:quiet=n == 0 && !first on:click=move |_| new_version(st)>{label}</button> }
                })
            }}
        </footer>
    }
}

/// Opens Versions with the name of the new one to type.
fn new_version(st: State) {
    st.show_tab(Tab::History);
    request_animation_frame(|| {
        let input = document().query_selector(".panel input.name").ok().flatten();
        if let Some(el) = input.and_then(|e| wasm_bindgen::JsCast::dyn_into::<web_sys::HtmlElement>(e).ok()) {
            _ = el.focus();
        }
    });
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}
