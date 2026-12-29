# Plan de développement

Le ticket chapeau CDS74/ngkarst#709 lie ngkarst à des dépôts Git de topographies Therion. thkit en
porte les lots B et C. Les lots A (dossiers et comptes de service de ngkarst) vivent dans
CDS74/ngkarst.

## Tickets

| Lot | Ticket | Objet | Dépend de | État |
|---|---|---|---|---|
| B1 | #1 | Amorçage du dépôt : structure, règles, CI, image Docker avec Therion 6.4.1 | — | fait |
| B2 | #2 | Socle de l'outil : lecteur minimal Therion, client ngkarst, client de forge, issue de suivi | #1 | fait |
| B3 | #3 | `link-init` et `link-update` : lier chaque `thconfig` à une cavité de ngkarst | #2, ngkarst#727, ngkarst#728 | en cours (essais sur ngkarst et le SCASSE à faire) |
| B4 | #4 | `therion-update` et `check-pr` : publier les sorties Therion, contrôler une PR | #3 | en cours (essais sur ngkarst à faire) |
| B5 | #25 | Journal de `link-update` et `therion-update` : cibles, motifs, bilan, lien sans indice | #4 | fait |
| C1 | #5 | Parseur Therion structurel, sans perte | #2 | fait |
| C2 | #6 | Visiteurs de l'arbre Therion | #5 | fait |
| D1 | #29 | Livre en français et en anglais, schémas, version de `main` sur GitHub Pages | — | fait |
| E1 | #35 | `thkit-forge` : branches et pull requests, pour Underock (CDS74/underock#1) | #2 | fait |
| E2 | #36 | Git LFS : `git-lfs` dans l'image, images lues par Therion téléchargées avant la compilation, pointeur non résolu signalé | #4 | fait (essai sur la forge à faire, CDS74/ansible#81) |
| E3 | #41 | Références d'un dépôt dans sa racine, déplacement d'une image ou d'un croquis, pour Underock (CDS74/underock#61) | #6 | fait |
| E4 | #43 | Mémoire bornée des références, `import` ignoré dans le code d'un `layout` | #41 | fait |

## Ordre

```mermaid
flowchart LR
    t1["#1 amorçage"] --> t2["#2 socle"]
    t2 --> t3["#3 liens"] --> t4["#4 publication"] --> t25["#25 journal"]
    n727["ngkarst#727 dossiers"] --> t3
    n728["ngkarst#728 comptes de service"] --> t3
    t2 --> t5["#5 parseur"] --> t6["#6 visiteurs"]
    t29["#29 livre bilingue"]
    t2 --> t35["#35 branches et PR"]
    t4 --> t36["#36 Git LFS"]
    t6 --> t41["#41 références"] --> t43["#43 mémoire des références"]
```

Le lot B (#2 à #4) livre l'outil de CI. Le lot C (#5, #6) remplace le lecteur minimal de #2 par le
parseur complet, puis ajoute les visiteurs ; il ne change pas les résultats de l'outil. Les deux
lots avancent en parallèle après #2. Le lot E étend les bibliothèques pour Underock, l'éditeur
Therion en ligne du CDS74 : il ne change pas les commandes de l'outil.

Chaque PR met à jour la colonne « État » de son ticket.
