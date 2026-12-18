# Publier une version

Une version vaut pour tout le workspace : la bibliothèque, le binaire et l'image Docker.

```mermaid
sequenceDiagram
    actor dev as Développeur
    participant gitea as Gitea
    participant image as image.yaml
    participant registry as Registre
    dev->>gitea: PR chore: release X.Y.Z, version et CHANGELOG.md
    dev->>gitea: fusion par squash
    dev->>gitea: git push origin vX.Y.Z
    gitea->>image: étiquette vX.Y.Z
    image->>image: construction, contrôle, thkit -V affiche X.Y.Z
    image->>registry: push sha, X.Y.Z, latest
    image->>registry: job trial dans l'image
    dev->>registry: docker run thkit:X.Y.Z thkit -V
```

1. Choisir la version `X.Y.Z` selon les titres des commits depuis la version précédente.
2. Sur une branche `tristan/enh/release-X.Y.Z`, mettre `X.Y.Z` dans `[workspace.package]` et dans
   les entrées internes de `[workspace.dependencies]` du `Cargo.toml` racine.
3. Lancer `cargo check --workspace` pour mettre à jour `Cargo.lock`.
4. Régénérer le journal : `git-cliff --tag vX.Y.Z --output CHANGELOG.md`.
5. Ouvrir la PR `chore: release X.Y.Z`, puis la fusionner selon le flux habituel.
6. Étiqueter le commit de fusion sur `main` : `git tag -a vX.Y.Z -m "thkit X.Y.Z"`, puis
   `git push origin vX.Y.Z`.
7. Suivre `image.yaml` sur l'étiquette : les jobs `build` et `trial` doivent passer.
8. Vérifier l'image publiée :
   `docker run --rm archive.cds74.org/cds74/thkit:X.Y.Z thkit -V`.
