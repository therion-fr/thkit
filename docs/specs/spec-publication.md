# Spécification de la publication des sorties Therion

Ticket #4, lot B4 du ticket chapeau CDS74/ngkarst#709. Ce document fixe les commandes
`thkit therion-update` et `thkit check-pr`. Chaque exigence porte un identifiant stable `P-nn`. Les
liens, les dossiers et l'issue de suivi viennent de [spec-liens.md](spec-liens.md) (règles
`L-nn`) et de [spec-outil-socle.md](spec-outil-socle.md) (règles `S-nn`). La copie de travail et
l'enveloppe de Therion viennent de [spec-visiteurs.md](spec-visiteurs.md) (règles `V-nn`).

Vocabulaire :

- **projet lié** : un `thconfig` dont la ligne de l'issue de suivi porte une cavité et n'est pas
  marquée « ne pas publier » ;
- **projet touché** : un projet lié que les commits depuis le dernier commit publié changent
  (P-01) ;
- **sortie** : un fichier que Therion crée ou écrit pendant la compilation d'un projet ;
- **dossier** : le dossier verrouillé du projet sur sa cavité (L-17, L-19).

## Choix des projets

- **P-01** `therion-update` lit le dernier commit **publié** de l'issue de suivi (P-17) et demande
  à Git les fichiers changés entre ce commit et `HEAD` (`git diff -M90% -l0`, comme L-24). Un
  projet est **touché** si son `thconfig` ou un fichier qu'il lit a changé. Le graphe des
  inclusions du projet dit les fichiers qu'il lit (S-12 et spec-parseur.md). Il dit aussi les
  chemins qu'une inclusion introuvable a essayés (un fichier supprimé en fait partie) et les
  chemins que Therion lirait si on les créait. L'ancien chemin d'un fichier renommé compte comme un
  changement. Un projet qui n'est pas lié n'est jamais touché. Un projet lié que aucun commit ne
  touche est publié quand même si son dossier existe sur la cavité du lien et ne contient aucun
  document : son lien est neuf.
- **P-02** Sans dernier commit publié, ou avec `--all`, tous les projets liés sont touchés. Avec
  `--all`, la commande ne lit pas Git : elle marche sur un historique réécrit. Sinon, si le dernier
  commit publié n'est pas un ancêtre de `HEAD`, la commande s'arrête avec une erreur (comme L-21) :
  elle ne publie rien.
- **P-03a** Un `thconfig` renommé dont aucune ligne n'a encore le nouveau chemin (`link-update`
  n'a pas déplacé la ligne) est une erreur du passage : il n'est pas publié et le commit publié
  n'avance pas. Lancer `link-update`, puis `therion-update`.
- **P-03** Un projet lié sans dossier sur ngkarst, ou avec plusieurs dossiers de sa référence, est
  une erreur de sa ligne. `link-update` crée le dossier : l'outil ne le crée pas.

## Compilation

- **P-04** Chaque projet touché se compile dans une **copie de travail propre** du dépôt, hors du
  dépôt, que l'outil efface ensuite (comme V-21). La copie ne garde ni `.git`, ni `therion.ini`.
  L'outil n'écrit aucun fichier hors de la copie.
- **P-05** Avant la compilation, l'outil crée dans la copie les répertoires des sorties que le
  projet demande par ses `export`. Un répertoire qui sortirait du dépôt est une erreur du projet.
- **P-06** L'outil ajoute à la compilation l'export d'un modèle `.3d` (`export model -format 3d`)
  dans un fichier de nom fixe `thkit-model.3d`, même si le `thconfig` n'en demande pas. Il le
  dépose sous le nom `<répertoire du thconfig>.3d`, ou sous `thkit-model.3d` si une autre sortie
  porte déjà ce nom.
- **P-07** La compilation dure dix minutes au plus. Au-delà, l'outil arrête Therion et la
  compilation échoue.
- **P-08** L'outil relève les sorties : les fichiers de la copie que Therion a créés ou changés
  pendant la compilation. Il garde aussi le journal de Therion (`therion.log`).
- **P-09** Une compilation **échoue** si Therion rend un code d'erreur, si le délai est dépassé, ou
  si le modèle `.3d` n'existe pas à la fin. Le texte de l'erreur donne d'abord la première erreur
  de MetaPost ou de TeX du journal, s'il en porte une, puis les 20 dernières lignes du journal. Le
  journal est le `therion.log` de la copie, sinon la sortie de Therion. Une erreur de MetaPost ou
  de TeX est une ligne qui commence par `! `. Sa première erreur est cette ligne et les lignes de
  contexte qui la suivent, jusqu'à la première ligne vide, dix lignes au plus de 200 caractères
  au plus. Une ligne `6 MetaPost errors, the first one:` la précède : elle dit le nombre des
  erreurs, et `TeX` remplace `MetaPost` quand la première erreur est dans la section de pdfTeX du
  journal. La seule ligne `therion: error -- metapost exit code -- 512` ne dit rien de la cause.
  La ligne qui résume l'échec (la sortie de la commande, l'en-tête du rapport) est alors la ligne
  `! …` de la première erreur ; sans erreur de ce genre, c'est la première ligne qui porte `error`,
  sinon la dernière ligne du journal.

### Fichiers dans Git LFS

Un dépôt peut garder ses images lourdes dans Git LFS (Large File Storage). Un clone sans LFS
porte un **pointeur** à la place de chaque image : un texte de quelques lignes. Ces règles valent
pour toute copie de compilation : celle de P-04, celle de l'export des entrées (L-08) et celles du
comparateur (V-21). Ticket #36.

- **P-32** Un pointeur est un fichier de moins de 1 024 octets, dont la première ligne est
  `version https://git-lfs.github.com/spec/v1` et dont une ligne commence par `oid sha256:`.
- **P-33** Avant la compilation, l'outil cherche les pointeurs parmi les fichiers que le projet
  lit : les fichiers de `import`, et les images de `map-image`, de `bitmap` et de `-sketch`. Il
  remplace chaque pointeur par son fichier, dans la copie seulement, avec `git lfs smudge` lancé
  dans le dépôt. `git lfs` lit l'objet dans `.git`, ou le télécharge depuis la forge. L'outil ne
  télécharge donc que les fichiers que la compilation demande. L'image de fond d'un `.th2` (ligne
  `##XTHERION##`) n'en fait pas partie : Therion ne la lit pas. Les fichiers suivis par Git du
  dépôt ne changent pas.
- **P-34** Si `git lfs` manque ou échoue, la compilation du projet échoue avant Therion. Le
  message nomme le fichier, dit qu'il est un pointeur Git LFS, donne la cause que `git lfs` écrit,
  et dit quoi faire : installer `git-lfs`, puis lancer `git lfs pull`. `git lfs` ne reçoit ni
  `NGKARST_TOKEN` ni `GITEA_TOKEN` (P-27), et n'attend jamais un mot de passe au clavier.
- **P-35** Un `thconfig` ou un fichier de données Therion qui est un pointeur est une erreur du
  projet : l'outil n'a pas pu lire ses inclusions. Le message nomme le fichier et dit de le
  sortir de Git LFS.

## Dépôt des sorties

- **P-10** Le tableau ci-dessous dit ce que l'outil fait d'une sortie selon son extension. L'outil
  envoie toujours un type : il aligne ces types sur ceux du worker de ngkarst, pour que le lecteur
  trouve les mêmes documents par les deux chemins.

  | Extension | Action |
  |---|---|
  | `.xvi`, `.crc`, `thkit-*` hors `thkit-model.3d` | ignorée, jamais citée |
  | `.log` | ignorée, sauf le journal de la compilation (P-10a) |
  | `.pdf`, `.svg`, `.png` | déposée, type `topographie` |
  | `.kml`, `.kmz` | déposée, type `topographie_kml` |
  | `.lox`, `.3d`, `.th`, `.th2`, `.thconfig`, `.tro`, `.trox`, `.xtb` | déposée, type `topo_logiciel` |
  | `.html`, `.htm`, `.xhtml` | écartée : format refusé par ngkarst |
  | autre (`.plt`, `.dxf`, `.csv`, `.txt`, `.sql`, `.zip`…) | déposée, type `autre` |

  `.plt` et `.dxf` vont en `autre` : le type `topo_logiciel` de l'API refuse ces extensions.
- **P-10a** L'outil dépose le `therion.log` du répertoire du `thconfig`, sous ce nom, en type
  `autre`, si le journal porte au moins une ligne avec le mot `warning` (sans tenir compte de la
  casse). Sans avertissement, il ne dépose pas le journal. Le journal déposé ne compte pas pour la
  règle `nothing to deposit` de P-13.
- **P-10b** L'outil dépose 200 sorties au plus par projet, dans l'ordre des chemins. Le modèle
  compte dans ce total, le journal non. Une sortie au-delà est écartée avec la raison
  `too many outputs` : P-16 la cite. Le plafond n'écarte jamais le modèle ni le journal.
- **P-10c** Après la compilation, l'outil lit l'en-tête du modèle : la signature
  `Survex 3D Image File`, la ligne de version, puis la ligne du titre, que suit `\0` et le système
  de coordonnées. Si le système de coordonnées manque ou n'a pas la forme `EPSG:<n>` ou `ESRI:<n>`
  (en majuscules ou en minuscules : Therion écrit `epsg:<n>`), le relief du modèle sera sans
  objet : ngkarst le crée par un traitement `relief`, et la visionneuse garde un sol plat sans
  système de coordonnées. Ce n'est pas une erreur du projet. `check-pr` avertit, sans échouer
  (comme P-24), et le rapport de `therion-update` le dit sur la ligne du projet. L'outil ne lance
  pas TerrainTool et ne dépose pas de relief : l'API refuse ce type dérivé.
- **P-11** Une sortie de plus de 25 Mo (25 × 1 048 576 octets) est écartée sans essai : la taille
  maximale d'un compte de service dans un dossier (CDS74/ngkarst#728). Une sortie que ngkarst refuse
  (code 400, 413, 415 ou 422) est écartée aussi. Un autre échec (401, 403, 404, 409, 5xx, transport)
  arrête le projet (P-13). Une sortie écartée n'est pas une erreur du projet : l'issue de suivi la
  cite (P-16). Sa raison dit si l'outil l'a envoyée : `not sent`, ou le code HTTP du refus.
- **P-12** Deux sorties de même nom s'écrivent avec leur chemin relatif à la racine du dépôt, où
  `/` devient `_`.
- **P-13** L'ordre est : lister le contenu du dossier, déposer toutes les nouvelles sorties (le
  modèle `.3d` en premier), puis supprimer les documents que la liste avait donnés. Un échec de
  dépôt (autre qu'un refus de ngkarst) arrête le projet **avant** toute suppression : le dossier
  garde ses anciennes sorties et les dépôts déjà faits. Un nouveau passage liste alors l'ancien et
  le partiel, dépose, et supprime tout ce qui précède : il ne laisse aucun doublon. Si aucune sortie
  n'est déposée (toutes écartées, le journal ne comptant pas), le projet échoue avec
  `nothing to deposit` et le dossier garde ses documents : un dossier ne reste jamais vide après un
  passage qui a échoué.
- **P-14** Le dossier garde son uuid. L'outil ne le crée, ne le déplace ni ne le supprime. Une
  compilation qui échoue laisse le dossier intact (P-13).
- **P-15** Un dépôt ou une suppression ne se rejoue pas après une erreur de transport (L-18) : on
  ignore si ngkarst l'a fait. Le seul cas rejoué est le code 429 : ngkarst a refusé l'appel avant
  d'agir, et le client le rejoue avec la reprise bornée de S-24. La lecture du dossier se reprend
  comme toute lecture (S-24).

## Issue de suivi et commit publié

- **P-16** La colonne « Last run » de la table ne change pas : `link-update` la compare avec les
  dossiers (L-23), et un autre texte la ferait réécrire à chaque passage. `therion-update` écrit
  son rapport dans un **commentaire unique** de l'issue de suivi. Le commentaire porte le marqueur
  `<!-- thkit:therion-update -->` sur sa première ligne. L'outil le réécrit à chaque passage qui
  traite un projet. Le rapport dit, par projet :
  - `published <n> documents, deleted <m> previous, <k> warnings`, où `<k>` est le nombre de
    lignes d'avertissement du journal (P-10a), suivi de `discarded:` et des sorties écartées avec
    leur raison (P-10b, P-11). La commande affiche la même ligne, et le détail de P-31 ;
  - `relief not applicable` si le modèle n'a pas de système de coordonnées utilisable (P-10c) ;
  - `compile fails` ou `publish fails`, suivis d'un extrait du journal, dans un bloc de code :
    la première erreur de MetaPost ou de TeX avec son contexte (P-09), puis les 8 premières lignes
    qui portent `error`, sinon, s'il n'y a pas d'erreur de MetaPost ni de TeX, les 8 dernières
    lignes. Chaque ligne a 200 caractères au plus ;
  - `no folder for this project` ou `the folder is on another cavity` : `link-update` règle la
    ligne (L-22).

  Un échec d'écriture du commentaire n'annule pas la publication : l'outil l'écrit sur la sortie
  d'erreur. Un rapport de plus de 60 000 caractères est coupé, avec une note à la fin. Un
  commentaire marqué que le compte ne peut pas réécrire est cet échec : l'outil n'en
  crée pas un autre à chaque passage.
- **P-17** Le dernier commit **publié** avance à `HEAD` seulement si tous les projets touchés
  sont publiés : aucune compilation, aucun dépôt et aucune suppression n'a échoué. Un projet qui
  n'est pas lié ne bloque rien. Les sorties écartées (P-11) ne bloquent pas non plus. Un passage
  qui ne touche aucun projet avance le commit sans écrire de rapport. Le commit publié est une
  ligne `` Last published commit: `<sha>` `` de la section `## State`, après la ligne de S-31.
  Elle est facultative. `link-update` avance seulement le commit traité (S-31), et
  `therion-update` seulement le commit publié : si les deux partageaient un commit, le premier
  passage cacherait ses changements au second.
- **P-18** Les projets touchés se publient tous, même si l'un échoue. Quand un projet échoue, la
  commande sort avec le code 1, après avoir écrit le rapport (P-16).
- **P-19** `--dry-run` compile les projets touchés et affiche, pour chacun, les sorties qu'il
  déposerait, celles qu'il écarterait, le nombre d'avertissements du journal et le nombre de
  documents qu'il supprimerait, avec les motifs et le détail de P-30 et P-31. Il n'écrit ni dans
  ngkarst, ni dans l'issue. Il sort avec le code 1 si une compilation échoue.
- **P-20** Un second passage sans changement depuis le dernier commit publié ne touche aucun
  projet et n'écrit rien.

## Journal de `therion-update`

- **P-29** La première ligne donne la version de thkit, le début du commit de l'image s'il est connu
  (`THKIT_REVISION`), puis la version que `therion --version` affiche. Si l'outil ne peut pas la
  lire, il écrit `therion: unknown version` et continue. Il écrit la ligne avant tout travail, donc
  aussi quand le passage échoue.
- **P-30** Chaque projet du dépôt a une ligne et un motif. Pour un projet compilé, le motif est l'un
  de ceux-ci : `--all`, aucun commit publié, lien neuf au dossier vide, ou fichiers changés (les
  trois premiers, puis le nombre des autres). Un projet ignoré s'écrit `skipped`, avec
  `unchanged since`, `no link` et son dernier passage, ou `not published`. Si le dossier d'un projet
  inchangé manque, est sur une autre cavité ou ne se lit pas, un avertissement le dit : ce n'est pas
  une erreur. Le bilan compte les projets publiés, en échec, inchangés, sans lien et non publiés. La
  dernière ligne dit si le dernier commit publié avance (P-17).
- **P-31** Sous la ligne d'un projet compilé, le journal donne : le motif, le dossier et la cavité,
  la durée de la compilation avec le nombre de `survey` et de `scrap` des fichiers du projet, chaque
  document déposé (nom, type, taille), puis un `warning:` par sortie écartée. Pour un refus de
  ngkarst, l'avertissement cite sa réponse, 200 caractères au plus. Si le projet échoue pendant les
  dépôts, le journal liste ceux qui sont faits. Le commentaire de l'issue n'a pas ce détail.

## Contrôle d'une PR

- **P-21** `thkit check-pr --pr <numéro>` compile les projets que la PR touche, avec la même copie
  et le même modèle `.3d` (P-04 à P-09). Les fichiers changés viennent de Git, entre le point de
  départ de la branche et `HEAD`. Le point de départ est `--base <commit>`, sinon la base commune
  avec `origin/<GITHUB_BASE_REF>` (`main` si la variable manque). Les projets touchés sont tous les
  projets du dépôt, liés ou non. La commande n'écrit rien dans ngkarst.
- **P-22** `check-pr` échoue (code 1) si une compilation échoue.
- **P-23** `check-pr` échoue si un fichier `.xvi` versionné diffère de celui que la compilation
  produit au même chemin. L'outil compare les octets : deux compilations d'un même projet donnent
  des `.xvi` identiques à l'octet près (vérifié avec Therion 6.4.1 sur l'exemple `basics`). Un
  `.xvi` produit qui n'existe pas dans le dépôt n'est pas une erreur.
- **P-24** `check-pr` avertit, sans échouer, pour un projet touché qui a un `export` actif et dont
  la ligne de l'issue n'a ni cavité ni « ne pas publier », ou n'a pas de ligne.
- **P-25** `check-pr` écrit son rapport dans un **commentaire unique** de la PR. Le commentaire
  porte le marqueur `<!-- thkit:check-pr -->` sur sa première ligne. L'outil cherche ce marqueur
  dans les commentaires de la PR : il réécrit le commentaire trouvé, sinon il en crée un. Un échec
  d'écriture du commentaire est écrit sur la sortie d'erreur : il ne change ni le code de sortie ni
  les lignes affichées. Le rapport dit, par projet : la compilation (réussie ou l'erreur), les
  `.xvi` périmés, les sorties que `therion-update` écarterait (P-10, P-11 : sans essai sur
  ngkarst), le relief sans objet (P-10c), et le lien (cavité, « ne pas publier » ou aucun).
- **P-26** `--dry-run` affiche le rapport au lieu de l'écrire dans la PR. Les codes de sortie
  restent ceux de P-22 et P-23.

## Sécurité

- **P-27** Therion ne reçoit ni `NGKARST_TOKEN` ni `GITEA_TOKEN`. La commande Therion est un
  paramètre, comme en V-22 : un programme local, ou l'image Docker du dépôt, qui tourne sans
  réseau. L'outil n'envoie le jeton qu'à l'adresse que S-21 accepte (L-28).
- **P-28** La compilation des sorties garde les `export` du projet, qui sont son but. Elle retire
  les commandes `system` de la copie : le projet d'une PR non fiable ne fait exécuter aucun
  programme à Therion. L'outil ne dépose que des fichiers de la copie de travail.
