//! The footer: one line that counts the elements, opening the panel, and
//! how many of them are worth a second look, quietly: the panel lists them.

use leptos::prelude::*;

use crate::state::{State, Tab};

#[component]
pub fn Footer() -> impl IntoView {
    let st = expect_context::<State>();
    let count = move || st.analysis.with(|a| a.elements.len());
    let warnings = move || st.analysis.with(|a| a.warnings.len());
    if st.reader {
        // A reader counts what they said, not the elements.
        let mine = move || super::comments::mine(st);
        return view! {
            <footer class="footer">
                <button class="btn" title="Tes commentaires" on:click=move |_| st.show_tab(Tab::Reviews)>
                    {move || match mine() {
                        0 => "Aucun commentaire de toi encore".to_string(),
                        n => format!("{n} commentaire{} de toi", plural(n)),
                    }}
                </button>
                {super::aloud::playing(st)}
                {super::timeline::saved(st)}
            </footer>
        }
        .into_any();
    }
    view! {
        <footer class="footer">
            <button class="btn" title="Ce qui revient dans le scénario" on:click=move |_| st.show_tab(Tab::Elements)>
                {move || format!("{} élément{}", count(), plural(count()))}
                {move || match warnings() {
                    0 => String::new(),
                    n => format!(" · {n} à revoir"),
                }}
            </button>
            {move || st.aloud.get().is_none().then(|| super::typing::keys(expect_context()))}
            {super::aloud::playing(st)}
            {super::timeline::saved(st)}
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
    .into_any()
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}
