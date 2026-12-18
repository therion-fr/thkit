# Intégration continue et image Docker

La CI tourne sur la forge `archive.cds74.org` (Gitea Actions). Ses workflows sont dans
`.gitea/workflows/`.

| Workflow | Déclencheur | Rôle |
|---|---|---|
| `ci.yaml` | push sur `main`, PR | jobs `lint`, `hygiene` et `test` : les contrôles de `just check` |
| `image.yaml` | PR qui touche l'image ou le code, push sur `main`, étiquette `v*` | construit, contrôle et publie l'image Docker |
| `claude-review.yaml` | demande de revue au compte `claude` | revue de la PR par l'action de CDS74/revue-claude |

La protection de `main` exige les jobs `lint`, `hygiene` et `test` au vert sur la PR, et une
approbation de `claude`. Un nouveau push retire l'approbation.

## Le runner

Le runner de l'instance tourne sur vps3 (rôle `gitearunner` de CDS74/cds74-ansible). Il offre
l'étiquette `ubuntu-latest`, servie par l'image `gitea/runner-images:ubuntu-latest`. Cette image a
`git`, `curl`, Node.js et le client Docker, mais pas Rust. Un job pilote le démon Docker de vps3.

## Les jobs Rust

Chaque job de `ci.yaml` lance `.gitea/install-rust.sh` :

1. Le script installe `rustup`, puis la toolchain de `rust-toolchain.toml`.
2. Il installe par `cargo-binstall` les outils de la variable `TOOLS`, s'ils manquent ou si leur
   version diffère.

Les versions des outils sont dans l'en-tête de `ci.yaml`, avec une annotation `# renovate:`.
`actions/cache` garde `~/.rustup`, `~/.cargo/bin` et `target/` d'un run à l'autre.

## La campagne du parseur

Le job `test` lance aussi la campagne du parseur sur les exemples de Therion (`just samples`) :

1. `tools/therion-samples.sh` télécharge l'archive de Therion à la version du `Dockerfile`, vérifie
   son SHA-256 et en extrait le dossier `samples/` dans `target/therion`.
2. `cargo xtask parse-check target/therion/samples --strict` lit chaque fichier des projets et le
   réécrit. Un fichier qui change ou un diagnostic d'erreur fait échouer le job.

L'archive reste dans `target/therion` : le cache de `target/` évite un nouveau téléchargement.

## L'image Docker

Le `Dockerfile` construit l'image en quatre étapes :

| Étape | Contenu |
|---|---|
| `therion` | Therion 6.4.1 compilé depuis l'archive de l'étiquette `v6.4.1`, somme SHA-256 vérifiée |
| `thkit` | le binaire `thkit`, compilé par l'image Rust de la version de `rust-toolchain.toml` |
| `node` | le binaire `node` de l'image `node:24-trixie-slim` |
| finale | Debian 13, MetaPost, pdfTeX, bibliothèques de Therion, `git`, `git-lfs`, puis les trois binaires |

```mermaid
flowchart LR
    debian["debian:trixie-slim"] --> therion["therion<br>Therion 6.4.1 de l'étiquette v6.4.1"]
    rust["rust, version de rust-toolchain.toml"] --> thkit["thkit<br>cargo build --release"]
    node["node:24-trixie-slim"] --> nodejs["node"]
    debian --> final["image finale<br>MetaPost, pdfTeX, git, git-lfs"]
    therion -- "therion" --> final
    thkit -- "thkit" --> final
    nodejs -- "node" --> final
```

La recette de Therion est celle de l'image `ngkarst-therion` de CDS74/ngkarst
(`apps/therion/Dockerfile`). La version de Therion de l'argument `THERION_VERSION` doit être celle
du parseur, `thkit_parser::THERION_VERSION` : le test de `cargo xtask therion-version` le vérifie.
Les images de base sont épinglées par leur digest.

`tools/image-check.sh <image>` contrôle une image : `therion`, `thkit`, `node`, `git` et
`git lfs` répondent, et Therion compile l'exemple `samples/basics` de ses sources en deux cartes
PDF. `just image` construit l'image `thkit:local` et lance ce contrôle.

L'argument `THKIT_REVISION` du `Dockerfile` reçoit le commit de thkit. `image.yaml` et `just image`
le passent. Les commandes `link-init`, `link-update` et `therion-update` affichent ses huit premiers
caractères en tête de leur journal : l'image `main` garde la version de la dernière publication, et
seul le commit distingue deux constructions. `thkit -V` ne l'affiche pas : `image.yaml` compare sa
sortie exacte à l'étiquette de version.

### Node.js dans l'image

Un job qui tourne dans l'image (`container:`) exécute les actions JavaScript, comme
`actions/checkout`, avec le `node` du conteneur du job. Sans Node.js, `actions/checkout` échoue,
et le job doit cloner le dépôt par `git`, avec un jeton. Décision : l'image porte Node.js 24,
celui de l'image du runner. Un dépôt de topographies garde ainsi le `actions/checkout` usuel.

### Publication

`image.yaml` publie l'image dans le registre de la forge, sous `archive.cds74.org/cds74/thkit` :

| Évènement | Étiquettes poussées |
|---|---|
| push sur `main` | `<sha>`, `main` |
| étiquette `vX.Y.Z` | `<sha>`, `X.Y.Z`, `latest` |
| PR | aucune : construction et contrôle seulement |

Sur une étiquette, le job vérifie que `thkit -V` affiche `thkit X.Y.Z`. Après chaque publication, le
job `trial` tourne dans l'image publiée, comme le job d'un dépôt de topographies : il lit l'image
avec l'identifiant du registre, fait un `actions/checkout`, puis compile l'exemple de Therion.

Le dépôt lit l'identifiant du registre dans deux secrets d'Actions, `REGISTRY_USER` et
`REGISTRY_TOKEN`. Le play `forge.yml` de CDS74/cds74-ansible les pose, avec le compte de registre
de ngkarst (`vault_ngkarst_registre_utilisateur`, `vault_ngkarst_registre_jeton`).

## Le livre en ligne

La version de `main` du livre est en ligne à <https://therion-fr.github.io/thkit/>, sans compte.

1. Gitea pousse le dépôt vers le miroir GitHub `therion-fr/thkit` à chaque commit, et toutes les
   8 h (miroir push, réglages du dépôt). Le miroir porte toutes les branches et les étiquettes.
2. Sur le miroir, `.github/workflows/pages.yaml` tourne à chaque push sur `main`. Il installe
   mdBook et mdbook-mermaid aux versions de `ci.yaml`, lance `tools/book-parity.py` et
   `tools/book-build.sh`, puis publie le site sur GitHub Pages.
3. Le pied de chaque page donne le commit de la construction, avec son lien vers le miroir.

Gitea Actions lit `.gitea/workflows` et ne lance jamais `.github/workflows`. Le miroir n'a ni
issues ni PR : tout le travail se fait sur Gitea.

Le miroir s'authentifie par un jeton GitHub à grain fin, limité à `therion-fr/thkit` : contenu et
workflows en écriture. Le jeton reste dans les réglages du miroir de Gitea, jamais dans le dépôt.
Il expire le 2027-12-19. Avant cette date, créer un nouveau jeton et le mettre dans le miroir :
sinon, le site ne suit plus `main`.
