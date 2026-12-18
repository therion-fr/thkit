# thkit

Therion toolkit for cave survey repositories: a lossless parser of Therion projects, visitors of
its syntax tree, and a CI tool that compiles the Therion outputs of a survey repository and
publishes them on [ngkarst](https://archive.cds74.org/CDS74/ngkarst) through its REST API.

- User guide and developer guide: <https://therion-fr.github.io/thkit/>, in English and in French.
  Sources in `docs/book`; `just docs` builds the site into `target/book`.
- Contributing: [CONTRIBUTING.md](CONTRIBUTING.md); plan of the work:
  [docs/plan/plan-developpement.md](docs/plan/plan-developpement.md).
- Docker image for the CI of a survey repository: `archive.cds74.org/cds74/thkit`, with Therion
  6.4.1 ([user guide](docs/book/en/src/user/ci.md)).

```sh
just check   # every check of the CI
just image   # build and check the Docker image
```

## Licence

[GNU Affero General Public License v3.0 only](LICENSE) (`AGPL-3.0-only`).

## Auteur

Tristan Carel <tristan@magicsaleve.fr> est l'unique auteur de thkit. Il détient le droit d'auteur :
Copyright (C) 2026 Tristan Carel.
