# `thkit inspect`, `thkit move`, `thkit rename-survey`

Ces commandes lisent ensemble tous les projets Therion d'un dépôt. `inspect` ne change rien.
`move` et `rename-survey` réécrivent les fichiers du dépôt : les lancer d'abord avec `--dry-run`.

```sh
thkit inspect                                  # the repository of the current folder
thkit move data/a.th data/2014/a.th --dry-run   # what the move would write
thkit rename-survey b.part.cave bb             # rename the survey b of part of cave
```

Chaque commande prend `--repo path` pour lire un autre dépôt. Les chemins que prend `move`, et le
`thconfig` que prend `--compare`, sont relatifs à ce dépôt. Les dossiers que `.thkit.toml` exclut
sont laissés de côté, comme pour `thkit status`.

Les commandes ne changent jamais un fichier hors de ce dépôt, même un fichier qu'un projet du
dépôt inclut (`input ../shared/x`) ou un fichier dans un dossier qui pointe hors du dépôt. Elles ne
changent jamais un fichier qui est un lien symbolique. Dans ces cas, elles échouent et n'écrivent
rien. Un fichier qu'elles réécrivent garde ses permissions. Si un fichier change entre le calcul et
l'écriture, par exemple pendant une comparaison, la commande échoue et n'écrit rien.

## `thkit inspect`

`thkit inspect` liste :

- chaque `survey`, `scrap` et `map` que les projets définissent, avec son nom complet, son
  fichier, sa ligne et sa colonne ;
- chaque inclusion qu'un projet ne trouve pas ;
- les fichiers orphelins : les fichiers `.th` et `.th2` qu'aucun projet ne lit. Les copies de
  sauvegarde sont laissées de côté.

La commande échoue si une inclusion manque à un projet.

```text
repository: /home/me/survey
projects: 1
objects: 3
  survey cave cave.th:1:8
  survey a.cave data/a.th:1:8
  scrap s1@a.cave data/a.th2:1:7
missing inclusions: 0
orphan files: 1
  old/lost.th
```

## `thkit move`

`thkit move <from> <to>` déplace un fichier de données (`.th`, `.th2`), une image ou un croquis
`.xvi`. La commande corrige chaque chemin qui nomme le fichier :

- les `input`, `source` et `import` de chaque projet qui le lit ;
- les `-sketch`, images de `xtherion`, `bitmap` et `map-image` de chaque fichier qui le nomme ;
- les chemins du fichier déplacé que Therion lit depuis son dossier : `input`, `-sketch`, l'image
  de `xtherion`, `bitmap`, `map-image`.

Un nouveau chemin garde la forme de l'ancien : relatif au même dossier, avec `/`, sans le suffixe
`.th` ou `.th2` si l'ancien n'en avait pas. Un chemin avec une espace s'écrit entre guillemets, ou
entre accolades sur une ligne de `xtherion`. Un chemin absolu reste absolu : il change seulement
s'il nomme le fichier déplacé.

La commande refuse un déplacement si :

- le fichier est un fichier de configuration ;
- aucun projet ne lit ni ne nomme le fichier ;
- le nouveau chemin est hors du dépôt, ou existe ;
- Therion trouverait d'abord un autre fichier sous le nouveau nom ;
- une autre inclusion trouverait le fichier déplacé avant le fichier qu'elle trouve aujourd'hui ;
- une inclusion qui ne trouve rien aujourd'hui trouverait le fichier déplacé ;
- une jonction de lignes (`\` en fin de ligne) coupe un chemin à corriger.

## `thkit rename-survey`

`thkit rename-survey <survey> <name>` renomme un `survey`. Le `survey` est donné par son nom
complet, du plus proche au plus lointain, comme Therion l'écrit : `b.part.cave` est le `survey`
`b` du `survey` `part` du `survey` `cave`. La commande corrige la définition, le nom après
`endsurvey`, et chaque référence qui passe par le `survey` :

- les stations de `equate`, `fix`, `-entrance`, et des lignes d'un bloc `centreline` ;
- les objets de `join`, `select`, `unselect` et des lignes d'un bloc `map`, et le chemin d'un
  `survey` seul dans `select` et `unselect` ;
- le `-name` d'un point d'un `scrap`, et la valeur de `-survey` ;
- la station qui place une image dans `xtherion`.

La commande refuse un nom qui n'est pas un identifiant Therion, et un nom qu'un `survey` voisin a
déjà. Un fichier que les projets lisent sous plusieurs `survey` donne au `survey` un nom complet
pour chacun, par exemple une cavité lue seule et dans un réseau : la commande corrige les
références à chacun de ces noms.

La commande écrit d'abord chaque fichier dans un fichier temporaire à côté de lui. Si l'une de ces
écritures échoue, aucun fichier du dépôt ne change.

## Mode à blanc et comparaison

Avec `--dry-run`, la commande liste les fichiers déplacés et chaque ligne réécrite, et n'écrit
rien :

```text
move data/a.th -> data/2014/a.th
cave.th:2
  -   input data/a
  +   input data/2014/a
dry run: nothing written
```

Avec `--compare <thconfig>`, la commande compile ce projet deux fois avec Therion, avant et après
le changement, dans deux copies temporaires du dépôt. Elle compare les visées de la polygonale et
le CRC de chaque sortie :

| Verdict | Sens |
|---|---|
| `identical` | mêmes visées, mêmes sorties |
| `same centreline` | mêmes visées ; des sorties changent, par exemple les noms dans un modèle |
| `different` | les visées changent : la commande n'écrit rien et échoue |

La comparaison échoue et n'écrit rien dans ces cas : le projet ne lit aucun des fichiers que le
changement touche, le projet ne donne aucune visée, une sortie du projet est hors du dépôt, un
lien symbolique du dépôt mène hors du dépôt, ou le projet nomme un fichier du dépôt par un chemin
absolu. Le conteneur Docker de la comparaison tourne sans réseau.

Lancer `--compare` seulement sur un dépôt de confiance. Therion exécute les commandes que le projet
lui donne, par exemple une commande `system` d'une mise en page.

Un renommage de `survey` donne `same centreline` : le modèle `.lox`, le SVG et la liste des
`survey` portent les noms. `--therion <program>` choisit le programme Therion ;
`--docker-image <image>` lance le Therion d'une image, par exemple l'image de thkit. Les deux
options exigent `--compare`.

```sh
thkit move data/a.th data/2014/a.th --dry-run \
  --compare cave/thconfig --docker-image archive.cds74.org/cds74/thkit:latest
```
