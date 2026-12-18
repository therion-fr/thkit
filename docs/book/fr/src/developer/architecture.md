# Architecture

Le workspace a cinq crates de bibliothèque, le binaire et les tâches du dépôt. ADR-0001 fixe le
découpage en crates, ADR-0003 le crate des visiteurs.

## Les crates

Une flèche est une dépendance du code. Les tests de chaque crate utilisent aussi `thkit-testkit`.

```mermaid
flowchart BT
    parser["thkit-parser"]
    visit["thkit-visit"]
    ngkarst["thkit-ngkarst"]
    forge["thkit-forge"]
    cli["thkit-cli<br>(binaire)"]
    xtask["xtask"]
    testkit["thkit-testkit"]
    visit --> parser
    cli --> parser
    cli --> visit
    cli --> ngkarst
    cli --> forge
    xtask --> parser
    xtask --> visit
    xtask --> forge
    xtask --> testkit
```

| Crate | Rôle |
|---|---|
| `thkit-parser` | parseur sans perte des projets Therion, arbre syntaxique |
| `thkit-visit` | visiteurs de l'arbre : parcours, modifications, déplacements, renommages, comparateur |
| `thkit-ngkarst` | client de l'API REST de ngkarst |
| `thkit-forge` | client de la forge derrière des traits (issues, branches, pull requests), issue de suivi |
| `thkit-cli` | le binaire `thkit` |
| `thkit-testkit` | support des tests, non publié |
| `xtask` | tâches du dépôt, `cargo xtask` |

`thkit-forge` a trois traits. Les commandes de `thkit` reçoivent `Forge` : issues, commentaires
d'une pull request, fichiers changés. Un éditeur de dépôts de topographies reçoit aussi `Branches`
et `PullRequests` : créer, lister et supprimer une branche, lire la protection de la branche par
défaut, créer, lire, lister et fusionner une pull request, lire ses revues. `Gitea` met en œuvre
les trois traits. Les règles S-37 à S-44 de `docs/specs/spec-outil-socle.md` fixent ces
opérations.

## Les commandes

Chaque commande de la CI lit d'abord l'issue de suivi sur la forge, et l'écrit en dernier. Les
séquences ci-dessous laissent de côté le mode à blanc (`--dry-run`) : il lit et décide, et n'écrit
rien.

### `link-init`

```mermaid
sequenceDiagram
    participant thkit as thkit link-init
    participant forge as Forge
    participant therion as Therion
    participant ngkarst as ngkarst
    thkit->>forge: lire l'issue de suivi
    loop chaque projet avec un export actif et sans lien
        thkit->>therion: exporter les entrées, WGS 84
        thkit->>ngkarst: cavités et entrées à moins de 100 m
        thkit->>thkit: comparer les noms et les entrées
        alt une cavité se détache des autres
            thkit->>ngkarst: créer le dossier verrouillé sur la cavité
            Note over thkit: écrire le lien dans la ligne
        else tout autre cas
            Note over thkit: écrire les candidates dans Propositions
        end
    end
    thkit->>forge: écrire l'issue de suivi
```

### `link-update`

```mermaid
sequenceDiagram
    participant thkit as thkit link-update
    participant forge as Forge
    participant git as Git
    participant ngkarst as ngkarst
    thkit->>forge: lire l'issue de suivi
    thkit->>git: renommages et suppressions depuis le dernier commit traité
    loop chaque ligne qui a changé, ou toutes avec --all
        alt nouvelle cavité, ou dossier absent
            thkit->>ngkarst: créer le dossier verrouillé
        else autre cavité
            thkit->>ngkarst: déplacer le dossier avec son contenu
        else ligne retirée, Ne pas publier, thconfig supprimé
            thkit->>ngkarst: supprimer le dossier
        end
        Note over thkit: écrire le dernier passage de la ligne
    end
    thkit->>forge: écrire les lignes et le dernier commit traité
```

### `therion-update`

```mermaid
sequenceDiagram
    participant thkit as thkit therion-update
    participant forge as Forge
    participant therion as Therion
    participant ngkarst as ngkarst
    thkit->>forge: lire l'issue de suivi : liens, dernier commit publié
    Note over thkit: projets touchés : commits depuis le dernier commit publié
    loop chaque projet lié, touché ou au dossier vide
        thkit->>therion: compiler dans une copie propre, avec le modèle .3d
        thkit->>ngkarst: lire le dossier : documents d'avant le passage
        thkit->>ngkarst: déposer chaque sortie, le modèle d'abord
        thkit->>ngkarst: supprimer les documents d'avant le passage
    end
    thkit->>forge: écrire le commentaire de rapport
    opt chaque projet touché est publié
        thkit->>forge: avancer le dernier commit publié
    end
```

### `check-pr`

```mermaid
sequenceDiagram
    participant thkit as thkit check-pr
    participant git as Git
    participant forge as Forge
    participant therion as Therion
    thkit->>git: ancêtre commun de HEAD et origin/main
    thkit->>forge: lire l'issue de suivi : liens
    loop chaque projet que la pull request touche
        thkit->>therion: compiler dans une copie propre
        thkit->>thkit: comparer chaque .xvi versionné au nouveau
    end
    opt la pull request touche un projet
        thkit->>forge: écrire le commentaire unique de la pull request
    end
```
