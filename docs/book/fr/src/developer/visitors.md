# Les visiteurs de l'arbre

Le crate `thkit-visit` parcourt les projets d'un dépôt, modifie leurs fichiers et compare les
sorties de Therion avant et après. La spécification est `docs/specs/spec-visiteurs.md` (règles
`V-nn`) ; ADR-0003 explique pourquoi ce code vit hors du parseur.

## Les modules

| Module | Rôle | Règles |
|---|---|---|
| `corpus` | projets chargés ensemble, liste des fichiers, inclusions résolues, contextes ; chargement borné à la racine | V-01, V-02 |
| `visit` | trait `Visitor`, parcours par fichier et par arbre des `survey` | V-03 à V-05 |
| `edit` | modifications, lot, recouvrements, mode à blanc, écriture | V-06 à V-13 |
| `references` | chemins que le corpus nomme, avec leur ligne et leur cible | V-28 |
| `relocate` | déplacer ou renommer un fichier, une image ou un croquis | V-14 à V-17 |
| `rename` | renommer un `survey` | V-18 à V-20 |
| `comparator` | Therion avant et après un lot | V-21 à V-24 |
| `inventory`, `check` | les deux visiteurs d'exemple de `thkit inspect` | V-25 à V-27 |

Le corpus ne garde aucun arbre. Un parcours analyse chaque fichier quand il le visite, puis le
libère. Sur `chantier-bd-topo` (14 832 fichiers, 434 Mo), garder les arbres coûtait 6,4 Go ;
sans eux, `thkit inspect` utilise 1,6 Go.

## Écrire un visiteur

Un visiteur implémente le trait `Visitor`. Chaque méthode a un corps vide par défaut : écrire
seulement celles qui servent.

1. Choisir le parcours : `walk_files` (fichier par fichier, dans l'ordre de première lecture) ou
   `walk_surveys` (arbre des `survey` de chaque projet).
2. Lire le contexte d'un nœud dans `Context` : le fichier, les blocs qui le contiennent et les
   `survey` qui le contiennent, du plus lointain au plus proche.
3. Lire le rôle des arguments dans `Command::typed` et `Command::options`, pas dans le texte
   brut : la règle P-13 du parseur fixe ces rôles.
4. Pour modifier un fichier, ajouter des modifications à un `Batch` : `replace_arg` remplace un
   argument et met les guillemets que Therion attend. Ne jamais écrire pendant le parcours.
5. Appeler `Batch::plan`, puis `Plan::report` pour le mode à blanc, ou `Plan::write`.

```rust
use thkit_parser::tree::{Command, Typed};
use thkit_visit::{Context, Corpus, Visitor, walk_files};

/// Counts the `equate` commands of each file.
#[derive(Default)]
struct Equates(usize);

impl Visitor for Equates {
    fn command(&mut self, command: &Command, _: &Context<'_>) {
        if matches!(command.typed, Typed::Equate { .. }) {
            self.0 += 1;
        }
    }
}

fn count(corpus: &Corpus) -> Result<usize, thkit_visit::CorpusError> {
    let mut equates = Equates::default();
    walk_files(corpus, &mut equates)?;
    Ok(equates.0)
}
```

La rustdoc du crate porte le même exemple : les doctests le compilent.

Les commandes d'ouverture et de fermeture d'un bloc passent aussi par `command`, avec le contexte
hors du bloc. Une exception : Therion lit les options de `survey` dans le `survey` lui-même.

## Les modifications

Une modification remplace une plage d'octets d'un fichier. Le parseur donne la plage de chaque
commande et de chaque argument (`Command::name_span`, `Arg::span`), sauf quand une jonction de
lignes les coupe : la modification est alors refusée. Le texte nouveau s'encode avec l'encodage
de sa ligne. Deux modifications qui se recouvrent font refuser tout le lot, avec un message qui
cite les deux.

## Les références

`references` liste chaque chemin que les fichiers du corpus nomment : inclusions, images et
croquis. Un éditeur s'en sert pour montrer les lignes qui nomment un fichier, et les chemins qui ne
mènent nulle part.

1. Charger le corpus avec `Corpus::from_repository_within` : il ne lit aucun fichier hors du
   dépôt.
2. Pour trouver les lignes qui nomment un fichier, garder les références qui ont cette `target`.
3. Pour trouver les chemins sans fichier, garder les références dont `present` est faux.
4. Pour montrer les lignes corrigées avant un déplacement, appeler `move_file`, puis
   `Batch::plan`. Rien n'est écrit.

```rust
use std::path::Path;
use thkit_visit::{Corpus, Plan, Reference, TransformError, move_file, references};

/// The lines that name `file`, an absolute path, and the paths without a file.
fn usages(corpus: &Corpus, file: &Path) -> Result<[Vec<Reference>; 2], thkit_visit::CorpusError> {
    let all = references(corpus)?;
    let naming = all
        .iter()
        .filter(|one| one.target == file)
        .cloned()
        .collect();
    let absent = all.into_iter().filter(|one| !one.present).collect();
    Ok([naming, absent])
}

/// The lines that a move would rewrite: `PlannedFile::lines` of each file of the plan.
fn preview(corpus: &Corpus, from: &Path, to: &Path) -> Result<Plan, TransformError> {
    Ok(move_file(corpus, from, to)?.plan(corpus)?)
}
```

La ligne et le texte d'une `Reference` sont ceux de la `ChangedLine` du plan : les deux listes se
joignent par le fichier et la ligne. Le plan contient aussi les lignes du fichier déplacé dont les
propres chemins changent. Un serveur qui écrit lui-même les fichiers prend `PlannedFile::bytes`.

## Les essais locaux du comparateur

Les tests de `crates/thkit-visit/tests/therion.rs` lancent Therion : ils sont ignorés par
défaut. Pour les lancer :

1. Construire l'image : `just image`. Elle porte Therion 6.4.1 sous l'étiquette `thkit:local`.
2. Télécharger les exemples de Therion : `just samples`.
3. Lancer les tests sur les exemples (première commande ci-dessous).
4. Pour les essais sur les clones SCASSE, donner le dossier des clones dans `THKIT_SCASSE`
   (deuxième commande).

```sh
cargo nextest run -p thkit-visit --run-ignored only -E 'test(/keeps/)'
THKIT_SCASSE=~/src/archive.cds74.org/SCASSE cargo nextest run -p thkit-visit --run-ignored only
```

`THKIT_THERION` choisit un autre Therion : `docker:<image>` ou le chemin d'un programme.

| Essai | Lot | Visées | Verdict |
|---|---|---|---|
| exemple `basics` | déplacer `rabbit.th2` de deux niveaux | 15 | `identical` |
| exemple `basics` | renommer `rabbit` | 15 | `same centreline` |
| sous-dine, FLT19 | déplacer un `.th` et un `.th2` | 1 584 | `identical` |
| sous-dine, FLT19 | renommer `topo19800629.FLT19` | 1 584 | `same centreline` |
| bertrand, Tanne à Paccot | déplacer un `.th` vers un dossier avec espace | 2 922 | `identical` |
| bertrand, Tanne à Paccot | renommer `artisanat.paccot` | 2 922 | `same centreline` |

Un renommage donne `same centreline` : le modèle `.lox`, le SVG, le XHTML et la liste des
`survey` portent les noms. Les PDF et le KML ne changent pas.
