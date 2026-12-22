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
            <button class="btn" title="Ce qui revient dans le scénario" on:click=move |_| st.show_tab(Tab::Elements)>
                {move || format!("{} élément{}", count(), plural(count()))}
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
                    let label = format!("Créer la v{}", st.next_version());
                    view! {
                        <button class="btn version-now" class:quiet=n == 0 && !first title="Garder le scénario tel qu'il est : un clic"
                            on:click=move |_| st.save_version(String::new())>{label}</button>
                    }
                })
            }}
        </footer>
    }
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}
