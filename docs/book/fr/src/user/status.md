# `thkit status` : ce que thkit voit dans un dépôt

`thkit status` affiche ce que thkit lit dans un dépôt de topographies : les projets Therion, leurs
fichiers et leurs exports, et l'issue de suivi sur la forge. La commande ne change rien : ni un
fichier, ni l'issue.

```sh
thkit status              # the repository of the current folder
thkit status --repo path  # another repository
```

## Projets

thkit prend pour projet chaque fichier qui déclare au moins un `source` et qu'aucun autre fichier
ne charge :

- un fichier nommé `thconfig`, `thconfig…` (`thconfig.1`, `thconfigpdc`), `….thconfig`,
  `….thcfg` ou `….thc` ;
- un fichier sans extension, de moins de 1 Mio, avec une commande `source` (`Moussiere`).

Un candidat qu'un autre candidat charge par `input` est un fragment (une mise en page partagée,
par exemple). Un candidat sans aucun `source` est aussi un fragment. Une copie de sauvegarde n'est
jamais un candidat : son nom finit par `.old`, `.bak`, `.orig`, `~`, ` copy`, ` - Copie` ou
` - Copy`, ou commence par `Copie de ` ou `Copy of `.

Pour chaque projet, thkit suit `input`, `source` et `import` comme Therion 6.4.1, et liste :

- les exports, avec le fichier de sortie (le nom par défaut de Therion si `-o` manque) ;
- les fichiers que Therion lit, `therion.ini` du dossier du `thconfig` compris ;
- les inclusions qu'il ne trouve pas, avec les chemins qu'il a essayés ;
- les avertissements : un fichier qu'il ne peut pas lire, une inclusion récursive, un encodage
  inconnu.

Therion tourne depuis le dossier du `thconfig` : thkit résout les chemins de la même façon.

## Exemple

```text
repository: /home/me/survey
ngkarst: https://scasse.ngkarst.example (.thkit.toml)
projects: 1, fragments: 1
  fragment layout.thconfig

zone/P9/cavite.thconfig
  exports: 2
    map plan pdf -> zone/p9.pdf
    model loch -> zone/P9/cave.lox (default name)
  files: 3
    zone/P9/cavite.thconfig
    layout.thconfig
    zone/P9/cavite.th
  missing: 1
    zone/P9/cavite.th:1: `data/gone` not found
      tried zone/P9/data/gone
      tried zone/P9/data/gone.th
      tried zone/P9/data/gone.th2

tracking issue: #12 https://archive.cds74.org/scasse/survey/issues/12
  links: 1
    zone/P9/cavite.thconfig: cavity 0b7c2a6e-2f3d-4c1b-9a8e-5d4f3c2b1a09, published, last run: ok
  proposals: 0
  last processed commit: 3f2a9c1
```

## Configuration : `.thkit.toml`

Le fichier `.thkit.toml`, à la racine du dépôt, est facultatif. Une clé inconnue arrête thkit avec
un message qui la nomme.

```toml
[ngkarst]
# Address of the ngkarst instance of the organisation.
url = "https://scasse.ngkarst.example"

[scan]
# Folders, relative to the root, that thkit does not read.
exclude = ["old", "drafts"]

[tracking]
# Language of the tracking issue that thkit opens: "fr" (default) or "en".
language = "fr"
```

## Environnement

| Variable | Usage |
|---|---|
| `NGKARST_URL` | adresse de ngkarst ; elle l'emporte sur `[ngkarst] url` |
| `NGKARST_TRUSTED_HOSTS` | hôtes que `.thkit.toml` peut donner en `https`, séparés par des virgules |
| `NGKARST_TOKEN` | jeton du compte de service de ngkarst (`link-init`, `link-update`) |
| `GITHUB_SERVER_URL` | adresse de la forge, posée par la CI |
| `GITHUB_REPOSITORY` | `propriétaire/nom` du dépôt, posé par la CI |
| `GITEA_TOKEN` | jeton de la forge, pour lire l'issue de suivi (`link-init` et `link-update` l'écrivent aussi) |

Sans `GITHUB_SERVER_URL`, `GITHUB_REPOSITORY` ou `GITEA_TOKEN`, `thkit status` ne lit pas l'issue
de suivi et dit quelle variable manque. thkit n'affiche jamais un jeton.

## L'issue de suivi

L'issue de suivi est le seul endroit où un humain lie un projet à une cavité de ngkarst. thkit la
trouve par un marqueur invisible dans son texte, pas par son titre. Le titre est `thkit : liens
entre projets Therion et ngkarst` en français, et `thkit: links between Therion projects and
ngkarst` en anglais.

| Section (anglais) | Section (français) | Contenu |
|---|---|---|
| `## Links` | `## Liens` | une ligne par projet : la cavité (son UUID ou son adresse sur ngkarst), la case `Ne pas publier`, le dernier passage |
| `## Proposals` | `## Propositions` | les cavités que thkit propose ; pour en accepter une, écrire sa cavité dans la ligne de `## Liens` |
| `## State` | `## État` | le dernier commit que thkit a traité |

Les colonnes de la table sont `thconfig`, `Cavité`, `Ne pas publier` et `Dernier passage` en
français, et `thconfig`, `Cavity`, `Do not publish` et `Last run` en anglais. La suite de ce guide
utilise les noms français.

thkit ouvre l'issue en français. Pour l'ouvrir en anglais, poser `language = "en"` dans la section
`[tracking]` de `.thkit.toml`, ou donner `--language en` à `thkit link-init`. L'option l'emporte
sur la clé. La langue compte seulement quand thkit ouvre l'issue : une issue qui existe garde sa
langue, et thkit la lit et l'écrit dans cette langue. Pour changer la langue d'une issue, la
fermer et relancer `thkit link-init`. Les mots de la colonne du dernier passage (`ok`, `waiting`,
`absent`) restent les mêmes dans les deux langues.

Modifier à la main la cavité et la case `Ne pas publier` : thkit garde ces cellules. thkit écrit
les autres cellules, ajoute une ligne pour un nouveau projet et marque `absent` la ligne d'un
projet disparu. Si thkit ne peut pas lire une section, il s'arrête et donne l'adresse de l'issue.

## Codes de sortie

| Code | Sens |
|---|---|
| 0 | succès |
| 1 | erreur : configuration, lecture du dépôt, forge, issue de suivi |
| 2 | erreur d'usage de la ligne de commande |
