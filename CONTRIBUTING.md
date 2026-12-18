# Contribuer à thkit

<!-- ANCHOR: flux -->
## Flux de travail

1. Chaque modification part d'un **ticket** de la forge `archive.cds74.org` (Gitea).
2. Créer une branche depuis `main`, nommée `tristan/<type>/<nom>`, `<nom>` faisant seize
   caractères au plus (par exemple `tristan/feat/parser-survey`). `<type>` n'a que trois valeurs,
   distinctes du type du commit :

   | `<type>` | Pour |
   |---|---|
   | `feat` | une fonction nouvelle |
   | `fix` | la correction d'un défaut |
   | `enh` | tout le reste : documentation, tests, CI, outillage, refactorisation |
3. Ouvrir une **pull request** qui référence le ticket (`Closes #2`), assignée à son auteur, avec
   le compte **`claude` comme relecteur dès la création** :

   ```sh
   tea pr create --base main --head <branche> --title "<titre>" --description "<description>"
   tea pr edit <N> --add-reviewers claude
   ```

   La demande de revue lance le workflow `claude-review.yaml` : le compte `claude` relit la PR et
   publie ses constats sur les lignes du diff, puis approuve ou demande des modifications.
4. Traiter **chaque constat** de la revue : le corriger (commit, réponse dans le fil) ou le
   refuser avec une justification vérifiée, écrite dans le fil. Après tout nouveau push,
   redemander la revue (`tea pr edit <N> --add-reviewers claude`).
5. Fusionner quand deux conditions sont réunies : CI verte sur le commit de tête, approbation de
   `claude` sur ce commit. La fusion se fait par **squash** : l'historique de `main` reste
   linéaire, un commit par PR, dont le message est le titre de la PR. La branche est supprimée
   après la fusion.

`main` est protégée. Personne n'y pousse directement. La fusion exige les jobs de la CI au vert et
une approbation de `claude` ; un nouveau push retire l'approbation. Le dépôt n'offre que la fusion
par squash. Des modèles de ticket et de PR sont proposés par Gitea (`.gitea/`).

Chaque PR tient à jour, dans la même branche : la documentation publique (rustdoc, livre), le
plan de développement (`docs/plan/plan-developpement.md`) et les ADR touchés.

### Tickets traités par un agent

Un ticket labellisé `claude` est pris par un agent, qui le mène jusqu'à la fusion avec les skills
`forge` (`/forge:plan`, `/forge:issue`, `/forge:unstack`). Le label `claude` se pose sur un
ticket qu'un agent peut finir seul. Un ticket qui demande une décision ou une action du
développeur (jeton, compte à créer) ne reçoit pas le label.

## Messages de commit

Format [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/), **en anglais**,
utilisé pour générer le journal des modifications :

```
<type>(<scope>): <imperative summary>

<optional body: the why rather than the how>

Closes #<n>
```

- Types : `feat`, `fix`, `docs`, `test`, `refactor`, `perf`, `build`, `ci`, `chore`.
- Portées : `parser`, `visit`, `ngkarst`, `forge`, `cli`, `testkit`, `xtask`, `ci`, `docker`,
  `docs`.
- Exemple : `feat(parser): lossless reader of survey blocks`.
- Le titre de la PR suit le même format : il devient le message du commit sur `main`.
- Aucune mention d'un outil d'IA, aucune ligne `Co-Authored-By` de ce type.

## Langue

- **Anglais** : identifiants, commentaires et rustdoc, commentaires des fichiers de configuration
  et de CI, aide et messages de la ligne de commande, messages de commit et titres de PR.
- **Français** : spécifications, plan, ADR, tickets et descriptions de PR.
- **Les deux** : le livre, guide utilisateur et guide développeur. Les sources sont dans
  `docs/book/en/src` et `docs/book/fr/src`, avec les mêmes fichiers.

Une PR qui change une page du livre change ses deux versions. `tools/book-parity.py` compare les
deux arbres : mêmes fichiers, même sommaire, même suite de titres et de blocs de code dans chaque
page. `just docs` et la CI le lancent. Les pages « Flux de travail » et « Qualité » du livre
français incluent des sections de ce fichier ; leur version anglaise est une traduction, à tenir
à jour avec lui.

`typos` vérifie l'orthographe anglaise du code et des commentaires ; le Markdown en est exclu.

## Journal des modifications

`CHANGELOG.md` est produit par [git-cliff](https://git-cliff.org) (`cliff.toml`) à partir des
titres des commits de `main`, donc des titres des PR. On ne l'édite pas à la main : on le
régénère à chaque version (`git-cliff --tag vX.Y.Z --output CHANGELOG.md`).
<!-- ANCHOR_END: flux -->

<!-- ANCHOR: qualite -->
## Qualité

La toolchain est figée par `rust-toolchain.toml` : `rustup` installe automatiquement la bonne
version. Les commandes courantes passent par [`just`](https://just.systems)
(`cargo install --locked just`) :

```sh
just tools   # installe cargo-deny, cargo-machete, typos, nextest, llvm-cov, mdbook, git-cliff
just hooks   # active le hook pre-commit versionné (.githooks/pre-commit)
just check   # tout ce que vérifie la CI : format, clippy, hygiène, Markdown, docs, tests
just         # liste des autres recettes (fmt, test, cov, book, image…)
```

`just check` lance les mêmes contrôles que la CI : une PR dont `just check` passe sur un clone
neuf a une CI verte, à l'image Docker près (`just image`).

Le hook pre-commit vérifie le formatage, l'orthographe des identifiants, clippy et la largeur du
Markdown indexé. Le contourner (`git commit --no-verify`) reste exceptionnel : la CI fait les
mêmes contrôles.

Les lints communs sont définis dans `[workspace.lints]` (`Cargo.toml`) : `unsafe_code` interdit,
clippy `pedantic`, et pas de `unwrap`/`expect`/`panic` hors des tests. Un `#[allow(...)]` local
doit être justifié par un commentaire ou par son attribut `reason`.

Les erreurs des bibliothèques sont typées avec `thiserror`. Les versions des dépendances sont
déclarées une seule fois, dans `[workspace.dependencies]`.

### Mise en forme du Markdown

La prose de tous les fichiers Markdown du dépôt est coupée à **100 colonnes**, sauf
`CHANGELOG.md`, généré. Dépassent seuls les blocs de code, les tableaux, l'en-tête YAML d'un
fichier, les définitions de liens, et un span de code ou une URL insécable qui finit la ligne et
qu'un renvoi à la ligne ne ferait pas tenir : il ouvre la ligne, après une éventuelle marque de
liste (puce ou numéro) ou de citation, ou dépasse encore seul. Retoucher une phrase, c'est
recouper tout le paragraphe qui la contient. `tools/md-width.py` liste les lignes trop longues ;
`just md-width` le lance, avec son auto-test (`--self-test`), comme le job `lint` de la CI.
<!-- ANCHOR_END: qualite -->
