# ADR-0003 — Un crate `thkit-visit` pour les visiteurs

- **Statut** : accepté
- **Date** : 2026-12-14
- **Ticket** : #6 (lot C2 de CDS74/ngkarst#709)

## Contexte

ADR-0001 place les visiteurs dans `thkit-parser`, tant qu'ils ne tirent aucune dépendance que le
parseur n'a pas. Le plan de #6 demande un crate `thkit-visit`. Les visiteurs de #6 font plus que
parcourir l'arbre : ils modifient des fichiers, en déplacent, et lancent Therion pour comparer les
sorties. Le parseur, lui, ne lit que des fichiers et ne lance aucun programme.

## Décision

Un crate `thkit-visit`, publié, dépend de `thkit-parser`. Il porte :

- les traits de visiteur et les parcours ;
- les modifications, leur application et le mode à blanc ;
- les transformations (déplacer un fichier, renommer un `survey`) ;
- le comparateur, qui lance Therion ;
- les visiteurs d'exemple.

Le parseur garde ce dont les visiteurs ont besoin et qui dépend de la lecture : la plage d'octets
de chaque argument, l'encodage de chaque ligne, le chemin résolu de chaque inclusion et le
contexte de `survey` de chaque fichier.

## Conséquences

- Un programme qui veut seulement lire un projet dépend de `thkit-parser` et ne tire pas le code
  qui écrit des fichiers ou lance Therion.
- ADR-0001 reste valable pour le découpage ; sa phrase sur l'emplacement des visiteurs est
  remplacée par la présente décision.
- Alternative écartée : un module `visit` dans `thkit-parser`. Il mêlerait au parseur l'écriture
  de fichiers et le lancement de Therion.
