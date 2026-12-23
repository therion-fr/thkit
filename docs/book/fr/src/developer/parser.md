# Le parseur Therion

Le crate `thkit-parser` lit un projet Therion sans perte. La spécification est
`docs/specs/spec-parseur.md` (règles `P-nn`) ; les règles de lecture d'un projet sont celles de
`docs/specs/spec-outil-socle.md` (règles `S-nn`).

## Les modules

| Module | Rôle | Règles |
|---|---|---|
| `lex` | jetons d'un fichier, qui le rendent à l'octet près | P-01, P-02 |
| `lines` | lignes physiques et logiques, avec leurs octets | S-01, S-02, P-06 |
| `text` | décodage, commande et arguments d'une ligne, classes et plages des jetons, comme Therion | S-03 à S-05 |
| `tree` | arbre d'un fichier : lignes, commandes, blocs, positions, octets, encodages, diagnostics | P-05 à P-19 |
| `typed` | rôle des arguments d'une commande typée et des options typées | P-12 à P-15 |
| `occurrences` | occurrences des noms et des chemins d'un fichier | P-21 |
| `project` | chargement d'un projet : fichiers, inclusions résolues, contextes, exports, `survey`, occurrences ; lecture bornée à une racine | S-06 à S-18, P-20 à P-26 |
| `repository` | projets d'un dépôt et graphe inverse des fichiers vers les projets ; balayage borné à sa racine | S-16 à S-18, P-26 |

L'arbre garde les octets de chaque ligne : `SourceFile::write` rend le fichier inchangé. Le texte
d'une ligne, ses arguments et ses positions suivent la lecture de Therion.

Les visiteurs (`thkit-visit`) réécrivent un fichier à l'octet près. Pour cela, l'arbre donne aussi
ces informations (P-17) :

- `Arg::span` et `Command::name_span` : les octets d'un argument ou d'un nom de commande dans le
  fichier, sauf quand une jonction de lignes les coupe ;
- `Line::encoding` et `Line::encoding_name` : l'encodage de la ligne et son nom Therion.

`load_project_cached` rend les inclusions résolues (`Link`) et le contexte de chaque fichier de
données (`FileContext`), avec ou sans les arbres (P-25).

Un serveur lit les dépôts de ses utilisateurs : un chemin d'un projet ne doit pas mener hors de son
dépôt. Trois fonctions bornent la lecture à une racine (P-26) : `read_project_within` pour un
projet, `scan_repository_within` pour un dépôt, `load_project_cached_within` pour les inclusions.

## Ajouter une commande typée

Une commande typée donne le rôle des arguments qui nomment un objet ou un fichier.

1. Lire la syntaxe de la commande dans le *Therion Book* 6.4.1 et dans les sources de Therion
   (`thbook/ch02.tex`, `thbook/ch03.tex`, `src/therion-core/`).
2. Ajouter une variante à `Typed` (`tree.rs`). Elle porte l'indice de chaque argument utile dans
   `Command::args`, pas une copie du texte.
3. Ajouter la règle dans `type_command` (`typed.rs`). La règle vérifie le contexte : genre du
   fichier et blocs qui contiennent la commande.
4. Donner le genre des occurrences de la commande dans `command_occurrences`
   (`occurrences.rs`).
5. Ajouter un cas au test `types_the_commands_that_name_objects_and_files` (`tree.rs`).
6. Ajouter la commande au tableau de la règle P-13 de la spécification.
7. Lancer `just samples`, puis la campagne locale sur les dépôts de topographies.

Une option typée (`-sketch`, `-entrance`, `-survey`) suit le même chemin avec `TypedOption` et
`type_options`.

## Les campagnes

`cargo xtask parse-check <dépôt>` lit chaque fichier des projets du dépôt, avec le genre que lui
donne son rôle (configuration ou données). La tâche réécrit chaque arbre et compare les octets.
Elle vérifie aussi que les octets de chaque argument redonnent son texte
(`SourceFile::span_mismatches`). Elle liste chaque diagnostic ; avec `--strict`, un diagnostic
d'erreur la fait échouer.

```sh
just samples                                                   # exemples de Therion, comme la CI
cargo xtask parse-check ~/src/archive.cds74.org/SCASSE/sous-dine
```

Si un fichier change à la réécriture, corriger le parseur avant toute autre chose : la garantie
P-19 ne souffre aucune exception. Si un diagnostic d'erreur apparaît, vérifier d'abord le fichier
avec Therion 6.4.1 : le diagnostic peut signaler une vraie erreur de données.
