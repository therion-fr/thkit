# L'image dans la CI d'un dépôt de topographies

L'image `archive.cds74.org/cds74/thkit` contient ce dont la CI d'un dépôt de topographies Therion
a besoin :

| Programme | Version |
|---|---|
| `therion` | 6.4.1, compilé depuis les sources de l'étiquette `v6.4.1` |
| MetaPost et pdfTeX | ceux de Debian 13 (trixie), pour les cartes PDF |
| `git` | celui de Debian 13 |
| `git-lfs` | celui de Debian 13, pour les images que le dépôt garde dans Git LFS |
| `node` | 24, pour exécuter les actions JavaScript comme `actions/checkout` |
| `thkit` | la version de l'étiquette de l'image |

## Étiquettes

| Étiquette | Contenu |
|---|---|
| `X.Y.Z` | la version `vX.Y.Z` de thkit |
| `latest` | la dernière version |
| `main` | la branche principale de thkit, reconstruite à chaque changement : pour les essais seulement |

Épingler une version (`X.Y.Z`) dans les workflows d'un dépôt de topographies.

## Un job qui tourne dans l'image

La forge `archive.cds74.org` demande une connexion à chaque lecture, registre compris. Un job lit
donc l'image avec l'identifiant d'un compte de la forge. Cet identifiant est gardé dans deux
secrets du dépôt de topographies (ou de son organisation) : `REGISTRY_USER` et `REGISTRY_TOKEN`,
un jeton de portée `read:package`.

```yaml
name: Therion
on:
  push:
    branches: [main]
  pull_request:

jobs:
  compile:
    runs-on: ubuntu-latest
    container:
      image: archive.cds74.org/cds74/thkit:0.1.0
      credentials:
        username: ${{ secrets.REGISTRY_USER }}
        password: ${{ secrets.REGISTRY_TOKEN }}
    steps:
      - uses: actions/checkout@v7
      - name: Compile the cave
        run: |
          cd caves/my-cave
          therion thconfig
```

`actions/checkout` tourne dans l'image, avec son `node`. Therion écrit ses sorties à côté du
`thconfig`, comme sur un poste de travail.

## Lancer l'image sur un poste de travail

```sh
docker login archive.cds74.org
docker run --rm -v "$PWD":/work -w /work archive.cds74.org/cds74/thkit:0.1.0 therion thconfig
```

Les sorties appartiennent à `root` : ajouter `--user "$(id -u):$(id -g)"` pour les garder à votre
nom.
