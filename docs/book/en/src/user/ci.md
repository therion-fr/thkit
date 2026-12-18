# The image in the CI of a survey repository

The image `archive.cds74.org/cds74/thkit` holds what the CI of a Therion survey repository needs:

| Program | Version |
|---|---|
| `therion` | 6.4.1, built from the sources of the tag `v6.4.1` |
| MetaPost and pdfTeX | those of Debian 13 (trixie), for the PDF maps |
| `git` | that of Debian 13 |
| `git-lfs` | that of Debian 13, for the images that the repository keeps in Git LFS |
| `node` | 24, to run JavaScript actions such as `actions/checkout` |
| `thkit` | the version of the image tag |

## Tags

| Tag | Content |
|---|---|
| `X.Y.Z` | the release `vX.Y.Z` of thkit |
| `latest` | the latest release |
| `main` | the main branch of thkit, rebuilt on each change: for trials only |

Pin a release (`X.Y.Z`) in the workflows of a survey repository.

## A job that runs in the image

The forge `archive.cds74.org` asks for a login on every read, the registry included. A job thus
reads the image with the credentials of an account of the forge, kept as two secrets of the
survey repository (or of its organisation): `REGISTRY_USER` and `REGISTRY_TOKEN`, a token with the
`read:package` scope.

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

`actions/checkout` runs inside the image, with its `node`. Therion writes its outputs next to the
`thconfig`, as on a workstation.

## Run the image on a workstation

```sh
docker login archive.cds74.org
docker run --rm -v "$PWD":/work -w /work archive.cds74.org/cds74/thkit:0.1.0 therion thconfig
```

The outputs belong to `root`: add `--user "$(id -u):$(id -g)"` to keep them yours.
