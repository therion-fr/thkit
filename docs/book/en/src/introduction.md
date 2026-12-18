# thkit

thkit is a Therion toolkit for cave survey repositories. It has three parts:

- `thkit-parser`, a lossless parser of Therion projects, and `thkit-visit`, the visitors of its
  syntax tree;
- `thkit`, a command-line tool that runs in the CI of a survey repository: it compiles the Therion
  outputs that a change touches and publishes them on ngkarst through its REST API;
- a Docker image, `archive.cds74.org/cds74/thkit`, with Therion 6.4.1, MetaPost, pdfTeX, Node.js,
  git and `thkit`, in which the CI job runs.

```mermaid
flowchart TB
    dev["Surveyor"] -- "git push, pull request" --> repo["Survey repository<br>on the forge"]
    repo -- "workflow" --> job["CI job in the image<br>Therion + thkit"]
    job -- "reads and writes<br>the tracking issue" --> repo
    job -- "deposits the outputs<br>REST API" --> ngkarst["ngkarst<br>cavities, folders"]
    thkit["Repository of thkit"] -- "image.yaml" --> registry["Registry<br>archive.cds74.org/cds74/thkit"]
    registry -- "image of the job" --> job
```

The repository is at <https://archive.cds74.org/CDS74/thkit>, under the GNU Affero General Public
License v3.0 only.

This book is in English and in French. The button `FR` of the menu bar opens the same page in
French. The version of `main` is online at <https://therion-fr.github.io/thkit/>.
