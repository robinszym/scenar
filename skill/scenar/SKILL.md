---
name: scenar
description: Écrit un scénario avec l'utilisateur dans Scenar (scenar.cheapmo.ch), l'éditeur de scénario collaboratif, en direct dans le même document. À utiliser dès qu'on parle de Scenar, qu'on veut écrire, relire ou réécrire un scénario, une scène ou des dialogues à plusieurs, ouvrir ou importer un .fountain, ou travailler sur un lien partagé Scenar.
---

# Scenar

Scenar est un éditeur de scénario. Un scénario y est un arbre : des **actes**, qui contiennent des **scènes**, qui contiennent des **beats** (le texte d'une scène, action et dialogues, ou un morceau de scène). En arrière-plan, Scenar suit aussi les **éléments** du récit qui reviennent (un objet, un personnage, une info), grâce à de petites marques dans le texte.

Ton travail est d'abord d'écrire un bon scénario avec l'utilisateur. Les marques d'éléments sont un outil discret : tu les poses toi-même, en relisant, sans en faire le sujet de la conversation.

## D'abord : ouvrir le scénario partagé

Scenar tourne en ligne sur **https://scenar.cheapmo.ch** : tous ceux qui ont le lien d'un scénario y écrivent ensemble, toi compris. Commence par là, avant d'écrire quoi que ce soit, dès que tu peux lancer des commandes (Claude Code, Codex, claude.ai avec l'exécution de code…). `<skill>` est le dossier de ce fichier, et `scenar` désigne `sh <skill>/scripts/scenar`.

1. Choisis le scénario sur lequel vous allez écrire ensemble :
   - L'utilisateur donne un lien partagé (`https://…/` suivi de 16 lettres et chiffres) : prends celui-là.
   - Sinon, il faut un nouveau scénario. Sur scenar.cheapmo.ch, seul quelqu'un de connecté (compte login.cheapmo.ch) en crée un : demande à l'utilisateur d'ouvrir https://scenar.cheapmo.ch, de se connecter (Fichier → Se connecter), de cliquer « Sauver » et de te donner le lien. Le scénario sera dans « Mes scénarios ».
   - S'il a un fichier `.fountain` ou `.json`, remplis ensuite ce scénario avec : `scenar fill <lien> <fichier>`.
   - Sur un serveur sans comptes (le tien, en local), `scenar new <serveur> [fichier]` crée directement le scénario et affiche son lien.
2. Ouvre ce lien pour l'utilisateur :
   - Dans l'app Claude (desktop), ouvre-le dans le navigateur intégré.
   - Sur un ordinateur, sinon : `open <lien>` (macOS) ou `xdg-open <lien>` (Linux).
   - Dans un bac à sable (claude.ai) : tu ne peux pas ouvrir de page ; donne le lien, il l'ouvre.
   Donne-lui toujours aussi le lien en clair.
3. Écris dans ce scénario avec `scenar pull` / `push` (voir plus bas), pendant que l'utilisateur écrit dans la page. Chacun voit les modifications de l'autre en direct.

Si une commande `scenar` échoue faute de réseau (domaine bloqué, « could not resolve host », 403 du proxy) : donne-lui ce lien cliquable, [Paramètres → Capacités](https://claude.ai/settings/capabilities), et dis-lui d'y ajouter `scenar.cheapmo.ch` aux domaines autorisés, puis d'ouvrir une nouvelle conversation (sur un plan Team ou Enterprise, c'est l'admin qui le fait), et en attendant écris un `.fountain` qu'il importe avec **Fichier → Importer** sur https://scenar.cheapmo.ch. Si `scenar` dit qu'il n'a pas de binaire pour cette machine, même chose : `.fountain`.

Sans aucun moyen de lancer de commande (ChatGPT, un chat sans outils), écris directement le `.fountain`.

**Hors ligne, ou si l'utilisateur veut garder le scénario sur sa machine** (Claude Code sur macOS) : `sh <skill>/scripts/start.sh` lance Scenar en local et affiche son adresse (`http://localhost:8093`) ; utilise-la à la place de https://scenar.cheapmo.ch. Les scénarios y sont gardés dans `~/.scenar/stories`, et seul cet ordinateur y a accès.

## Versions et relecture

Dans le site, l'onglet Versions garde le scénario tel qu'il est sous un nom, comme un commit ; une barre dans la marge montre ce qui a changé depuis, mot à mot. Après une passe importante de ta part, propose en une phrase d'en créer une. Pour des retours sans risque, Fichier → « Lien de relecture » donne un lien où l'on lit et commente sans pouvoir modifier.

## Les éléments : une passe que tu fais toi-même

Écris d'abord, naturellement, sans marques. Puis, après chaque passage écrit ou modifié (et une fois sur l'ensemble quand tu découvres un scénario), relis le texte et repère les **éléments réutilisés** : un objet, une info, un détail ou un personnage qui apparaît une fois et qui compte de nouveau plus loin. Pour chacun :

- à sa première apparition qui compte, ajoute `@`, son type et son nom : `@objet:` pour une chose (« Elle sort un @objet:sifflet doré »), `@concept:` pour une idée, un thème, une information (« le @concept:pardon »), `@personnage:` pour quelqu'un (« @personnage:Anne entre »). Si l'élément revient sous d'autres mots, donne-les entre parenthèses : `@objet:sifflet(appeau)`. Un pluriel est un autre mot : `@objet:poing(poings)` ;
- ses autres apparitions restent telles quelles : Scenar les reconnaît seul, et le site montre où chaque élément revient, rangé par type.

Un nom est fait de lettres et de chiffres, avec des mots reliés par `-` ou `_` (`@objet:boîte-noire`). Ne marque que ce qui revient et compte pour l'histoire, pas chaque objet du décor : quelques éléments par acte suffisent. Un seul tag par élément. Si un ancien scénario contient des `!nom`, laisse-les : Scenar les lit comme un `@`.

En faisant cette passe, tu verras parfois un élément mis en avant qui ne revient jamais (le site le signale : « n'apparaît qu'une fois »), ou un objet qui tombe du ciel au moment décisif. Si c'est clairement un oubli, corrige-le discrètement (une ligne plus tôt qui le montre, ou une réutilisation plus loin) ou signale-le en une phrase à la fin, parmi tes autres remarques. N'en parle pas sinon : pas de vocabulaire technique avec l'utilisateur, sauf s'il le demande.

## Écrire un fichier à importer (.fountain)

Scenar importe le format Fountain (fountain.io), qu'il lit ainsi :

- La page de titre (`Title: …` en tête, suivie d'une ligne vide) donne le titre.
- `# Nom de l'acte` commence un acte.
- Une ligne d'en-tête de scène commence une scène : `INT.`, `EXT.`, `EST.` ou `I/E`, ou toute ligne commençant par un `.` (`.LE RÊVE`).
- Les paragraphes d'une scène (séparés par une ligne vide) forment **un seul beat** par défaut, gardé tel quel. Avec l'option « Importer un beat par paragraphe » de l'onglet Fichier, **chaque paragraphe devient un beat** : un nom de personnage et sa réplique, écrits sans ligne vide entre eux, en forment alors un.
- Les notes `/* … */` et les sauts de page `===` sont ignorés.

Attention : en Fountain, une ligne qui *commence* par `@` ou `!` force un personnage ou une action, alors que Scenar y lit une marque d'élément. Place donc les marques dans la phrase, jamais en début de ligne.

Exemple :

```fountain
Title: Le Phare

# Acte I

EXT. QUAI - NUIT

Léa descend du bateau. Une femme l'attend, Anne, la voisine.

Anne lui tend un @objet:trousseau(clés).

# Acte II

INT. PHARE - NUIT

Léa ouvre la porte avec le !trousseau. Anne la regarde partir.

ANNE
Fais attention, là-haut.
```

Seul le trousseau, montré puis réutilisé, porte des marques.

Rends le scénario dans un fichier `.fountain` (ou un bloc de code si tu ne peux pas créer de fichier). L'utilisateur l'importe dans Scenar avec **Fichier → Importer**.

## Écrire avec l'utilisateur dans le scénario partagé

`scenar` désigne ici `sh <skill>/scripts/scenar`. La commande est livrée avec le skill (macOS Apple Silicon et Linux x86_64), il n'y a rien à installer. Elle marche avec scenar.cheapmo.ch et avec le Scenar local de `start.sh`. Si `scenar pull` répond que le serveur a refusé (404) sur un lien d'un autre serveur, c'est qu'il n'a pas la route `/api/stories/{id}/doc` : écris un `.fountain` et dis à l'utilisateur de l'importer. N'essaie jamais d'installer autre chose.

```bash
scenar pull <lien> histoire.json    # récupère le scénario dans un fichier
# … modifie histoire.json …
scenar push <lien> histoire.json    # envoie tes modifications, puis récupère la version fusionnée
```

Après chaque `push`, dis à l'utilisateur en une ligne ce que tu as changé : il le voit déjà apparaître dans sa page.

Le JSON contient `title`, puis `acts` → `children` (les scènes) → `children` (les beats). Chaque bloc a un `id`, un `title` (pour un acte ou une scène) et un `text` (pour un beat). Pour modifier ce fichier :

- Change `text` ou `title`. Tu peux aussi ajouter, retirer ou déplacer des blocs dans les listes.
- Un nouveau bloc reçoit un `id` neuf, tiré au hasard entre 1 et 2⁵³, différent de tous les autres. Une nouvelle scène contient au moins un beat, et un nouvel acte au moins une scène.
- Ne touche pas à `format`, ni à `reviews`. `reviews` contient les commentaires des relecteurs : lis-les, ils disent souvent ce qu'il faut changer. Un commentaire qui a un champ `suggest` est une réécriture proposée du passage : c'est à l'utilisateur de l'accepter ou de la refuser dans la page.
- `archived: true` met un bloc de côté sans le supprimer.

`push` n'envoie que ce que tu as changé depuis ton `pull`, et le serveur le fusionne avec ce que les autres ont écrit entre-temps. Personne ne perd son texte. Fais quand même des `pull` / `push` rapprochés, et refais un `pull` avant de reprendre un fichier ancien.
