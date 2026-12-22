# `thkit link-init` et `thkit link-update` : lier chaque projet à une cavité

Un **lien** attache un projet Therion (un `thconfig`) à une cavité de ngkarst. L'issue de suivi du
dépôt garde les liens et fait foi. Sur ngkarst, un lien apparaît comme un **dossier** de la
cavité : le dossier est verrouillé, et il reçoit les sorties de Therion.

- `thkit link-init` propose une cavité pour chaque projet qui n'a pas de lien.
- `thkit link-update` applique l'issue à ngkarst.

Les deux commandes ont besoin de l'environnement de la CI : `GITHUB_SERVER_URL`,
`GITHUB_REPOSITORY`, `GITEA_TOKEN`, `NGKARST_TOKEN`, et l'adresse de ngkarst dans `NGKARST_URL` ou
dans `.thkit.toml`.

Faire de `GITEA_TOKEN` le jeton d'un compte de service dédié, avec les portées `write:issue` et
`read:user`, et donner au compte l'accès en écriture au dépôt. Gitea refuse un secret dont le nom
commence par `GITEA_` : garder le jeton sous le nom `THKIT_GITEA_TOKEN`, et le passer au job sous
le nom `GITEA_TOKEN` (les exemples de [la publication](publish.md) le font). thkit lit seulement
l'issue de suivi que ce compte a écrite. Une issue avec le même marqueur, écrite par un autre
compte, est ignorée : personne d'autre ne peut piloter `link-update`. Si une personne a écrit
l'issue avant, la fermer : le premier passage de `link-init` en crée une nouvelle.

thkit accepte une adresse de `.thkit.toml` dans deux cas seulement : elle utilise `https` et son
hôte est dans `NGKARST_TRUSTED_HOSTS` (noms séparés par des virgules, posés dans la CI et jamais
dans le dépôt), ou elle utilise `http` sur l'adresse de bouclage. Une pull request peut changer ce
fichier, et le jeton ne doit pas partir vers un autre hôte.

Lancer d'abord chaque commande avec `--dry-run`. Elle lit, décide et rend compte. Elle n'écrit rien
dans l'issue et rien sur ngkarst.

```sh
thkit link-init --dry-run
thkit link-init
thkit link-update --dry-run
thkit link-update
```

`link-init` prend `--language fr|en` pour choisir la langue de l'issue de suivi qu'il ouvre. Par
défaut, la langue est la clé `language` de la section `[tracking]` de `.thkit.toml`, sinon le
français. Voir [`thkit status`](status.md) pour le détail.

Les commandes prennent `--repo path` pour lire un autre dépôt. Pour lire les entrées d'un projet,
elles lancent Therion : `--therion path` nomme le programme, et `--docker-image image` lance le
Therion d'une image Docker.

## Comment `link-init` choisit

`link-init` examine chaque projet qui a un export actif et pas de lien. Il utilise trois indices :

1. le nom du dossier du `thconfig` (le dossier parent si le premier nom ne dit rien) ;
2. les noms des fichiers de sortie des exports ;
3. les entrées du projet, que Therion exporte en WGS 84, comparées aux entrées de ngkarst à moins
   de 100 m.

Un projet sans système de coordonnées (ni `cs` ni `fix`) ne donne aucune entrée : Therion ne peut
pas exporter une position. `link-init` affiche `no entrance: the project is not georeferenced` et
décide avec les deux autres indices. Ce n'est pas un échec de Therion.

Un nom correspond à une cavité si leurs mots sont les mêmes, sans casse, accents ni séparateurs,
et sans mots génériques comme `thconfig`, `topo`, `plan` ou `gouffre`. Un mot qui mêle lettres et
chiffres (`P9`, `A2`) est un code de cavité : deux codes différents ne correspondent jamais.

- **Une cavité qui se détache des autres :** `link-init` écrit le lien dans l'issue et crée le
  dossier. La cavité a besoin d'au moins deux sortes d'indices, dont un mot du nom ou une entrée.
  Un code comme `A2` seul ne suffit pas : le même code vu deux fois ne fait pas deux indices.
  Chaque autre candidate doit avoir une seule sorte d'indice, et deux sortes de moins que la
  cavité. Une voisine qui a seulement une entrée à moins de 100 m n'empêche pas le lien : la
  cavité qui a le nom de son dossier, le nom de son export et son entrée l'emporte.
- **Tout autre cas :** `link-init` écrit ses candidates dans l'issue, avec les indices de chacune,
  et attend un humain. Il ne crée aucun dossier.

### Déclarer la cavité dans le `thconfig`

Une ligne de commentaire du `thconfig` peut nommer sa cavité par son uuid de ngkarst. Underock
écrit cette ligne en tête du `thconfig` d'une topo neuve :

```text
# ngkarst: cavite 0b7c2a6e-2f3d-4c1b-9a8e-5d4f3c2b1a09
```

Cette déclaration passe avant les trois indices :

| Le `thconfig` déclare | `link-init` et `link-update` |
|---|---|
| une cavité de ngkarst | écrivent le lien et créent le dossier, sans lire les entrées ni lancer Therion |
| un uuid que ngkarst ne connaît pas | n'écrivent aucun lien ; le journal dit `the declared cavity … is not in ngkarst` |
| deux cavités différentes ou plus | n'écrivent aucun lien ; le journal dit `the thconfig declares … cavities` |

Sans lien, les cavités déclarées viennent en tête des propositions. Une déclaration ne remplace
jamais votre choix : une ligne qui a une cavité ou la case `Ne pas publier` cochée reste telle
quelle. La ligne doit avoir exactement cette forme ; seules la casse des mots et les espaces
peuvent changer. Une autre ligne de commentaire ne déclare rien.

## Corriger un lien

Modifier l'issue de suivi dans la forge. `link-update` lit vos modifications à son passage
suivant.

- **Poser une cavité :** écrire l'uuid, ou l'adresse de la cavité, dans la colonne `Cavité`.
- **Changer de cavité :** remplacer la valeur. `link-update` déplace le dossier avec son contenu.
- **Ne pas publier un projet :** cocher la case `Ne pas publier`. `link-update` supprime le
  dossier. Si vous décochez la case sans écrire de cavité, seul `link-init` décide de nouveau
  cette ligne.
- **Retirer une ligne :** `link-update` supprime le dossier de ce projet, puis décide de nouveau
  comme pour un nouveau projet.

Ne pas modifier la colonne `Dernier passage` : thkit l'écrit et s'en sert pour voir ce que vous
avez changé.

## Ce que fait `link-update`

| Ce qu'il trouve | Ce qu'il fait |
|---|---|
| Une ligne liée sans dossier | crée le dossier verrouillé sur la cavité |
| Une cavité différente de la cavité du dossier | déplace le dossier |
| Une ligne retirée, ou `Ne pas publier` cochée | supprime le dossier |
| Un `thconfig` renommé ou déplacé dans Git | suit le fichier : le dossier garde son contenu, la ligne son lien |
| Un `thconfig` supprimé de Git | supprime le dossier, la ligne dit `absent` |
| Une cavité que ngkarst ne connaît pas | ne fait rien, la ligne dit `cavity not found` et compte comme une erreur |
| La cellule `Cavité` d'une ligne liée vidée | supprime le dossier, puis décide comme pour un nouveau projet |
| Un `thconfig` encore dans le dépôt qui n'est plus un projet | garde le dossier, la ligne dit `not a project` |
| Un nouveau `thconfig` | décide comme `link-init` |

### Lire le journal

```text
thkit 0.1.0 (1cae70d2)
zone-5/A1/thconfig: created the folder `A1/thconfig` (2d9e…) on the cavity GSF3 (02e7…)
zone-5/A1/thconfig: warning: no clue supports the link to GSF3 (02e7…): the names of the directory and of the exports do not agree with it, the project declares no entrance; check the cavity in the tracking issue
zone-2/TDJ/cavite.thconfig: waiting for a human, 5 proposals in the tracking issue
zone-2/SD27/gen-xvi.thconfig: Therion failed at the last decision, 1 proposals in the tracking issue
26 projects: 17 linked, 0 not published, 4 waiting for a human, 2 no candidate, 1 no export, 2 Therion fails, 0 in error
tracking issue #2: updated
```

Le journal nomme chaque action une fois qu'elle est faite, et chaque projet qui n'a pas de lien,
avec la raison. Chaque projet compte dans un seul total. `Therion fails` n'est pas une erreur : le
projet ne compile pas, donc `link-init` ne peut pas lire ses entrées et ne le lie jamais seul.

`link-update` vérifie un lien quand vous l'écrivez ou le changez. L'avertissement `no clue supports
the link` dit que la déclaration, le nom du dossier, les noms des exports et les entrées ne
désignent pas la cavité. Il n'arrête rien, et le lien peut être juste : vérifier que vous avez
copié la bonne cavité. thkit le dit une seule fois.

`link-update` vérifie les lignes qui ont changé, et les fichiers que Git a changés depuis le
dernier commit traité. `--all` vérifie toutes les lignes, et lit toujours les renommages dans Git.
Un deuxième passage sans changement n'écrit rien. La CI doit récupérer tout l'historique du dépôt :
avec un clone superficiel qui n'a pas le dernier commit traité, `link-init` et `link-update`
s'arrêtent et le demandent.

Lancer les commandes depuis la branche par défaut seulement, et lancer un passage à la fois : deux
passages simultanés créent deux dossiers pour un projet, et un commit qu'une branche de pull
request a écrit dans l'issue peut ne pas être un ancêtre de la branche par défaut après un squash.

`link-init` ne répare pas une ligne qu'un premier passage a laissée en erreur : `link-update` la
répare, et `link-init` rapporte la ligne telle qu'elle est.

Si une ligne finit en erreur, les autres lignes passent quand même, la commande sort avec le
code 1, et le dernier commit traité ne bouge pas : le passage suivant vérifie de nouveau.

Ne jamais renommer un dossier ni changer son verrou sur ngkarst : thkit trouve les dossiers par leur
référence externe, de la forme `owner/repository#path/to/thconfig`, pas par leur titre.
