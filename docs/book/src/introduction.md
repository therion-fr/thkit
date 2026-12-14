# thkit

thkit is a Therion toolkit for cave survey repositories. It has three parts:

- `thkit-parser`, a lossless parser of Therion projects, with visitors of its syntax tree;
- `thkit`, a command-line tool that runs in the CI of a survey repository: it compiles the Therion
  outputs that a change touches and publishes them on ngkarst through its REST API;
- a Docker image, `archive.cds74.org/cds74/thkit`, with Therion 6.4.1, MetaPost, pdfTeX, Node.js,
  git and `thkit`, in which the CI job runs.

The repository is at <https://archive.cds74.org/CDS74/thkit>, under the GNU Affero General Public
License v3.0 only. The user guide is in English; the developer guide (« Guide développeur ») is in
French.

The commands of the tool arrive with the next issues: this version only provides the image, whose
use the user guide describes.
