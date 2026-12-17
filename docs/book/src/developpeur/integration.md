# Tests d'intégration locaux

Quatre tâches `cargo xtask` et deux procédures à la main contrôlent thkit sur des dépôts de
topographies, contre Therion, contre la forge et contre ngkarst. Elles ne tournent pas dans la CI :
elles lisent des dépôts de topographies et écrivent sur la forge. Les lancer à la main avant de
fusionner un changement du parseur, de l'issue de suivi ou des liens.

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
La tâche supprime son dossier de travail `/tmp/thkit-reader-check-<pid>` dans tous les cas, échec
compris : elle ne garde rien du dépôt contrôlé.

Quand Therion échoue avant la fin de la lecture, la tâche compare seulement les fichiers qu'il a
ouverts. Le bilan sépare deux cas : le lecteur signale un problème (inclusion manquante, par
exemple), ou il ne signale rien. Dans le second cas, la tâche liste les projets sans sortir en
erreur : Therion peut s'arrêter sur une erreur de données pendant la lecture. Examiner cette liste
à la main.

La tâche sort en erreur s'il reste un `thconfig` oublié ou une différence de fichiers. Elle ne
garde rien du dépôt contrôlé.

## Langue de l'issue de suivi

`thkit_forge::tracking::Language` (`Fr` par défaut, `En`) porte les libellés de l'issue : titre,
introduction, titres de section, en-têtes de table, lignes de l'état (règles S-27, S-28, S-31).
Le parseur lit la langue au premier titre de section. `Tracking::language` la garde, et `render`
l'écrit : une issue existante reste dans sa langue. `sync` et `sync_with` reçoivent la langue
d'une issue qu'ils ouvrent, et l'ignorent sinon. Pour ajouter une langue :

1. Ajouter une valeur à `Language`, une constante `Labels` et la ligne de `Language::labels`.
2. Ajouter la valeur à `Language::ALL` et à `FromStr`.
3. Ajouter un test d'aller-retour, sur le modèle de `each_language_reads_back_what_it_writes`.

Les états de la colonne « dernier passage » ne sont pas traduits : les moteurs de `link-update` et
de `therion-update` les relisent comme des mots de machine (`ok `, `error:`, `absent`).

## Issue de suivi contre la forge : `tracking-trial`

La tâche joue l'issue de suivi sur le dépôt d'essai privé `CDS74/thkit-essai` :

```sh
GITEA_TOKEN=<jeton> cargo xtask tracking-trial CDS74/thkit-essai
```

1. Le premier passage ouvre l'issue, en anglais (`Language::En`) : les corrections de la tâche
   écrivent les libellés anglais.
2. La tâche corrige l'issue comme un humain : une cavité sur une ligne, la case `Do not publish`
   sur l'autre.
3. Le deuxième passage relit l'issue, garde la correction et écrit les nouveaux états.
4. Le troisième passage n'écrit rien.
5. `thkit status` montre l'issue, ne la change pas et n'affiche le jeton ni sur stdout ni sur
   stderr. Si la commande échoue, le message d'échec joint son stderr, sans le jeton.
6. La tâche referme l'issue.

Le jeton doit pouvoir écrire les issues du dépôt (portée `write:issue`). Si le dépôt a déjà une
issue de suivi ouverte, la tâche s'arrête : la fermer d'abord.

## Compilation contre Therion : `compile-check`

La tâche compile chaque projet d'un dépôt comme le font `therion-update` et `check-pr` : dans une
copie propre, avec l'export du modèle `.3d`. Elle liste les projets qui ne compilent pas, avec la
première ligne d'erreur, et les sorties de plus de 25 Mo. Elle n'écrit ni sur la forge ni sur
ngkarst. Elle a besoin de l'image locale `thkit:local`.

```sh
just image
cargo xtask compile-check ~/src/archive.cds74.org/SCASSE/sous-dine
cargo xtask compile-check <dépôt> --only zone-5 --exclude old
```

Sur `sous-dine`, 6 projets sur 25 ne compilent pas : fichier absent, réseau non connecté, image
absente, erreur de pdfTeX ou de MetaPost. Trois d'entre eux, compilés à la main dans une copie
simple du dépôt, échouent de la même façon : ces défauts sont ceux des projets, pas de l'outil.
Relire la liste avec le développeur.

## Liens contre ngkarst : `link-init --dry-run`

Cette procédure vérifie les liens sur les dépôts du SCASSE, contre une instance de test de ngkarst.
Elle n'a pas de tâche `xtask` : elle lance l'outil lui-même. Elle écrit sur la forge et sur ngkarst
sauf avec `--dry-run`, donc commencer par `--dry-run`.

```sh
just image
export GITHUB_SERVER_URL=https://archive.cds74.org GITHUB_REPOSITORY=<propriétaire>/<dépôt d'essai>
export GITEA_TOKEN=… NGKARST_URL=https://<instance de test> NGKARST_TOKEN=ngk_…
cargo run -p thkit-cli -- link-init --repo ~/src/archive.cds74.org/SCASSE/sous-dine \
  --docker-image thkit:local --dry-run
```

Relire le rapport avec le développeur : compter les liens sûrs, les attentes et les erreurs. Pour le
contrôle complet, sur un dépôt d'essai et une preview de ngkarst :

1. `link-init` crée l'issue de suivi et les dossiers des liens sûrs.
2. Changer la cavité d'une ligne dans l'issue, puis lancer `link-update` : le dossier change de
   cavité.
3. Cocher « Do not publish » : `link-update` supprime le dossier.
4. Renommer un `thconfig` avec `git mv`, commiter, lancer `link-update` : le dossier garde son
   contenu et la ligne garde son lien.
5. Relancer `link-update` : aucune écriture.

## Publication contre ngkarst : `therion-update --dry-run`

Cette procédure vérifie la publication sur un dépôt d'essai et une preview de ngkarst. Elle écrit
sur la forge et sur ngkarst sauf avec `--dry-run`. Faire d'abord `link-init` et `link-update` sur
le dépôt d'essai : un projet se publie seulement s'il a un lien.

```sh
cargo run -p thkit-cli -- therion-update --repo <dépôt d'essai> --docker-image thkit:local \
  --all --dry-run
```

Le rapport liste, par projet, les documents qu'un passage déposerait, ceux qu'il écarterait et le
nombre de documents qu'il supprimerait. Pour le contrôle complet :

1. `therion-update --all` dépose les sorties dans les dossiers et écrit le commentaire de rapport
   sur l'issue de suivi.
2. Relancer `therion-update --all` : les documents sont remplacés, le dossier garde son uuid, et
   il n'y a pas de doublon.
3. Un PDF de plus de 25 Mo est écarté et cité dans le rapport.
4. Casser un `thconfig` (une inclusion absente), commiter, lancer `therion-update` : le dossier
   garde ses anciens documents, le rapport porte l'extrait du journal, la commande sort avec le
   code 1 et le dernier commit publié (ligne `Last published commit:`) ne bouge pas.
5. `check-pr --pr <n> --dry-run` : le rapport montre un `.xvi` périmé quand on change un fichier
   de données sans recompiler le dessin versionné.
