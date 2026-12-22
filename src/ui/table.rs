//! Who and what is in each scene, as a table in place of the script: a
//! click on a scene goes to it.

use leptos::prelude::*;
use scenar::grid::{Cell, grid};

use crate::state::State;
use crate::storage;

#[component]
pub fn Table() -> impl IntoView {
    let st = expect_context::<State>();
    let table = Memo::new(move |_| st.story.with(grid));
    let go = move |id| {
        st.over.set(None);
        st.reveal(id);
    };
    let export = move |_| {
        let title = st.story.with_untracked(|s| s.title.clone());
        if table.with_untracked(|t| storage::export_csv(&title, &t.csv())).is_err() {
            storage::alert("L'export a échoué.");
        }
    };
    let head = move || {
        table.with(|t| {
            let names = t.columns.iter().enumerate();
            names
                .map(|(i, c)| {
                    let object = i >= t.cast;
                    view! { <th scope="col" class:object=object><span>{c.clone()}</span></th> }
                })
                .collect_view()
        })
    };
    let rows = move || {
        table.with(|t| {
            t.rows
                .iter()
                .map(|(id, label, title, cells)| {
                    let id = *id;
                    let cells = cells.iter().zip(&t.columns).map(|(c, name)| {
                        let (shown, tip) = match c {
                            Cell { there: false, .. } => (String::new(), None),
                            Cell { count: 0, .. } => ("·".into(), Some(format!("{name} est là sans parler"))),
                            c => (c.count.to_string(), None),
                        };
                        view! { <td title=tip>{shown}</td> }
                    });
                    view! {
                        <tr>
                            <th scope="row">
                                <button on:click=move |_| go(id)><span class="mute">{label.clone()}</span>" "{title.clone()}</button>
                            </th>
                            {cells.collect_view()}
                        </tr>
                    }
                })
                .collect_view()
        })
    };
    view! {
        <div class="table-view">
            <div class="opened-head">
                <h2 class="heading">"Qui est dans chaque scène"</h2>
                <span class="hint">"Un chiffre : le nombre de répliques, ou de fois où l'objet revient. Un point : là sans parler."</span>
                <button class="btn" title="Pour Excel, Numbers…" on:click=export>"Exporter en .csv"</button>
                <button class="btn" on:click=move |_| st.over.set(None)>"Fermer"</button>
            </div>
            {move || if table.with(|t| t.columns.is_empty()) {
                view! { <p class="empty">"Personne ne parle encore."</p> }.into_any()
            } else {
                view! {
                    <div class="table-scroll">
                        <table>
                            <thead><tr><td></td>{head}</tr></thead>
                            <tbody>{rows}</tbody>
                        </table>
                    </div>
                }.into_any()
            }}
        </div>
    }
}
