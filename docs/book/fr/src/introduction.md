# thkit

thkit est une boîte à outils Therion pour les dépôts de topographies. Elle a trois parties :

- `thkit-parser`, un parseur sans perte des projets Therion, et `thkit-visit`, les visiteurs de
  son arbre syntaxique ;
- `thkit`, un outil en ligne de commande qui tourne dans la CI d'un dépôt de topographies : il
  compile les sorties Therion qu'un changement touche et les publie sur ngkarst par son API REST ;
- une image Docker, `archive.cds74.org/cds74/thkit`, avec Therion 6.4.1, MetaPost, pdfTeX,
  Node.js, git et `thkit`, dans laquelle tourne le job de la CI.

```mermaid
flowchart TB
    dev["Topographe"] -- "git push, pull request" --> repo["Dépôt de topographies<br>sur la forge"]
    repo -- "workflow" --> job["Job de CI dans l'image<br>Therion + thkit"]
    job -- "lit et écrit<br>l'issue de suivi" --> repo
    job -- "dépose les sorties<br>API REST" --> ngkarst["ngkarst<br>cavités, dossiers"]
    thkit["Dépôt de thkit"] -- "image.yaml" --> registry["Registre<br>archive.cds74.org/cds74/thkit"]
    registry -- "image du job" --> job
```

Le dépôt est à l'adresse <https://archive.cds74.org/CDS74/thkit>, sous la licence GNU Affero
General Public License v3.0 seulement.

Ce livre existe en français et en anglais. Le bouton `EN` de la barre de menu ouvre la même page
en anglais. La version de `main` est en ligne à <https://therion-fr.github.io/thkit/>.
