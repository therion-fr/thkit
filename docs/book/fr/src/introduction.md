# thkit

thkit est une boîte à outils Therion pour les dépôts de topographies. Elle a trois parties :

- `thkit-parser`, un parseur sans perte des projets Therion, et `thkit-visit`, les visiteurs de
  son arbre syntaxique ;
- `thkit`, un outil en ligne de commande qui tourne dans la CI d'un dépôt de topographies : il
  compile les sorties Therion qu'un changement touche et les publie sur ngkarst par son API REST ;
- une image Docker, `archive.cds74.org/cds74/thkit`, avec Therion 6.4.1, MetaPost, pdfTeX,
  Node.js, git et `thkit`, dans laquelle tourne le job de la CI.

Le dépôt est à l'adresse <https://archive.cds74.org/CDS74/thkit>, sous la licence GNU Affero
General Public License v3.0 seulement.

Ce livre existe en français et en anglais. Le bouton `EN` de la barre de menu ouvre la même page
en anglais.
