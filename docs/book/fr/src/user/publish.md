# `thkit therion-update` et `thkit check-pr` : publier et contrôler les sorties

`thkit therion-update` compile les projets qu'un push a changés, et publie leurs sorties sur
ngkarst. `thkit check-pr` compile les projets qu'une pull request change, et rend compte de ce
qu'il trouve dans un commentaire de la pull request. `therion-update` a besoin des liens de
[`link-init` et `link-update`](links.md) : il publie un projet seulement si sa ligne de l'issue de
suivi porte une cavité. `check-pr` avertit pour un projet sans lien.

Les deux commandes ont besoin de `GITHUB_SERVER_URL`, `GITHUB_REPOSITORY` et `GITEA_TOKEN` (elles
écrivent l'issue et les commentaires). `therion-update` a aussi besoin de `NGKARST_TOKEN` et de
l'adresse de ngkarst (`NGKARST_URL`, ou `.thkit.toml` avec `NGKARST_TRUSTED_HOSTS`, comme pour les
liens). `check-pr` n'appelle rien sur ngkarst.

## Ce que font les commandes

Chaque projet est compilé dans une copie propre du dépôt. La copie n'a ni dossier `.git` ni
`therion.ini`, et les commandes en retirent les commandes `system` du projet. Les commandes
ajoutent un export, un modèle `.3d`, aux exports du projet. Therion tourne dix minutes au plus sur
un projet. Le dépôt ne change pas.

`therion-update` fait ceci pour chaque projet lié que les commits ont touché :

1. Il compile le projet.
2. Il dépose les sorties dans le dossier du projet sur ngkarst.
3. Il supprime les documents que le dossier contenait avant le passage, sous-dossiers compris.

Le passage remplace tout le contenu du dossier : ne pas y mettre de document à la main. Le dossier
garde son identifiant et son verrou. Si la compilation ou un dépôt échoue, le dossier garde ses
anciens documents. Un projet est **touché** si son `thconfig` ou un fichier qu'il lit a changé
depuis le dernier commit publié. Un projet lié dont le dossier est vide est publié aussi : son lien
est nouveau. `--all` publie tous les projets liés. `--dry-run` compile et rend compte, et n'écrit
rien.

```sh
thkit therion-update --dry-run
thkit therion-update
```

Les deux commandes prennent `--repo path` pour lire un autre dépôt. `--therion path` nomme le
programme Therion (par défaut : `therion` dans le `PATH`), et `--docker-image image` lance le
Therion d'une image Docker. Dans l'image de thkit, la valeur par défaut convient.

### Le sort de chaque sortie

| Sortie | Action |
|---|---|
| `.pdf`, `.svg`, `.png` | déposée, type `topographie` |
| `.kml`, `.kmz` | déposée, type `topographie_kml` |
| `.lox`, `.3d`, `.th`, `.th2`, `.thconfig`, `.tro`, `.trox`, `.xtb` | déposée, type `topo_logiciel` |
| `.xvi`, `.crc` | ni déposée, ni rapportée |
| `therion.log` | déposé s'il a un avertissement (voir plus bas), sinon non déposé |
| `.html` | écartée : ngkarst refuse ce format |
| un fichier de plus de 25 Mo | écarté : un dossier n'accepte pas plus d'un compte de service |
| tout autre fichier (`.plt`, `.dxf`, `.csv`, `.txt`, `.zip`…) | déposé, type `autre` |

thkit envoie toujours un type. Les types sont ceux que le worker de ngkarst donne aux sorties d'un
zip compilé : le lecteur trouve ainsi les mêmes documents par les deux voies. `.plt` et `.dxf` sont
de type `autre` : le type `topo_logiciel` de l'API les refuse.

Le modèle que thkit ajoute est déposé en premier, sous le nom `<dossier du thconfig>.3d`. Un
fichier que ngkarst refuse est écarté et nommé dans le rapport, avec le statut HTTP. Ce n'est pas
une erreur. Deux sorties de même nom gardent leur chemin dans leur nom, avec `_` à la place de `/`.

Un projet dépose 200 sorties au plus, modèle compris. Chaque sortie après la 200e est écartée avec
la raison `too many outputs`. La limite n'écarte jamais le modèle ni le journal.

### Le journal et les avertissements

thkit dépose le `therion.log` du dossier du `thconfig`, avec le type `autre`, si le journal a au
moins une ligne avec le mot `warning` (en toute casse). Sans avertissement, thkit ne dépose pas le
journal. Le journal ne compte pas comme une sortie : un passage qui dépose seulement le journal
échoue avec `nothing to deposit`. Le rapport donne le nombre d'avertissements de chaque projet.

### Le relief du modèle

ngkarst pose un modèle sur un relief seulement si l'en-tête du modèle nomme un système de
coordonnées, sous la forme `EPSG:<n>` ou `ESRI:<n>`. thkit lit cet en-tête après la compilation.
Si le système manque, le rapport dit `relief not applicable`, et `check-pr` avertit. Ce n'est pas
une erreur. Pour obtenir le relief, ajouter une commande `cs` au projet. thkit ne lance pas
TerrainTool et ne dépose pas de relief : ngkarst le fabrique.

### Le journal de thkit

```text
thkit 0.1.0 (1cae70d2), therion 6.4.1
zone-5/47-PDCable/thconfigpdc: published 2 documents, deleted 0 previous, 3 warnings, discarded: `pdc-list.html` (HTML file, not sent: ngkarst refuses it)
  reason: new link, the folder is empty
  folder 2d9e… on the cavity 93ef…
  compiled in 2.4 s: 3 surveys, 12 scraps
  deposited `47-PDCable.3d` (topo_logiciel, 96 KB)
  deposited `pdc-plan.pdf` (topographie, 1.2 MB)
  warning: `pdc-list.html` is not deposited: HTML file, not sent: ngkarst refuses it
zone-2/FLT12/cavite.thconfig: skipped, unchanged since e834284c
zone-2/TDJ/cavite.thconfig: skipped, no link (waiting)
1 projects published, 0 failed, 1 unchanged, 1 without a link, 0 not published
tracking issue #2: last published commit moved to e834284c
```

Chaque projet du dépôt a une ligne, avec la raison pour laquelle thkit le compile ou le saute. Si
le dossier d'un projet inchangé manque, un avertissement le dit : lancer
`thkit link-update --all`. Les `survey` et les `scrap` sont ceux que les fichiers du projet
définissent.

### Le rapport et le commit publié

`therion-update` écrit un commentaire sur l'issue de suivi, et le réécrit à chaque passage qui
travaille sur un projet. Pour chaque projet, il porte la ligne du journal : ce qu'il a publié (avec
le nombre d'avertissements de Therion), ce qu'il a écarté, ou pourquoi il a échoué, avec un extrait
du journal de Therion. La liste des documents reste dans le journal. La colonne `Dernier passage`
de la table ne change pas.

Quand MetaPost ou TeX écrit une erreur (une ligne qui commence par `! `), l'extrait commence à la
première, avec son contexte, et dit combien d'erreurs le journal contient :

~~~~text
- `zone-2/FLT12/cavite.thconfig`: compile fails
  ````
  6 MetaPost errors, the first one:
  ! Unknown relation will be considered false.
  <to be read again>
                     :
  <for((0.63,0.75,0,0))> ...)*vs;else:if.prevpos>=0:
  therion: error -- metapost exit code -- 512
  ````
~~~~

La ligne `therion: error -- metapost exit code -- 512` dit seulement que MetaPost a échoué. Le
bloc au-dessus dit pourquoi.

Le dernier commit publié avance seulement si tous les projets touchés sont publiés. Si l'un
échoue, les autres projets sont publiés, la commande sort avec le code 1, et le passage suivant
essaie de nouveau. Ce commit a sa propre ligne dans l'issue de suivi (`Dernier commit publié :`,
ou `Last published commit:` dans une issue anglaise). `link-update` avance le dernier commit
traité, et les deux commandes ne se cachent pas leurs changements.

## `thkit check-pr`

```sh
thkit check-pr --pr 42
```

`check-pr` compile les projets que la pull request touche, liés ou non. La pull request commence à
l'ancêtre commun de `HEAD` et de `origin/$GITHUB_BASE_REF` (`origin/main` si la variable manque).
`--base commit` donne un autre point de départ. `--pr` est obligatoire ; `--repo`, `--therion` et
`--docker-image` fonctionnent comme plus haut. La commande échoue (code de sortie 1) dans deux
cas :

- une compilation échoue ;
- un fichier `.xvi` versionné diffère du fichier que la compilation écrit au même chemin. La
  commande compare les octets : deux compilations d'un projet donnent le même `.xvi`. Compiler de
  nouveau le projet et commiter le nouveau fichier.

La commande avertit, sans échouer, pour un projet qui a un export et pas de lien : le projet n'a
pas de cavité, ou pas de ligne dans l'issue de suivi. Le commentaire liste aussi les sorties que
`therion-update` écarterait, les modèles dont le relief ne s'applique pas, et le lien de chaque
projet. Le commentaire est le même à chaque push. Une pull request qui ne touche aucun projet ne
reçoit pas de commentaire. `--dry-run` affiche le rapport et n'écrit rien.

## Workflows d'un dépôt de topographies

Les jobs tournent dans l'image de thkit. Récupérer tout l'historique du dépôt : les commandes
lisent les commits depuis le dernier commit publié ou traité. Lancer les passages de
`therion-update` et de `link-update` un à la fois, depuis la branche par défaut. Lancer
`link-update` en premier. L'autre ordre est sans danger : un projet que `link-update` n'a pas
encore réglé échoue (`renamed project without a link` pour un `thconfig` renommé,
`no folder for this project` pour un nouveau lien), le commit publié ne bouge pas, et le passage
suivant le publie.

```mermaid
flowchart TB
    pr["Pull request"] -- "workflow Check" --> check["thkit check-pr"]
    check --> comment["Commentaire de la pull request"]
    push["Push sur la branche par défaut"] -- "workflow Publish" --> update["thkit link-update"]
    update --> publish["thkit therion-update"]
    publish --> folders["Dossiers des cavités sur ngkarst"]
    weekly["Chaque lundi"] -- "workflow Links" --> init["thkit link-init<br>thkit link-update --all"]
    init --> issue["Issue de suivi<br>liens et propositions"]
    update --> issue
    human["Humain"] -- "corrige les liens" --> issue
    issue --> publish
```

```yaml
name: Publish
on:
  push:
    branches: [main]

concurrency:
  group: thkit

jobs:
  publish:
    runs-on: ubuntu-latest
    container:
      image: archive.cds74.org/cds74/thkit:0.1.0
      credentials:
        username: ${{ secrets.REGISTRY_USER }}
        password: ${{ secrets.REGISTRY_TOKEN }}
    env:
      GITEA_TOKEN: ${{ secrets.THKIT_GITEA_TOKEN }}
      NGKARST_TOKEN: ${{ secrets.NGKARST_TOKEN }}
      NGKARST_URL: ${{ vars.NGKARST_URL }}
    steps:
      - uses: actions/checkout@v7
        with:
          fetch-depth: 0
      - run: thkit link-update
      - run: thkit therion-update
        if: ${{ !cancelled() }}
```

Le passage hebdomadaire trouve les projets nouveaux ou renommés, et propose leurs liens. Il répare
aussi une ligne qui a échoué.

```yaml
name: Links
on:
  schedule:
    - cron: "0 5 * * 1"

concurrency:
  group: thkit

jobs:
  links:
    runs-on: ubuntu-latest
    container:
      image: archive.cds74.org/cds74/thkit:0.1.0
      credentials:
        username: ${{ secrets.REGISTRY_USER }}
        password: ${{ secrets.REGISTRY_TOKEN }}
    env:
      GITEA_TOKEN: ${{ secrets.THKIT_GITEA_TOKEN }}
      NGKARST_TOKEN: ${{ secrets.NGKARST_TOKEN }}
      NGKARST_URL: ${{ vars.NGKARST_URL }}
    steps:
      - uses: actions/checkout@v7
        with:
          fetch-depth: 0
      - run: thkit link-init
      - run: thkit link-update --all
```

```yaml
name: Check
on:
  pull_request:

jobs:
  check:
    runs-on: ubuntu-latest
    container:
      image: archive.cds74.org/cds74/thkit:0.1.0
      credentials:
        username: ${{ secrets.REGISTRY_USER }}
        password: ${{ secrets.REGISTRY_TOKEN }}
    env:
      GITEA_TOKEN: ${{ secrets.THKIT_GITEA_TOKEN }}
    steps:
      - uses: actions/checkout@v7
        with:
          fetch-depth: 0
      - run: thkit check-pr --pr ${{ github.event.pull_request.number }}
```

`check-pr` lit seulement l'issue de suivi et la forge : il n'a pas besoin de `NGKARST_TOKEN`.

### Les images dans Git LFS

Un dépôt peut garder ses images lourdes dans Git LFS (Large File Storage). `actions/checkout` ne
télécharge pas ces images : chacune reste un pointeur, un texte de quelques lignes. Les workflows
ci-dessus ne changent pas.

Therion lit des images pendant la compilation : `map-image`, `bitmap` et `-sketch`. Avant chaque
compilation, thkit télécharge celles que le projet lit, avec le `git lfs` de l'image. Il les écrit
dans sa copie de compilation seulement. Il ne télécharge pas l'image de fond d'un `.th2` :
Therion ne la lit pas.

`git lfs` emploie l'identifiant que `actions/checkout` garde dans le dépôt. Ne pas poser
`persist-credentials: false` dans ces workflows.

Si thkit ne peut pas obtenir une image, la compilation du projet échoue avec ce message :

```text
zone-5/img/photo.jpg is a Git LFS pointer, not the file itself: `git lfs smudge` failed: … Install git-lfs, then run `git lfs pull` in the repository
```

Lire la cause dans le message. Si la forge refuse l'identifiant du job, ajouter `lfs: true` à
`actions/checkout` : le job télécharge alors toutes les images du dépôt.

Garder les `thconfig`, les `.th` et les `.th2` dans Git. thkit refuse un fichier Therion qui est
un pointeur.
