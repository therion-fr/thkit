# Spécification du parseur Therion

Ticket #5, lot C1 du ticket chapeau CDS74/ngkarst#709. Ce document fixe le parseur structurel et
sans perte du crate `thkit-parser` : son lexique, sa grammaire des blocs, ses commandes typées,
son modèle d'arbre et sa garantie de réécriture. Chaque exigence porte un identifiant stable
`P-nn`. Les règles de lecture d'un projet (`S-01` à `S-18`) restent celles de
[spec-outil-socle.md](spec-outil-socle.md) : le parseur les sert sans changement.

La référence de syntaxe est le *Therion Book* de la version 6.4.1 (sources `thbook/ch02.tex` et
`thbook/ch03.tex` de l'archive de Therion), noté « Book » ci-dessous. Le comportement de Therion
dans ses sources (`thinput.cxx`, `thparse.cxx`, `thconfig.cxx`) prime sur le Book.

Vocabulaire :

- **ligne physique** : les octets jusqu'à un `\n` compris, ou jusqu'à la fin du fichier ;
- **ligne logique** : une ou plusieurs lignes physiques jointes par un `\` final (S-02) ;
- **nœud** : un élément de l'arbre d'un fichier ;
- **fichier de configuration** : un `thconfig` ou un fichier qu'il charge par `input` ;
- **fichier de données** : un `.th`, un `.th2`, ou tout fichier chargé par `source`.

## Lexique

- **P-01** Le lexeur découpe les octets d'un fichier en jetons. Chaque octet appartient à un seul
  jeton, et la suite des jetons, mise bout à bout, rend le fichier à l'octet près.
- **P-02** Les jetons sont :

  | Jeton | Octets |
  |---|---|
  | fin de ligne | `\n` |
  | blanc | une suite d'octets inférieurs à 33, sauf `\n` (`\r` compris) |
  | commentaire | de `#` en début de jeton jusqu'à la fin de la ligne physique |
  | guillemets | de `"` au `"` fermant (`""` vaut un guillemet), sans dépasser la ligne physique |
  | crochets | de `[` au `]` qui l'équilibre, sans dépasser la ligne physique |
  | continuation | un `\` suivi seulement d'octets que Therion retire (S-01) avant la fin de ligne |
  | mot | toute autre suite d'octets jusqu'à un blanc ou une fin de ligne |

- **P-03** Le sens d'une ligne logique suit Therion : la découpe en lignes (S-01, S-02), la
  commande (S-03) et les arguments (S-04). Les jetons ne changent pas le sens d'une ligne. L'arbre
  ne les utilise pas : il réécrit un fichier à partir de ses lignes (P-06). Les jetons servent à
  un outil qui a besoin du détail d'une ligne, comme un éditeur ou un visiteur de l'arbre (#6).
- **P-04** Le texte d'une ligne se décode avec l'encodage courant du fichier (S-05). Un fichier de
  configuration ne lit pas `encoding` dans un bloc `layout`, `lookup` ou `comment` : Therion ne lit
  que le mot de fin dans ces blocs (S-09).

## Arbre d'un fichier

- **P-05** L'arbre d'un fichier est une suite de nœuds. Un nœud est :

  | Nœud | Contenu |
  |---|---|
  | ligne | une ligne logique sans commande : ligne vide, commentaire, ligne `##XTHERION##`, ligne de code d'un `layout` |
  | commande | une ligne logique dont le premier mot est une commande, avec ses arguments |
  | bloc | une commande d'ouverture, les nœuds du bloc, et la commande de fermeture si elle existe |

- **P-06** Chaque nœud garde les octets de ses lignes physiques, fins de ligne comprises. Les
  nœuds d'un fichier, dans l'ordre, couvrent tous ses octets.
- **P-07** Les blocs d'un fichier de données (Book, chapitre 2) :

  | Ouverture | Fermeture | Contexte |
  |---|---|---|
  | `survey` | `endsurvey` | partout |
  | `centreline`, `centerline` | `endcentreline`, `endcenterline` | partout |
  | `scrap` | `endscrap` | partout |
  | `line` | `endline` | dans un `scrap` |
  | `area` | `endarea` | dans un `scrap` |
  | `map` | `endmap` | partout |
  | `surface` | `endsurface` | partout |
  | `layout` | `endlayout` | partout |
  | `lookup` | `endlookup` | partout |
  | `comment` | `endcomment` | partout |

  Les blocs `survey` et `scrap` contiennent d'autres blocs. Les autres blocs ne contiennent que des
  lignes et des commandes, comme `thdatareader.cxx` les lit.

- **P-08** Les blocs d'un fichier de configuration (Book, chapitre 3) sont `source` sans argument
  (jusqu'à `endsource`), `layout`, `lookup` et `comment`. Un bloc `source` contient des données :
  ses nœuds suivent P-07.
- **P-09** Dans un bloc `layout`, la commande `code` ouvre le mode code et `endcode` le ferme ;
  `endcode` est facultatif. En mode code, une ligne dont le premier mot n'est pas une option de
  `layout` (`thlayout.h`) est un nœud ligne : son texte (TeX, MetaPost) n'est pas découpé. Une
  ligne qui commence par une option de `layout` reste une commande, comme Therion la lit.
- **P-10** Une commande de fermeture ferme le bloc ouvert le plus intérieur de même type. Si un
  bloc plus intérieur reste ouvert, il est fermé sans commande de fermeture, avec un diagnostic
  d'erreur. Une fermeture sans bloc ouvert de ce type est une commande générique, avec un
  diagnostic d'erreur. Dans un bloc `comment`, seul `endcomment` ferme : le reste est du texte
  libre.
- **P-11** Un bloc encore ouvert à la fin du fichier est fermé sans commande de fermeture, avec un
  diagnostic d'erreur. La lecture continue toujours : une ligne que le parseur ne comprend pas
  devient une commande générique. Un fichier imbrique au plus 256 blocs ; au-delà, la commande
  d'ouverture reste une commande générique, avec un diagnostic d'erreur.

## Commandes typées

- **P-12** Une commande typée porte, en plus de ses arguments, le rôle de ceux qui nomment un objet
  ou un fichier. Toute autre commande est générique : ses arguments sont gardés tels quels.
- **P-13** Commandes typées et rôle de leurs arguments :

  | Commande | Rôle | Book |
  |---|---|---|
  | `survey <id>` | définit un survey | 2, `survey` |
  | `scrap <id>` | définit un scrap | 2, `scrap` |
  | `map <id>` | définit une map | 2, `map` |
  | `input <fichier>` | chemin | 2 et 3, `input` |
  | `source <fichier>` | chemin (configuration) | 3, `source` |
  | `import <fichier>` | chemin | 2, `import` |
  | `export … -o <fichier>` | chemin de sortie (`-o` ou `-output`) | 3, `export` |
  | `equate <stations>` | références de stations | 2, `equate` |
  | `join <objets>` | références d'objets, jusqu'à la première option | 2, `join` |
  | `fix <station>` | référence de station | 2, `centreline` |
  | `cs <système>` | système de coordonnées | 2 et 3, `cs` |
  | `select <objet>`, `unselect <objet>` | référence d'objet | 3, `select` |
  | `bitmap <fichier>` | chemin, dans un bloc `surface` | 2, `surface` |
  | `map-image <x> <y> <ancrage> <fichier>` | chemin, dans un `layout` | 3, `layout` |

- **P-14** Sur toute commande, trois options sont typées : `-sketch <fichier> <x> <y>` (chemin),
  `-entrance <station>` (référence de station) et `-survey <id>` (référence de survey).
- **P-15** Une ligne `##XTHERION## xth_me_image_insert {…} {…} <fichier> …` désigne une image de
  fond de XTherion : son troisième élément, au sens d'une liste Tcl, est un chemin.
- **P-16** Une référence de station de la forme `station@survey` garde son texte entier ; la
  table des occurrences (P-21) la range comme référence de station.

## Positions et diagnostics

- **P-17** Chaque nœud connaît son fichier, sa ligne physique et sa colonne. Chaque argument connaît
  sa ligne physique et sa colonne. La ligne compte à partir de 1. La colonne compte les caractères
  décodés de la ligne physique, à partir de 1.
  Chaque commande et chaque argument connaissent aussi leurs octets dans le fichier, guillemets
  ou crochets compris, sauf quand une jonction de lignes les coupe. Ces octets, décodés avec
  l'encodage de leur ligne, redonnent l'argument. Chaque ligne connaît son encodage et le nom
  Therion de cet encodage : `ascii` et `iso8859-1` se décodent comme windows-1252, mais ne
  contiennent pas tous ses caractères.
- **P-18** Un diagnostic porte un niveau (erreur ou avertissement), un fichier, une ligne, une
  colonne et un message en anglais. Une erreur signale une structure que Therion refuse (bloc non
  fermé, fermeture sans ouverture). Un avertissement signale une valeur douteuse (encodage
  inconnu).

## Réécriture

- **P-19** Un fichier lu puis réécrit sans modification est identique à l'octet près : fins de
  ligne, blancs, commentaires, octets non décodables et encodage compris.

## Projet

- **P-20** Le parseur charge un projet depuis un `thconfig`. Il suit les inclusions selon les
  règles S-06 à S-15 et lit chaque fichier une fois. Il rend :

  1. l'arbre de chaque fichier lu, dans l'ordre de lecture ;
  2. l'arbre des `survey` du projet ;
  3. la table des occurrences de chaque nom et de chaque chemin, fichier par fichier dans
     l'ordre de leur première lecture ;
  4. les résultats du lecteur de #2 (fichiers, inclusions manquantes, chemins masqués, exports,
     avertissements), sans changement.

- **P-21** Une occurrence porte son genre (définition de survey, de scrap ou de map ; référence de
  station, d'objet ou de survey ; système de coordonnées ; chemin), son texte, son fichier, sa ligne
  et sa colonne.
- **P-22** L'arbre des `survey` suit l'imbrication des blocs `survey`. Un fichier chargé par `input`
  dans un bloc `survey` place ses `survey` sous ce bloc. Chaque nœud de l'arbre garde le fichier,
  la ligne et la colonne de sa définition. Un fichier lu une seule fois (P-20) place ses `survey`
  sous sa première inclusion seulement.
- **P-23** Dans un fichier de données, `input` et `encoding` valent dans tout bloc, ligne de code
  d'un `layout` comprise : `thinput` les lit avant les blocs. `import` n'y vaut pas : sur une ligne
  de code d'un `layout`, c'est du texte (TeX, MetaPost). Un bloc `source` d'un `thconfig` se lit à
  sa place parmi les sources de la configuration.
- **P-24** Le parseur donne un projet sous deux formes. `load_project` rend le projet et l'arbre
  de chaque fichier lu. `read_project` rend le projet seul ; le balayage d'un dépôt garde, d'un
  projet à l'autre, le résumé de chaque fichier de données et ne lit ce fichier qu'une fois.
- **P-25** `load_project` rend aussi chaque inclusion résolue (`input`, `source`, `import`) :
  fichier et place du nom, nom écrit, fichier trouvé, dossier de recherche et suffixe ajouté. Il
  rend le contexte de chaque fichier de données : les `survey` qui contiennent sa première
  inclusion. `load_project_cached` rend les inclusions et les contextes avec ou sans les arbres.
- **P-26** `read_project_within` lit un projet dans une racine donnée. Une inclusion dont le
  chemin sort de la racine est manquante, avec un diagnostic, et le parseur ne teste pas ce
  chemin : l'auteur du projet n'apprend pas si un fichier de la machine existe. Une inclusion qui
  sort de la racine par un lien symbolique est manquante aussi. Un `thconfig` hors de la racine
  est refusé. Un serveur qui lit les projets de ses utilisateurs donne la racine de leur dépôt.
  `scan_repository_within` et `load_project_cached_within` suivent la même règle pour tous les
  projets d'un dépôt. Le balayage écarte un candidat (S-16) qui est un lien symbolique vers un
  fichier hors de la racine : ce candidat n'est ni un projet, ni un fragment.
