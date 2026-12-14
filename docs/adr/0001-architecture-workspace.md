# ADR-0001 — Architecture en workspace Cargo multi-crates

- **Statut** : accepté
- **Date** : 2026-12-14
- **Ticket** : #1 (lot B1 de CDS74/ngkarst#709)

## Contexte

thkit réunit trois livrables dans un seul dépôt : un parseur de projets Therion, des visiteurs de
son arbre, et un outil de CI qui compile les sorties Therion d'un dépôt de topographies et les
publie sur ngkarst. Le parseur sert l'outil, mais il sert aussi d'autres programmes : un outil de
réorganisation de projet (#6), un éditeur, un contrôle de style. L'outil, lui, dépend d'un client
HTTP et d'un client de forge que le parseur n'a pas à tirer.

Le projet `magicsaleve/terraintool` pose déjà ce découpage : un workspace Cargo `crates/*`, une
bibliothèque par domaine, un binaire clap, un crate de support de test non publié et un crate
`xtask` pour les tâches du dépôt.

## Décision

Un workspace Cargo (`resolver = "3"`, édition 2024), membres `crates/*` :

| Crate | Rôle | Publié |
|---|---|---|
| `thkit-parser` | Parseur sans perte, arbre syntaxique, visiteurs | oui |
| `thkit-cli` | Binaire `thkit` : compilation, publication sur ngkarst, contrôle d'une PR | oui |
| `thkit-testkit` | Support de test : chemins du dépôt, projets Therion des tests | non |
| `xtask` | Tâches du dépôt, par `cargo xtask` | non |

Les visiteurs (#6) vivent dans `thkit-parser` tant qu'ils ne tirent aucune dépendance que le
parseur n'a pas. ADR-0003 remplace cette phrase : les visiteurs vivent dans `thkit-visit`. Le
client de ngkarst et le client de forge (#2) vivent dans `thkit-cli`.

Règles communes, dans le `Cargo.toml` racine : versions des dépendances dans
`[workspace.dependencies]`, lints dans `[workspace.lints]` (`unsafe_code` interdit, clippy
`pedantic`, pas de `unwrap`, `expect` ni `panic!` hors tests), version et licence dans
`[workspace.package]`. La toolchain est figée par `rust-toolchain.toml`.

## Conséquences

- Un programme tiers dépend de `thkit-parser` sans tirer de client HTTP.
- Une seule version pour tout le workspace : une étiquette `vX.Y.Z` vaut pour la bibliothèque, le
  binaire et l'image Docker.
- Alternative écartée : un seul crate avec un binaire. Plus simple au départ, il lie le parseur
  aux dépendances réseau de l'outil.
- Alternative écartée : un dépôt par livrable. Le parseur et l'outil changent ensemble pendant les
  tickets #2 à #6 : deux dépôts demanderaient deux PR et deux versions à chaque changement.
