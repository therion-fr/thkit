# thkit — consignes pour Claude Code

Boîte à outils Therion pour les dépôts de topographies : un parseur de projets Therion sans perte,
des visiteurs de son arbre, et un outil de CI. L'outil compile les sorties Therion d'un dépôt de
topographies et les publie sur ngkarst par son API REST. Lot B1 du ticket chapeau CDS74/ngkarst#709.

`CONTRIBUTING.md` fait foi pour le flux de travail, les commits et la qualité.

Langue : **anglais** pour le code, les commentaires, la ligne de commande, les commits et les
titres de PR ; **français** pour les spécifications, le plan, les ADR, les tickets et les
descriptions de PR. Le livre (`docs/book`) existe dans les **deux langues** : `en/` et `fr/`, mêmes
fichiers, même structure. Changer une page, c'est changer ses deux versions dans la même PR ;
`tools/book-parity.py` vérifie la structure.

## Interdits

- Pas de `unwrap`/`expect`/`panic!` hors tests ; pas d'`unsafe`.
- Aucune mention d'un outil d'IA dans les commits, les PR ou les commentaires de la forge.
- Jamais de push direct sur `main` : la branche est protégée.
- Jamais de secret dans le dépôt : les identifiants du registre sont des secrets d'Actions du dépôt
  (`REGISTRY_USER`, `REGISTRY_TOKEN`), posés par `forge.yml` de CDS74/cds74-ansible.

## Architecture

| Crate | Rôle |
|---|---|
| `thkit-parser` | Parseur de projets Therion sans perte (`thconfig`, fichiers inclus), arbre syntaxique |
| `thkit-visit` | Visiteurs de l'arbre : parcours, modifications, déplacement de fichier, renommage de `survey`, comparateur Therion |
| `thkit-ngkarst` | Client de l'API REST de ngkarst : cavités, entrées, dossiers, erreurs typées, reprise bornée |
| `thkit-forge` | Client de forge derrière des traits : issues, branches, pull requests (implémentation Gitea) ; issue de suivi |
| `thkit-cli` | Binaire `thkit` (clap) : liens `thconfig`-cavité, compilation Therion, publication sur ngkarst, contrôle d'une PR |
| `thkit-testkit` | Support de test non publié : chemins du dépôt, projets Therion des tests |
| `xtask` | Tâches du dépôt (`cargo xtask`) : version de Therion, étiquette de version, tests d'intégration locaux |

Conventions : erreurs typées `thiserror` dans les bibliothèques ; dépendances déclarées dans
`[workspace.dependencies]` ; lints dans `[workspace.lints]` ; rustdoc de tout élément public ; un
`#[allow]` local est justifié.

L'image Docker `archive.cds74.org/cds74/thkit` (`Dockerfile` à la racine) porte Therion 6.4.1,
MetaPost, pdfTeX, Node.js, `git`, `git-lfs` et le binaire `thkit`. La version de Therion est celle
de `thkit_parser::THERION_VERSION` : `cargo xtask therion-version` le vérifie.

## Mise en forme du Markdown

Une remarque de forme coûte un tour de revue entier : la régler avant le commit. La règle est dans
`CONTRIBUTING.md` (« Mise en forme du Markdown ») :

- Tous les `*.md` du dépôt (ce `CLAUDE.md`, `README.md`, `CONTRIBUTING.md`, `docs/**/*.md`, les
  gabarits de `.gitea/`) : prose coupée à **100 colonnes**, coupures naturelles. Seuls les blocs
  de code, les tableaux, l'en-tête YAML, les définitions de liens et un span de code ou une URL
  insécable en fin de ligne dépassent.
- Hors règle, car généré : `CHANGELOG.md` (git-cliff).
- Retoucher une phrase, c'est **recouper tout le paragraphe** qui la contient.

Contrôle avant chaque commit qui touche un `*.md` : `tools/md-width.py` ne doit rien afficher.

## Commandes

```sh
just check        # tout ce que vérifie la CI (fmt, clippy, deny, machete, typos, Markdown, docs, tests)
just test         # nextest + doctests ; `just test -p thkit-parser` pour un crate
just fmt | just cov | just docs
just image        # construit l'image Docker et la contrôle (tools/image-check.sh)
```

## Documents à lire selon la tâche

| Tâche | Document |
|---|---|
| Savoir où en est le projet, quel ticket vient ensuite | `docs/plan/plan-developpement.md` |
| Toucher à l'architecture | `docs/adr/`, `docs/book/fr/src/developer/architecture.md` |
| CI, image Docker, runner | `docs/book/fr/src/developer/ci.md` |
| Changer le parseur | `docs/specs/spec-parseur.md`, `docs/book/fr/src/developer/parser.md` |
| Écrire un visiteur, changer une transformation | `docs/specs/spec-visiteurs.md`, `docs/book/fr/src/developer/visitors.md` |
| Changer le lecteur ou l'issue de suivi | `docs/book/fr/src/developer/integration.md` |
| Changer les liens `thconfig`-cavité (`link-init`, `link-update`) | `docs/specs/spec-liens.md`, `docs/book/fr/src/user/links.md` |
| Utiliser l'image dans la CI d'un dépôt de topographies | `docs/book/fr/src/user/ci.md` |

## Vérifier avant d'écrire

| Affirmation | Vérification |
|---|---|
| « Therion accepte ce fichier » | le compiler avec `therion` 6.4.1 (image du dépôt) |
| « Les deux sorties sont identiques » | `cmp`, jamais une relecture à l'œil |
| « L'API de ngkarst répond X » | le code de CDS74/ngkarst ou une requête réelle, pas la mémoire |

## Flux Gitea

Ticket (#n) → branche `tristan/<type>/<nom>` (`feat` : fonction nouvelle ; `fix` : correction ;
`enh` : tout le reste, documentation, tests, CI et outillage compris ; nom de seize caractères au
plus) → PR `Closes #n`, **titre en Conventional Commits anglais** (`feat(parser): …`),
description en français. Portées : `parser`, `visit`, `ngkarst`, `forge`, `cli`, `testkit`,
`xtask`, `ci`, `docker`, `docs`. `tea` est configuré.

Ces règles priment sur les skills `forge` :

- **Relecteur** : le compte `claude`, ajouté dès la création de la PR
  (`tea pr edit <N> --add-reviewers claude` : `tea pr create` n'a pas d'option de relecteur).
  La demande lance `.gitea/workflows/claude-review.yaml`. Vérifier après coup que `claude` figure
  parmi les relecteurs. Après tout push, redemander la revue.
- **Revue** : chaque constat est corrigé ou refusé avec une justification vérifiée, dans son fil.
- **Fusion par squash**, quand la CI est verte sur le commit de tête et que `claude` a approuvé
  ce commit. La protection de `main` exige les deux. La fusion automatique ne s'arme qu'après
  l'approbation. Commande :
  `tea api -X POST repos/CDS74/thkit/pulls/<N>/merge -d '{"Do":"squash","delete_branch_after_merge":true}'`.
- Après la fusion, suivre la CI de `main`.

Un push sur `main` publie l'image Docker sous l'étiquette `main`, une étiquette de version
`vX.Y.Z` la publie sous `X.Y.Z` et `latest` (`.gitea/workflows/image.yaml`) : voir
`docs/book/fr/src/developer/ci.md`.
