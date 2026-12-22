# Scenar

Un atelier d'écriture de scénario qui suit les éléments qui reviennent :
`@objet:pistolet`, `@concept:pardon` ou `@personnage:anne` marque un élément
et son type, et chaque autre occurrence du nom ou d'un alias le fait revenir.
La page est en Rust compilé en WASM avec Leptos. Sur `/`, le scénario est un
brouillon qui ne vit que dans le navigateur ; [Sauver] le met sur le serveur
sous un lien `/<16 caractères>`, que tous ceux qui l'ont éditent ensemble,
en temps réel, grâce au CRDT Yrs.

- `src/engine.rs` : le moteur de dépendances et ses quatre règles.
- `src/model.rs` : l'arbre Acte → Scène → Beat, l'archivage, le format JSON.
- `src/shared.rs`, `src/rank.rs` : le scénario partagé, document Yrs, et
  l'ordre des blocs frères.
- `src/fountain.rs` : l'import d'un scénario `.fountain` (sections → actes,
  en-têtes de scène → scènes, paragraphes → beats).
- `src/fdx.rs` : l'export et l'import `.fdx` (Final Draft).
- `src/typing.rs` : Entrée, Tab et ce qui est proposé pendant la frappe.
- `src/page.rs`, `src/pdf.rs` : la mise en page, page par page, et son PDF.
- `src/replace.rs` : renommer un personnage, chercher et remplacer.
- `src/grid.rs` : qui est dans chaque scène, en tableau et en `.csv`.
- `src/aloud.rs` : ce que dit la lecture à voix haute.
- `src/example.rs` : le scénario d'exemple de la première visite.
- `src/state.rs`, `src/link.rs`, `src/dnd.rs`, `src/storage.rs`, `src/ui/` :
  la page ; `fonts/` : Courier Prime (OFL).
- `server/` : `scenar-server`, qui garde les scénarios partagés et relaie
  les changements entre navigateurs (protocole de synchro Yjs).
- `DECISIONS.md` : les décisions de conception.

```
cargo test --workspace   # le moteur, le modèle, le document partagé, le serveur
trunk serve              # la page seule, http://localhost:8091
```

En production, sur scenar.cheapmo.ch, un seul conteneur (`Dockerfile`) sert
la page et `/api/*` : `scenar-server` sur 127.0.0.1:12011, derrière Caddy,
les scénarios dans `data/`. Les comptes passent par login.cheapmo.ch (OIDC,
`OIDC_CLIENT_SECRET` dans `.env`). Pour publier :

```
ssh doek@cheapmo.ch 'cd ~/scenar.cheapmo.ch && git pull && docker compose build && docker compose up -d'
```

## Licence

Le code est sous licence MIT (voir `LICENSE`). La police Courier Prime,
dans `fonts/`, reste sous sa propre licence SIL OFL 1.1 (`fonts/OFL.txt`).

## Écrire avec une IA

- `skill/scenar/SKILL.md` est un skill (format Agent Skills) qui apprend à Claude, à Codex ou à tout assistant qui le lit la syntaxe `@déclarer` / `!payer`, les quatre règles, et l'import Fountain. `skill/build.sh` l'assemble dans `target/skill/scenar` avec le site compilé et les binaires de la machine, plus un zip. Une fois installé (dossier copié dans `~/.claude/skills/`, ou zip ajouté sur claude.ai dans Paramètres → Capacités → Skills), Claude ouvre un scénario partagé sur https://scenar.cheapmo.ch et y écrit avec toi ; sur claude.ai, il faut aussi autoriser le domaine `scenar.cheapmo.ch`. `scripts/start.sh` lance à la place un Scenar local (un seul processus, port 8093). Le `Dockerfile` construit le Scenar en ligne.
- `cli/` est la commande `scenar` (`cargo install --path cli`) : `scenar pull <lien> f.json`, `scenar push <lien> f.json`, `scenar new <serveur> f.fountain`. Elle lit et modifie un scénario partagé pendant que d'autres l'éditent dans leur navigateur, par `GET` / `POST /api/stories/{id}/doc`.
