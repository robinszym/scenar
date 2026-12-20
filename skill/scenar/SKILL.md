---
name: scenar
description: Lance Scenar, l'éditeur de scénario collaboratif qui vérifie les setups et payoffs comme un compilateur, et écrit le scénario avec l'utilisateur, en direct dans le même document. À utiliser dès qu'on parle de Scenar, qu'on veut écrire, relire ou réécrire un scénario, une scène ou un beat à plusieurs, ouvrir ou importer un .fountain, vérifier que chaque élément déclaré (@nom) est payé (!nom), ou travailler sur un lien partagé Scenar.
---

# Scenar

Scenar est un éditeur de scénario. Un scénario y est un arbre : des **actes**, qui contiennent des **scènes**, qui contiennent des **beats** (un paragraphe d'action ou de dialogue). Scenar suit les **éléments** du récit (un objet, un personnage, une info) d'un beat à l'autre et signale ceux qui sont mal préparés ou jamais payés.

## D'abord : lancer Scenar et l'ouvrir

Si tu as un terminal (Claude Code, Codex…), commence toujours par là, avant d'écrire quoi que ce soit. `<skill>` est le dossier de ce fichier.

1. Lance `sh <skill>/scripts/start.sh`. Le script démarre Scenar s'il ne tourne pas déjà (le site et le serveur des scénarios partagés, dans un seul processus), puis affiche son adresse, par défaut `http://localhost:8093`. Les scénarios sont gardés dans `~/.scenar/stories`.
2. Choisis le scénario sur lequel vous allez écrire ensemble :
   - L'utilisateur donne un lien partagé (`http://…/` suivi de 16 lettres et chiffres) : prends celui-là.
   - Il donne un fichier `.fountain` ou `.json` : `sh <skill>/scripts/scenar new <adresse> <fichier>`.
   - Sinon : `sh <skill>/scripts/scenar new <adresse>`, qui crée un scénario vide.
   `new` affiche le lien du nouveau scénario.
3. Ouvre ce lien pour l'utilisateur :
   - Dans l'app Claude (desktop), ouvre-le dans le navigateur intégré.
   - Sinon, lance `open <lien>` sur macOS, ou `xdg-open <lien>` sur Linux.
   Donne-lui aussi le lien en clair.
4. Écris dans ce scénario avec `scenar pull` / `push` (voir plus bas), pendant que l'utilisateur écrit dans la page. Chacun voit les modifications de l'autre en direct.

Sans terminal (claude.ai, ChatGPT…), tu ne peux rien lancer. Écris alors le scénario en `.fountain` (voir plus bas), et l'utilisateur l'importe dans Scenar.

## La syntaxe des éléments

Dans le texte d'un beat :

- `@pistolet` **déclare** l'élément : c'est son setup. On peut lui donner des alias : `@pistolet(flingue, arme)`.
- `!pistolet` le **paie** : c'est son payoff, sous son nom ou un alias (`!flingue`).
- Toute autre apparition du nom ou d'un alias, en mot entier, est une **mention**. La casse ne compte pas, les accents si.
- Un nom est fait de lettres et de chiffres, avec des mots reliés par `-` ou `_` : `@boîte-noire`. Les pluriels ne sont pas devinés : un pluriel est un alias (`@poing(poings)`).

Scenar lit les beats dans l'ordre du récit et signale quatre fautes :

1. **utilisé avant d'être déclaré** : un payoff ou une mention arrive avant le premier `@`.
2. **payé sans avoir été déclaré** : un `!nom` n'a de `@nom` nulle part.
3. **déclaré deux fois** : un deuxième `@nom` après le premier.
4. **déclaré mais jamais payé** : un `@nom` qu'aucun `!nom` ne suit.

Quand tu écris ou relis, vérifie ces quatre règles toi-même et liste les fautes trouvées, avec le beat concerné. Ne marque que ce qui compte pour l'intrigue : un élément déclaré est une promesse faite au spectateur, et il doit être tenu.

## Écrire un fichier à importer (.fountain)

Scenar importe le format Fountain (fountain.io), qu'il lit ainsi :

- La page de titre (`Title: …` en tête, suivie d'une ligne vide) donne le titre.
- `# Nom de l'acte` commence un acte.
- Une ligne d'en-tête de scène commence une scène : `INT.`, `EXT.`, `EST.` ou `I/E`, ou toute ligne commençant par un `.` (`.LE RÊVE`).
- Les paragraphes d'une scène (séparés par une ligne vide) forment **un seul beat** par défaut, gardé tel quel. Avec l'option « Importer un beat par paragraphe » de l'onglet Fichier, **chaque paragraphe devient un beat** : un nom de personnage et sa réplique, écrits sans ligne vide entre eux, en forment alors un.
- Les notes `/* … */` et les sauts de page `===` sont ignorés.

Attention : en Fountain, une ligne qui *commence* par `@` ou `!` force un personnage ou une action. Pour Scenar, ces signes déclarent ou paient un élément. Ne commence donc pas une ligne par `@` ou `!` sauf si tu veux vraiment déclarer ou payer, et place les éléments dans la phrase : « Elle sort un @sifflet doré ».

Exemple :

```fountain
Title: Le Phare

# Acte I

EXT. QUAI - NUIT

Léa descend du bateau. Une femme l'attend : @Anne(la voisine).

Anne lui tend un @trousseau(clés).

# Acte II

INT. PHARE - NUIT

Léa ouvre la porte avec le !trousseau. Anne la regarde partir.

ANNE
Fais attention, là-haut.
```

Ici `Anne` est déclarée mais jamais payée : signale-le, ou ajoute un beat qui la paie.

Rends le scénario dans un fichier `.fountain` (ou un bloc de code si tu ne peux pas créer de fichier). L'utilisateur l'importe dans Scenar avec **Fichier → Importer**.

## Écrire avec l'utilisateur dans le scénario partagé

`scenar` désigne ici `sh <skill>/scripts/scenar`. La commande est livrée avec le skill, il n'y a rien à installer. Elle ne marche qu'avec un serveur Scenar qui offre la route `/api/stories/{id}/doc`, comme celui que lance `start.sh`. Si `scenar pull` répond que le serveur a refusé (404) sur un lien d'un autre serveur, c'est qu'il n'a pas cette route ; si `start.sh` dit qu'il n'a pas de binaire pour cette machine, tu ne peux rien lancer. Dans les deux cas, ne cherche pas à installer autre chose : écris un `.fountain` et dis à l'utilisateur de l'importer.

```bash
scenar pull <lien> histoire.json    # récupère le scénario dans un fichier
# … modifie histoire.json …
scenar push <lien> histoire.json    # envoie tes modifications, puis récupère la version fusionnée
```

Après chaque `push`, dis à l'utilisateur en une ligne ce que tu as changé : il le voit déjà apparaître dans sa page.

Le JSON contient `title`, puis `acts` → `children` (les scènes) → `children` (les beats). Chaque bloc a un `id`, un `title` (pour un acte ou une scène) et un `text` (pour un beat). Pour modifier ce fichier :

- Change `text` ou `title`. Tu peux aussi ajouter, retirer ou déplacer des blocs dans les listes.
- Un nouveau bloc reçoit un `id` neuf, tiré au hasard entre 1 et 2⁵³, différent de tous les autres. Une nouvelle scène contient au moins un beat, et un nouvel acte au moins une scène.
- Ne touche pas à `format`, ni à `reviews`. `reviews` contient les commentaires des relecteurs : lis-les, ils disent souvent ce qu'il faut changer.
- `archived: true` met un bloc de côté sans le supprimer.

`push` n'envoie que ce que tu as changé depuis ton `pull`, et le serveur le fusionne avec ce que les autres ont écrit entre-temps. Personne ne perd son texte. Fais quand même des `pull` / `push` rapprochés, et refais un `pull` avant de reprendre un fichier ancien.
