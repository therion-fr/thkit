# Spécification des visiteurs de l'arbre Therion

Ticket #6, lot C2 du ticket chapeau CDS74/ngkarst#709. Ce document fixe le crate `thkit-visit` :
le parcours de l'arbre d'un ou de plusieurs projets, les modifications, les deux transformations
de base, le mode à blanc et le comparateur. Chaque exigence porte un identifiant stable `V-nn`.
L'arbre est celui de [spec-parseur.md](spec-parseur.md) (règles `P-nn`), et la lecture d'un projet
suit [spec-outil-socle.md](spec-outil-socle.md) (règles `S-nn`).

Vocabulaire :

- **corpus** : les projets chargés ensemble et l'arbre de chaque fichier qu'ils lisent ;
- **visiteur** : un objet que le parcours appelle sur chaque nœud ;
- **modification** : le remplacement d'une plage d'octets d'un fichier par un texte, ou le
  déplacement d'un fichier ;
- **lot** : les modifications qu'un parcours rend, appliquées ensemble ;
- **nom complet** d'un `survey` : son nom suivi des noms des `survey` qui le contiennent, du plus
  proche au plus lointain, séparés par un point (`b.partie.grotte`), comme Therion l'écrit.

## Corpus

- **V-01** Un corpus se charge depuis une liste de `thconfig` (P-24 et P-25). Il garde les
  projets, leurs inclusions résolues et la liste de leurs fichiers, une fois chacun. Il ne garde
  aucun arbre : un parcours analyse chaque fichier quand il le visite, puis le libère. La mémoire
  reste ainsi celle des projets. `Corpus::from_repository` charge tous les projets d'un dépôt.
  `Corpus::from_repository_within` fait de même dans la racine du dépôt (P-26) : le corpus ne
  contient alors aucun fichier hors de la racine, et aucune transformation ne teste un chemin
  hors de la racine pour y chercher une inclusion.
- **V-02** Chaque nœud d'un fichier de données a un contexte de `survey` : le nom complet du
  `survey` qui le contient. Ce contexte part du `survey` qui contient l'inclusion du fichier
  (première inclusion, P-22), puis suit les blocs `survey` du fichier. Un nœud d'un fichier de
  configuration a le contexte vide, sauf dans un bloc `source`, où il suit les blocs `survey` du
  bloc.

## Visiteur en lecture

- **V-03** Le trait `Visitor` a une méthode par genre de nœud : entrée et sortie d'un fichier,
  ligne sans commande, commande, entrée et sortie d'un bloc, et `survey` de l'arbre des `survey`.
  Chaque méthode a un corps vide par défaut : un visiteur écrit seulement celles qui le servent.
- **V-04** Les méthodes d'un nœud (ligne, commande, entrée et sortie d'un bloc) reçoivent son
  contexte : le fichier, les genres des blocs qui le contiennent (du plus lointain au plus
  proche) et son contexte de `survey` (V-02). L'entrée et la sortie d'un fichier reçoivent le
  fichier. La méthode d'un `survey` de l'arbre reçoit le nœud et son nom complet.
- **V-05** Deux parcours existent :

  | Parcours | Ordre |
  |---|---|
  | fichier par fichier | les fichiers dans l'ordre de première lecture, puis les nœuds dans l'ordre du fichier |
  | selon l'arbre des `survey` | chaque projet, puis ses `survey` en profondeur, dans l'ordre de lecture |

## Modifications

- **V-06** Une modification est l'une des suivantes :

  | Modification | Effet |
  |---|---|
  | remplacer | une plage d'octets d'un fichier devient un texte |
  | insérer | un texte entre deux octets d'un fichier (plage vide) |
  | supprimer | une plage d'octets disparaît (texte vide) |
  | déplacer un fichier | le fichier change de chemin, avec les modifications de son contenu |

  Remplacer le texte d'un nœud, renommer un nom, changer un chemin et déplacer un bloc sont des
  cas de ces modifications. Déplacer un bloc vers un autre fichier, c'est le supprimer à sa place
  et l'insérer dans l'autre fichier.
- **V-07** Un texte de remplacement s'encode avec l'encodage du fichier à la ligne modifiée
  (P-04). Un caractère que cet encodage ne sait pas écrire refuse la modification. Un texte de
  remplacement qui contient U+FFFD est refusé aussi : il vient d'octets que l'encodage de la
  ligne ne sait pas lire, et les écrire les perdrait.
- **V-08** Un argument remplacé garde la forme de Therion : un texte qui contient un blanc, un
  guillemet, un `#` en tête ou un crochet s'écrit entre guillemets, un guillemet doublé.
- **V-09** Les modifications d'un lot s'appliquent ensemble, après le parcours. Le reste de chaque
  fichier est recopié à l'octet près. Deux modifications identiques comptent pour une.
- **V-10** Deux modifications d'un même fichier se recouvrent si leurs plages ont un octet commun,
  ou si une insertion tombe à l'intérieur de l'autre plage, ou si deux insertions différentes
  tombent au même octet. Le lot est alors refusé ; le message cite les deux modifications
  (fichier, ligne, colonne, ancien et nouveau texte).
- **V-11** Un lot refuse aussi un déplacement vers un chemin qui existe déjà, deux déplacements
  vers le même chemin, et un déplacement d'un fichier hors du corpus. Une image, un croquis ou un
  fichier d'`import` se déplace par une modification à part (`Batch::move_named_file`) : ses
  octets ne changent pas, et le lot le refuse s'il n'existe pas. Le lot refuse de changer un
  fichier hors de la racine du dépôt, même inclus par un projet du dépôt (`input ../commun/x`).
  Le contrôle résout les liens symboliques : un dossier lié hors du dépôt est hors du dépôt. Il
  refuse aussi de changer un fichier qui est un lien symbolique. Ces refus valent pour l'écriture
  réelle, le mode à blanc et le comparateur.

## Mode à blanc

- **V-12** Le mode à blanc calcule le lot sans rien écrire. Il rend la liste des fichiers
  déplacés (ancien et nouveau chemin) et des lignes réécrites (fichier, ligne, ancien et nouveau
  texte).
- **V-13** L'écriture d'un lot vérifie d'abord que chaque fichier a encore les octets que le
  lot a lus, et que le nouveau chemin de chaque déplacement est libre. Sinon, elle n'écrit rien.
  Ensuite, elle écrit chaque fichier modifié ou déplacé dans un fichier temporaire voisin, créé
  de façon exclusive. Si une de ces écritures échoue, elle retire les fichiers temporaires et
  les dossiers créés : aucun fichier du corpus ne change. Sinon, chaque fichier temporaire
  remplace son fichier, avec les droits du fichier remplacé, puis l'écriture retire l'ancien
  chemin de chaque fichier déplacé. Si cette deuxième phase échoue, l'écriture retire les
  fichiers temporaires restants, et l'erreur liste les fichiers déjà changés. L'écriture peut
  se faire sous une autre racine que celle du corpus : le comparateur s'en sert.

## Déplacer ou renommer un fichier

- **V-14** Le déplacement d'un fichier `de` vers `vers` corrige chaque chemin du corpus qui vise
  `de`. Le fichier `de` est un fichier de données du corpus, ou un fichier que le corpus nomme :
  image, croquis `.xvi`, fichier d'`import`. Les chemins corrigés sont :

  | Chemin | Dossier de résolution |
  |---|---|
  | `input`, `source`, `import` | le dossier où le parseur a trouvé le fichier (S-07 à S-10) |
  | `-sketch`, image de fond de XTherion, `bitmap`, `map-image` | dossier du fichier qui le contient |

  Les chemins de sortie (`export … -o`) ne changent jamais : ils sont dans un fichier de
  configuration, et un fichier de configuration ne se déplace pas (V-17).

- **V-15** Le nouveau chemin est relatif au même dossier de résolution, avec des `/`. S'il
  omettait le suffixe que Therion ajoute (`.th`, `.th2`), il l'omet encore quand `vers` finit par
  le même suffixe. Un nom absolu reste absolu : il change s'il vise le fichier déplacé, avec la
  même règle de suffixe, et reste intact sinon. Une ligne de XTherion est une liste Tcl : un
  chemin qui contient un blanc ou un caractère que Tcl lit (`$`, `[`, `;`…) s'y écrit entre
  accolades. Un argument de Therion suit V-08.
- **V-16** Les chemins relatifs écrits dans le fichier déplacé et résolus depuis son dossier
  changent pour viser les mêmes fichiers depuis le nouveau dossier. Les chemins absolus du
  fichier déplacé ne changent pas, ni ses chemins relatifs quand son dossier ne change pas.
- **V-17** Le déplacement est refusé dans ces cas :

  - le fichier est un fichier de configuration ;
  - aucun projet ne lit ni ne nomme le fichier ;
  - le nouveau chemin est hors du dépôt, ou contient un caractère de contrôle : un saut de ligne
    ajouterait une commande aux fichiers corrigés ;
  - un chemin à corriger ne peut pas s'écrire à sa place (argument coupé par une jonction de
    lignes, accolades sans paire dans une ligne de XTherion) ;
  - un candidat que Therion essaie avant le nouveau chemin existe déjà (S-18) ;
  - une autre inclusion trouverait le fichier déplacé avant sa cible actuelle. Ce contrôle compare
    les candidats de l'inclusion sans lire le disque ;
  - une inclusion introuvable aujourd'hui trouverait le fichier déplacé.

  Une image introuvable aujourd'hui ne fait pas refuser le déplacement : elle trouve alors son
  fichier.

## Lister les chemins d'un corpus

- **V-28** `references` liste chaque chemin que les fichiers du corpus nomment : ceux du tableau
  de V-14, sans les chemins de sortie. Les chemins suivent l'ordre des fichiers du corpus, puis
  l'ordre de chaque fichier. Chaque référence donne :

  | Donnée | Contenu |
  |---|---|
  | fichier, ligne, colonne | la place du chemin (P-17) |
  | texte | la ligne physique entière, telle que le mode à blanc la donne (V-12) |
  | commande | `input`, `source`, `import`, `bitmap`, `map-image`, `-sketch` ou `xth_me_image_insert` |
  | nom | le chemin écrit |
  | cible | le chemin normalisé du fichier nommé |
  | présence | vrai si la cible est un fichier dans la racine |

  Les références d'une même ligne physique partagent un seul texte en mémoire. Les textes gardés ne
  dépassent donc pas la taille du texte décodé des fichiers.

  Une inclusion a une référence par cible : le chemin de recherche dépend du projet. La cible
  d'une inclusion introuvable est son nom dans le premier dossier que Therion essaie, sans suffixe
  ajouté. Un chemin hors de la racine est absent, sans test du disque : personne n'apprend si un
  fichier de la machine existe. Dans un corpus borné (V-01), une cible qui sort de la racine par
  un lien symbolique est absente aussi.

## Renommer un `survey`

- **V-18** Le renommage d'un `survey` prend son nom complet et un nouveau nom. Il est refusé si
  le `survey` n'existe pas, si le nouveau nom n'est pas un identifiant Therion, ou si un `survey`
  voisin porte déjà ce nom. Un fichier lu sous plusieurs `survey` donne au `survey` qu'il
  définit un nom complet par contexte, par exemple une cavité lue seule et dans un réseau. Le
  renommage corrige les références à chacun de ces noms, et le comparateur renomme chacun d'eux
  dans la polygonale d'avant.
- **V-19** Le renommage corrige le nom à la définition, et après `endsurvey` s'il y figure. Il
  corrige chaque référence qui passe par ce `survey` :

  | Référence | Exemple |
  |---|---|
  | station de `equate`, `fix`, `-entrance` | `equate 1@b 2@c` |
  | objet de `join`, de `select`, de `unselect` | `join l1@b:end l2`, `select plan@b.grotte` |
  | chemin d'un `survey` seul, dans `select` et `unselect` | `select b.grotte` |
  | ligne de données d'un bloc `centreline` | `2@b 3 4.5 30 -8` |
  | ligne d'un bloc `map` | `s1@b` |
  | valeur de `-name` dans un `scrap` | `point 10 20 station -name 1@b` |
  | valeur de `-survey` | `map m1 -survey b` |
  | station de calage d'une image de `xtherion` | `{181.9 1@b.part.cave}` |

- **V-20** Une référence `x@s1.s2…` désigne, depuis le contexte `C` du nœud (V-02), le `survey`
  de nom complet `s1.s2…C`. Une valeur de `-survey` désigne le `survey` `s1.s2…C`. Une référence
  passe par le `survey` renommé si ce nom complet finit par le nom complet du `survey` renommé et
  que le `survey` renommé n'est pas `C` ni un `survey` qui contient `C`. Le segment qui le nomme
  change ; le reste de la référence est recopié. Therion lit les options de la commande `survey`
  dans le `survey` lui-même : leur contexte comprend ce `survey`. `xtherion` écrit la station de
  calage par son nom complet : son contexte est vide.

## Comparateur

- **V-21** Le comparateur compile un projet deux fois avec Therion, avant et après un lot, dans
  deux copies du dépôt, dans un dossier de travail qu'il crée seul (nom imprévisible, mode 0700).
  Il refuse la comparaison dans ces cas :

  - aucun projet du dépôt n'a ce `thconfig` ;
  - le lot change un fichier hors du dépôt : les copies ne le contiennent pas ;
  - le projet ne lit aucun fichier que le lot change : la comparaison ne prouverait rien ;
  - une sortie du projet est hors du dépôt : Therion l'écrirait hors des copies ;
  - un lien symbolique du dépôt mène hors du dépôt : Therion pourrait écrire à travers lui ;
  - le projet nomme un fichier du dépôt par un chemin absolu (inclusion, sortie d'un `export`) :
    dans une copie, Therion lirait ou écrirait le fichier du dépôt.

  Dans les copies, un lien absolu qui vise le dépôt devient un lien relatif : il vise la copie,
  sur l'hôte comme dans un conteneur Docker. Un dossier de travail placé
  dans le dépôt n'est pas copié. Le comparateur crée dans
  chaque copie le dossier de chaque sortie déclarée : Therion ne le crée pas. Il écrit dans le
  dossier du `thconfig` une configuration d'enveloppe : elle charge le `thconfig` par `input` et
  ajoute l'export `database` au format CSV. Il retire d'abord un CSV laissé dans la copie : seul
  celui de ce passage compte. Therion tourne avec `--reproducible-output` et
  `--generate-output-crc`.
- **V-22** La commande Therion est un paramètre : un programme local ou l'image Docker du dépôt.
  Le conteneur tourne sans réseau. Un nom d'image qui commence par `-` est refusé.
- **V-23** Le comparateur compare :

  1. la polygonale : les visées de l'export `database` (stations, longueur, azimut, pente), le
     nom complet d'un `survey` renommé remplacé par le nouveau dans la copie d'avant ;
  2. chaque sortie : son CRC avant et après.

- **V-24** Le verdict est « identique » si la polygonale et chaque CRC sont les mêmes. Il est
  « polygonale identique » si seules des sorties changent : un renommage de `survey` change les
  sorties qui portent les noms (modèle `.lox`, SVG, XHTML). Il est « différent » sinon, avec les
  visées qui changent. Un échec de Therion d'un côté ou de l'autre est une erreur, avec la fin de
  son journal. Un projet sans aucune visée est une erreur aussi : deux polygonales vides ne
  prouvent rien.

## Visiteurs d'exemple

- **V-25** L'inventaire liste chaque `survey`, `scrap` et `map` défini, avec son nom complet, son
  fichier, sa ligne et sa colonne.
- **V-26** Le contrôle liste les inclusions introuvables de chaque projet et les fichiers
  orphelins : les `.th` et `.th2` du dépôt qu'aucun projet ne lit, hors copies de sauvegarde
  (S-16).
- **V-27** La commande `thkit inspect` lance l'inventaire et le contrôle sur le dépôt. Elle sort
  en erreur si le contrôle trouve une inclusion introuvable.
