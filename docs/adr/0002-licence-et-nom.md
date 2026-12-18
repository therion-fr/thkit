# ADR-0002 — Licence et nom du projet

- **Statut** : accepté
- **Date** : 2026-12-14
- **Ticket** : #1, décision du ticket chapeau CDS74/ngkarst#709

## Contexte

Le ticket chapeau CDS74/ngkarst#709 fixe l'outil : « Rust, dépôt `CDS74/thkit`, licence
`AGPL-3.0-only` ». L'outil parle à ngkarst, un service web du CDS74. Un parseur Therion peut aussi
servir un service en ligne : un éditeur ou un contrôle de topographies hébergé.

Therion est distribué sous GPL v2 ou ultérieure. thkit ne lie pas son code : l'image Docker
contient le binaire `therion`, que l'outil appelle en sous-processus.

## Décision

1. thkit est distribué sous **GNU Affero General Public License v3 seule** (`AGPL-3.0-only`). Le
   fichier `LICENSE` est le texte publié par la FSF (<https://www.gnu.org/licenses/agpl-3.0.txt>).
   Le champ `license` de `[workspace.package]` porte l'identifiant SPDX.
2. Le dépôt, le binaire et le préfixe des crates s'appellent **`thkit`** (« Therion kit »).
3. **Tristan Carel** est l'unique auteur de thkit et le titulaire du droit d'auteur :
   `Copyright (C) 2026 Tristan Carel`. Le champ `authors` de `[workspace.package]` et le
   `README.md` le disent.

## Conséquences

- Un service qui offre thkit, ou une version modifiée, à des utilisateurs par le réseau doit leur
  offrir ses sources.
- Les dépendances doivent avoir une licence compatible avec l'AGPL v3 : `deny.toml` liste les
  licences admises, et `cargo deny check` refuse les autres.
- L'image Docker contient Therion (GPL v2 ou ultérieure), Node.js, TeX Live et git, chacun sous sa
  licence : ce sont des programmes séparés, pas un ouvrage combiné avec thkit.
- Alternative écartée : GPL v3. Elle ne couvre pas l'usage par le réseau.
