# Tests d'intégration locaux

Trois tâches `cargo xtask` contrôlent thkit sur des dépôts de topographies, contre Therion et
contre la forge. Elles ne tournent pas dans la CI : elles lisent des dépôts de topographies et
écrivent sur la forge. Les lancer à la main avant de fusionner un changement du parseur ou de
l'issue de suivi.

## Parseur sur un dépôt : `parse-check`

La tâche lit chaque fichier des projets d'un dépôt, le réécrit et liste les diagnostics. Le guide
[Le parseur Therion](parseur.md) la décrit. La CI la lance sur les exemples de Therion seulement.

## Lecteur contre Therion : `reader-check`

La tâche compare les fichiers que le parseur atteint et les fichiers que Therion 6.4.1 ouvre.
Elle a besoin de l'image locale `thkit:local` (`just image`).

```sh
just image
cargo xtask reader-check ~/src/archive.cds74.org/SCASSE/sous-dine
cargo xtask reader-check <dépôt> --exclude old --jobs 4
```

La tâche fait trois contrôles :

1. Le lecteur parcourt le dépôt et trouve les projets et les fragments.
2. Chaque fichier qui contient une commande `source` appartient à un projet. Sinon, la tâche le
   signale comme un `thconfig` oublié.
3. Therion lit chaque projet dans un conteneur, sous `strace`. Les fichiers qu'il ouvre en
   lecture doivent être ceux du lecteur.

Le conteneur monte le dépôt en lecture seule et travaille sur un arbre de liens symboliques. Les
fichiers de configuration y perdent leurs commandes `export` : Therion lit les données et
n'écrit aucune sortie. Les croquis et les images (`.xvi`, `.png`…) sortent de la comparaison.

Quand Therion échoue avant la fin de la lecture, la tâche compare seulement les fichiers qu'il a
ouverts. Le bilan sépare deux cas : le lecteur signale un problème (inclusion manquante, par
exemple), ou il ne signale rien. Dans le second cas, la tâche liste les projets sans sortir en
erreur : Therion peut s'arrêter sur une erreur de données pendant la lecture. Examiner cette liste
à la main.

La tâche sort en erreur s'il reste un `thconfig` oublié ou une différence de fichiers. Elle ne
garde rien du dépôt contrôlé.

## Issue de suivi contre la forge : `tracking-trial`

La tâche joue l'issue de suivi sur le dépôt d'essai privé `CDS74/thkit-essai` :

```sh
GITEA_TOKEN=<jeton> cargo xtask tracking-trial CDS74/thkit-essai
```

1. Le premier passage ouvre l'issue.
2. La tâche corrige l'issue comme un humain : une cavité sur une ligne, la case `Do not publish`
   sur l'autre.
3. Le deuxième passage relit l'issue, garde la correction et écrit les nouveaux états.
4. Le troisième passage n'écrit rien.
5. `thkit status` montre l'issue, ne la change pas et n'affiche pas le jeton.
6. La tâche referme l'issue.

Le jeton doit pouvoir écrire les issues du dépôt (portée `write:issue`). Si le dépôt a déjà une
issue de suivi ouverte, la tâche s'arrête : la fermer d'abord.
