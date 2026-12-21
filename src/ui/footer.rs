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
            <button class="btn" title="Ce qui est posé (@) puis payé (!) dans le scénario" on:click=move |_| st.show_tab(Tab::Elements)>
                {move || format!("{} élément{} posé{}", count(), plural(count()), plural(count()))}
                {move || match warnings() {
                    0 => String::new(),
                    n => format!(" · {n} à revoir"),
                }}
            </button>
            {move || {
                // Turns the changes into a version: on a link the writer keeps.
                let first = st.versions.with(Vec::is_empty);
                let n = st.changes.with(|c| c.count());
                (st.link.is_some() && !st.reader && (first || n > 0)).then(|| {
                    let label = if first {
                        "Créer la première version".to_string()
                    } else {
                        format!("{n} changement{} · Créer une version", if n > 1 { "s" } else { "" })
                    };
                    view! { <button class="btn version-now" on:click=move |_| new_version(st)>{label}</button> }
                })
            }}
        </footer>
    }
}

/// Opens Versions with the name of the new one to type.
fn new_version(st: State) {
    st.show_tab(Tab::Versions);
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
