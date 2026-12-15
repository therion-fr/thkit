# Spécifications

Les spécifications de thkit décrivent le comportement attendu de l'outil et du parseur. Elles
arrivent avec les tickets qui les demandent : les commandes de l'outil (#3, #4) et le parseur
(#5). Une spécification est en français, sa prose est coupée à 100 colonnes, et chaque exigence
porte un identifiant stable.

| Spécification | Objet |
|---|---|
| [spec-outil-socle.md](spec-outil-socle.md) | Socle de l'outil (#2) : lecture d'un projet Therion, configuration, clients, issue de suivi |
| [spec-parseur.md](spec-parseur.md) | Parseur Therion structurel et sans perte (#5) : lexique, blocs, commandes typées, arbre, réécriture |
| [spec-visiteurs.md](spec-visiteurs.md) | Visiteurs de l'arbre (#6) : parcours, modifications, déplacement de fichier, renommage de `survey`, comparateur |
| [spec-liens.md](spec-liens.md) | Liens entre `thconfig` et cavités (#3) : indices, décision, dossiers, `link-init`, `link-update` |
| [spec-publication.md](spec-publication.md) | Publication des sorties Therion (#4) : compilation, dépôt dans le dossier, `therion-update`, `check-pr` |
