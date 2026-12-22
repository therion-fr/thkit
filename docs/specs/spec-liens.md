# Spécification des liens entre thconfig et cavités

Ticket #3, lot B3 du ticket chapeau CDS74/ngkarst#709. Ce document fixe les commandes
`thkit link-init` et `thkit link-update`. Chaque exigence porte un identifiant stable `L-nn`. La
lecture d'un projet, l'issue de suivi et le client ngkarst suivent
[spec-outil-socle.md](spec-outil-socle.md) (règles `S-nn`).

Vocabulaire :

- **lien** : une ligne de la table de l'issue de suivi (S-28), qui rattache un `thconfig` à une
  cavité de ngkarst ou le marque « ne pas publier » ;
- **dossier** : le document de type `dossier` que l'outil crée sur la cavité d'un lien. Il est
  verrouillé et reçoit les sorties de Therion (#4) ;
- **référence** : la référence externe du dossier (L-20) ;
- **indice** : un fait qui désigne une cavité pour un `thconfig` (L-04 à L-06, L-11b) ;
- **candidat** : une cavité qu'au moins un indice désigne.

## Normalisation des noms

- **L-01** Pour comparer deux noms, l'outil les normalise ainsi : minuscules ; lettres accentuées
  du latin ramenées à leur lettre de base (`é` → `e`, `ç` → `c`, `œ` → `oe`, `æ` → `ae`) ;
  tout caractère qui n'est ni une lettre ni un chiffre devient un espace ; les espaces se
  réduisent à un seul. Le résultat est une suite de **mots**.
- **L-02** Un **code de cavité** est un mot qui mêle lettres et chiffres (`p9`, `a2`, `st12`) ou
  qui ne porte que des chiffres et compte trois chiffres ou plus. Un **mot générique** (L-03)
  ne désigne aucune cavité. Les **mots de nom** d'un nom sont ses mots qui ne sont ni un code ni
  un mot générique.
- **L-03** Les mots génériques sont : `thconfig`, `topo`, `topos`, `data`, `survey`, `export`,
  `exports`, `out`, `output`, `plan`, `coupe`, `elevation`, `map`, `maps`, `atlas`, `model`, `3d`,
  `cave`, `grotte`, `gouffre`, `main`, et les particules `de`, `du`, `des`, `la`, `le`, `les`, `l`,
  `d`. Un nom qui n'a ni mot de nom ni code ne produit aucun
  indice.
- **L-03a** Un mot générique (L-03) n'est jamais un code : `3d` ne nomme rien.
- **L-03b** Deux noms **s'accordent** dans l'un de ces cas :
  - leurs mots de nom sont égaux et non vides, et leurs codes sont égaux ou l'un des deux noms
    n'a aucun code ;
  - l'un des deux n'a aucun mot de nom, et leurs codes sont égaux et non vides.

  Ainsi `gouffre-a2` et `Gouffre_A2` s'accordent avec « Gouffre A2 » ; `a2` aussi ; `martel`
  s'accorde avec « Gouffre Martel » ; « Gouffre A3 » ne s'accorde avec aucun des quatre.

- **L-04** **Indice de répertoire.** Le nom du répertoire qui contient le `thconfig`, sinon celui
  de son parent si le premier ne produit aucun indice (L-03). Il désigne chaque cavité dont le
  nom s'accorde avec lui (L-03b).
- **L-05** **Indice d'export.** Le nom de base, sans extension, de chaque sortie d'un `export`
  actif du `thconfig`. Il désigne chaque cavité dont le nom s'accorde avec lui.
- **L-06** **Indice de coordonnées.** Therion exporte les entrées du projet en WGS 84 (L-08).
  Une entrée du projet désigne la cavité de chaque entrée de ngkarst à 100 m ou moins d'elle,
  distance de grand cercle. Les entrées de ngkarst sans position sont ignorées.
- **L-07** Un indice garde son texte, que l'outil écrit dans l'issue : `directory « P9 »`,
  `export « cavite »`, `entrance 23 m`. Le nombre d'indices d'un candidat est le nombre de ses
  genres distincts : deux exports qui s'accordent ne font qu'un indice.

## Coordonnées des entrées

- **L-08** L'outil lit les entrées d'un projet par une compilation de Therion dans une copie de
  travail, sans lire lui-même les commandes `fix` et `cs`. L'enveloppe (comme V-21) charge le
  `thconfig` et ajoute `export model -fmt kml -o thkit-entrances.kml`. Chaque `Placemark` de style
  `ThEntranceIcon` est une entrée : son nom et sa position (longitude, latitude, altitude). Un
  projet sans entrée positionnée ne produit pas l'indice de coordonnées. Un projet sans système de
  coordonnées (ni `cs`, ni `fix`) n'exporte aucun modèle : Therion 6.4.1 écrit `data not
  georeferenced -- unable to export KML file`, rend le code 0 et ne crée pas le fichier. L'outil le
  reconnaît à ce message, sur la sortie de ce passage, et non dans un `therion.log` que le dépôt
  garde. La ligne dit `no entrance: the project is not georeferenced`. Ce n'est pas un échec (L-09).
  Le projet n'a pas de coordonnées, et la décision (L-11) se prend sur les autres indices. Dans la
  copie, l'outil retire les commandes `export` et `system` des fichiers de configuration du projet,
  et il lance Therion sans `NGKARST_TOKEN` ni `GITEA_TOKEN` : le projet n'est pas de confiance.
- **L-09** Une compilation qui échoue (code de sortie non nul, délai dépassé, ou code 0 sans modèle
  et sans l'avertissement de L-08) donne à la ligne le dernier passage `therion fails`. Elle
  n'arrête pas le passage des autres projets. Après un échec, les entrées manquent : le projet ne
  reçoit jamais de lien automatique, il reste en proposition. Le message de l'échec cite la première
  erreur de MetaPost ou de TeX du journal, avec son contexte (P-09 de `spec-publication.md`).

## Décision de `link-init`

- **L-10** `thkit link-init [--repo <répertoire>] [--dry-run]` traite chaque `thconfig` qui a un
  export actif et dont la ligne n'a ni cavité ni case « ne pas publier ». Il écrit les nouvelles
  lignes dans l'issue (S-33).
- **L-11** L'outil écrit le lien d'un candidat si les trois conditions sont réunies :
  1. au moins deux indices le désignent, et l'un d'eux repose sur un mot de nom ou sur une
     entrée, et non sur un code seul ;
  2. chaque autre candidat n'a qu'un seul indice ;
  3. il compte au moins deux indices de plus que chacun d'eux.

  Les candidats se comptent par genres d'indices (L-07). Il y a trois genres : avec les conditions
  2 et 3, un candidat ne se lie contre un rival que s'il a les trois. Un rival qui ne repose que
  sur une entrée à 100 m ou moins est un voisin de la bonne cavité, pas une seconde lecture du
  nom. Un candidat seul remplit les conditions 2 et 3 sans rival. Un code comme `A2` est un numéro
  local : le même code vu deux fois n'est pas deux indices. La cellule « Cavity » reçoit l'uuid,
  et l'outil crée le dossier (L-15).
- **L-11b** **Déclaration.** Une ligne de commentaire du `thconfig` peut déclarer sa cavité :
  `# ngkarst: cavite <uuid>`. Underock écrit cette ligne en tête du `thconfig` d'une topo neuve.
  L'outil lit les commentaires du `thconfig` seul, pas ceux des fichiers qu'il inclut. Il accepte
  des espaces avant `#`, autour de `ngkarst:` et après l'uuid. Il ignore la casse de `ngkarst:` et
  de `cavite`. L'uuid a sa forme canonique : 32 chiffres hexadécimaux en groupes 8-4-4-4-12. Toute
  autre ligne ne déclare rien. Deux lignes qui déclarent le même uuid font une seule déclaration.
  La déclaration passe avant les autres indices, dans ces cas :

  | Déclarations du `thconfig` | Décision |
  |---|---|
  | aucune | L-11 et L-12, sans changement |
  | un uuid, cavité de ngkarst | lien vers cette cavité, quels que soient les autres indices, et création du dossier (L-15) ; l'outil ne lit pas les entrées et ne lance pas Therion |
  | un uuid inconnu de ngkarst | aucun lien ; une proposition pour l'uuid déclaré, puis celles des autres indices |
  | deux uuid différents ou plus | aucun lien ; une proposition par uuid déclaré, puis celles des autres indices |

  Le texte de l'indice est `declaration in the thconfig`, et
  `declaration in the thconfig, one of <n> cavities declared` quand le `thconfig` déclare `<n>`
  cavités. La proposition d'un uuid inconnu porte le nom `not in ngkarst`. Une cavité à la fois
  déclarée et désignée par un autre indice donne une seule proposition, avec tous ses indices.
  Les propositions restent au plus cinq (L-12), les déclarées d'abord. Le journal dit la raison :
  `no link: the declared cavity <uuid> is not in ngkarst`, ou
  `no link: the thconfig declares <n> cavities: <uuid>, <uuid>`. Le dernier passage vaut `waiting`.
  La déclaration ne change jamais la décision d'un humain (L-13) : l'outil ne décide que les lignes
  sans cavité ni case « ne pas publier » (L-10), et une ligne liée garde sa cavité. Après la
  correction d'une déclaration refusée, l'humain écrit la cavité dans la cellule, ou retire la
  ligne pour que l'outil décide de nouveau.
- **L-12** Dans tous les autres cas, l'outil écrit une proposition (S-30) par candidat, au plus
  cinq, du plus d'indices au moins d'indices, puis par nom. Il ne crée aucun dossier. Le texte
  est ` → <uuid> (<nom de la cavité>) — <indices>`. Un `thconfig` sans candidat ne reçoit pas de
  proposition ; son dernier passage vaut `no candidate`.
- **L-13** Un humain décide en écrivant l'uuid ou l'adresse de la cavité dans la cellule, ou en
  cochant « ne pas publier ». Cocher une proposition ne suffit pas : l'outil ne lit pas les
  cases des propositions, il les garde (S-30).
- **L-14** `--dry-run` n'écrit ni dans l'issue ni dans ngkarst. Il affiche, pour chaque `thconfig`,
  la décision, une ligne par candidat avec ses indices, puis le bilan de L-30. Chaque action s'y
  écrit avec `would`.

## Le dossier

- **L-15** Le dossier se crée sur la cavité du lien, par `POST /api/v1/cavites/<uuid>/dossiers`,
  avec : `titre` (L-19), `acces` `herite`, `verrouille` vrai, `referenceExterne` (L-20).
- **L-16** L'outil retrouve ses dossiers par `GET /api/v1/dossiers?createur=moi&reference=<texte>`.
  La recherche est exacte et rend au plus cent dossiers. L'outil ne reconnaît jamais un dossier
  par son titre.
- **L-17** Un déplacement se fait par `PATCH /api/v1/documents/<uuid>` avec
  `porteur: {type: "cavites", uuid}` : un seul appel, qui garde le contenu et le verrou. Un
  changement de référence se fait par le même `PATCH`, champ `referenceExterne`. Une suppression
  se fait par `DELETE /api/v1/documents/<uuid>`.
- **L-18** Une écriture ne se rejoue pas après une erreur de transport : l'outil ne sait pas si
  elle a eu lieu. Il relit d'abord le dossier par sa référence, puis il décide (L-23).
- **L-19** Le titre du dossier est `<répertoire>/<nom du fichier>` du `thconfig`, coupé à 255
  caractères.
- **L-20** La référence est `<dépôt>#<chemin du thconfig>` : le dépôt est `GITHUB_REPOSITORY`
  (`propriétaire/nom`) et le chemin est relatif à la racine, avec des `/`. Une référence de plus
  de 200 caractères est une erreur de la ligne.

## Commande `link-update`

- **L-21** `thkit link-update [--repo <répertoire>] [--dry-run] [--all]` applique l'issue de suivi
  à ngkarst. Il traite les fichiers que `git diff -M90% -l0` donne depuis le dernier commit traité,
  plus les lignes que l'humain a changées depuis le dernier passage. `--all` traite toutes les
  lignes, et lit quand même les renommages de Git. Si le dépôt n'a pas le dernier commit traité
  (clone superficiel), ou si ce commit n'est pas un ancêtre de `HEAD` (copie en retard, historique
  réécrit), l'outil s'arrête : il faut récupérer tout l'historique. Il s'arrête aussi, sans rien
  supprimer, si aucun projet n'est trouvé alors que l'issue a des lignes. Sans commit traité,
  Git ne dit pas quel fichier est renommé : `link-update` ne supprime alors aucun dossier, garde
  l'état des lignes disparues et les compte comme des erreurs ; `link-init` pose le commit une fois
  les erreurs réglées. `link-init` lit
  aussi les renommages de Git, pour ne pas orpheliner un dossier : il s'arrête de la même façon.
- **L-22** Le tableau des actions :

  | Constat | Action |
  |---|---|
  | ligne liée, aucun dossier de cette référence | créer le dossier sur la cavité |
  | cavité de la ligne différente de celle du dossier | déplacer le dossier (L-17) |
  | ligne supprimée, ou « ne pas publier » coché | supprimer le dossier |
  | `thconfig` renommé ou déplacé dans Git | changer la référence du dossier, puis la ligne |
  | `thconfig` supprimé de Git | supprimer le dossier, ligne au dernier passage `absent` (S-33) |
  | cavité absente de ngkarst | ne rien supprimer, écrire `cavity not found` dans la ligne ; la ligne compte comme une erreur |
  | cellule « Cavity » vidée sur une ligne liée | supprimer le dossier, puis décider comme pour un nouveau projet |
  | `thconfig` encore dans le dépôt, mais plus un projet | garder le dossier, écrire `not a project` dans la ligne |
  | case « ne pas publier » décochée, sans cavité | rien : seul `link-init` décide de nouveau cette ligne |
  | nouveau `thconfig` sans ligne | appliquer la décision de `link-init` à ce fichier, déclaration comprise (L-11b) |

- **L-22b** Sans issue de suivi ouverte, `link-update` s'arrête avec une erreur et ne touche pas
  ngkarst : tous les projets sembleraient nouveaux, et l'outil supprimerait leurs dossiers. Il
  faut lancer `link-init` d'abord. Un `thconfig` dont le chemin contient `|`, une apostrophe
  inverse ou un saut de ligne est une erreur de sa ligne : l'issue ne peut pas le porter, et
  l'outil ne fait aucun appel pour lui.
- **L-23** Pour chaque ligne traitée, l'outil lit le dossier par sa référence (L-16), compare avec
  la ligne, et agit seulement si les deux diffèrent. Deux dossiers pour une même référence sont
  une erreur de la ligne : l'outil n'en supprime aucun.
- **L-24** Un renommage vient de `git diff -M90% -l0` depuis le dernier commit traité. Le seuil de
  90 % évite d'apparier deux fichiers sans rapport qui ont le même gabarit. Git ne voit pas un
  renommage dont le contenu change de plus de 10 % : l'outil le lit comme une suppression et un
  ajout. L'outil change la référence du dossier de l'ancien chemin vers le nouveau, puis déplace la
  ligne. Si le changement de référence échoue, la ligne reste à l'ancien chemin, le nouveau chemin
  porte l'erreur, et le passage suivant recommence. `link-init` laisse à `link-update` la cible
  d'un renommage qui attend et garde les lignes disparues telles quelles.
  Limite : si une erreur durable empêche le commit d'avancer, et si un second commit renomme encore
  la cible (A vers B, puis B vers C), Git ne voit au passage suivant que A vers C. La ligne de B ne
  correspond plus à aucun renommage : le dossier de B part à la corbeille et C devient un nouveau
  projet. Il faut corriger l'erreur durable avant de renommer de nouveau.
- **L-25** Un second passage sans changement ne fait aucune écriture, ni dans ngkarst ni dans
  l'issue (S-34).
- **L-25b** Une suppression de dossier qui échoue laisse l'erreur dans la ligne, même pour un
  `thconfig` disparu : le passage suivant la retente.
- **L-26** Une erreur sur une ligne est écrite dans son dernier passage et n'arrête pas les
  autres lignes. Le code de sortie vaut 1 si au moins une ligne est en erreur (S-36).
- **L-27** Le commit traité (S-31) n'avance que si aucune ligne n'est en erreur : un passage
  incomplet se rejoue. `link-init` ne fait pas avancer un commit qui existe : les renommages et
  les suppressions depuis ce commit restent le travail de `link-update`. Si l'issue n'a pas de
  commit, `link-init` le pose, quand aucune ligne n'est en erreur.

## Journal

- **L-30** `link-init` et `link-update` écrivent le même journal :
  1. La première ligne donne la version de thkit, et le début du commit de l'image s'il est connu
     (`THKIT_REVISION`). L'outil l'écrit avant tout travail, donc aussi quand le passage échoue.
  2. Une ligne par action nomme le projet, l'action, le dossier (titre et uuid) et la cavité (nom et
     uuid). L'outil l'écrit après le succès de l'action, au passé.
  3. Une ligne par projet sans lien donne son motif : propositions en attente, décision de
     `link-init` en attente, `no candidate`, `no export`, échec de Therion, ou changement laissé à
     `link-update`.
  4. Le bilan compte les projets par état : `linked`, `not published`, `waiting for a human`,
     `no candidate`, `no export`, `Therion fails`, `in error`, et `left to link-update` s'il y en a.
     Chaque projet compte une seule fois : la somme est le nombre de projets. Une erreur sur une
     ligne dont le projet a quitté Git se compte à part.
  5. La dernière ligne dit si l'issue de suivi est ouverte, changée ou inchangée.

  `Therion fails` n'est pas une erreur : le code de sortie ne change pas (L-09, L-26).
- **L-31** `link-update` contrôle un lien qu'un humain vient d'écrire ou de changer. Si aucun indice
  (L-04 à L-06, L-11b) ne désigne la cavité, il écrit `warning: no clue supports the link`, avec la
  raison pour les entrées. L'avertissement n'arrête rien et ne change pas le code de sortie : un
  lien juste peut n'avoir aucun indice. L'outil lit d'abord la déclaration, puis compare les noms.
  Il lance Therion seulement si ni la déclaration ni les noms ne désignent la cavité, et si ngkarst
  donne la position d'une entrée de la cavité. Il ne contrôle ni une ligne en règle (même avec
  `--all`), ni un renommage, ni un lien que l'outil a décidé (L-11, L-11b).

## Sécurité

- **L-28** L'outil envoie le jeton seulement à l'adresse que S-21 accepte. Il n'écrit jamais le
  jeton dans l'issue ni dans un message.
- **L-29** L'outil écrit dans ngkarst seulement par le compte de son jeton. Un dossier d'un autre
  compte n'est jamais trouvé (L-16, `createur=moi`) donc jamais modifié.
