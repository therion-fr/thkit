# Release a version

A version applies to all the workspace: the library, the binary and the Docker image.

```mermaid
sequenceDiagram
    actor dev as Developer
    participant gitea as Gitea
    participant image as image.yaml
    participant registry as Registry
    dev->>gitea: PR chore: release X.Y.Z, version and CHANGELOG.md
    dev->>gitea: squash merge
    dev->>gitea: git push origin vX.Y.Z
    gitea->>image: tag vX.Y.Z
    image->>image: build, check, thkit -V prints X.Y.Z
    image->>registry: push sha, X.Y.Z, latest
    image->>registry: job trial in the image
    dev->>registry: docker run thkit:X.Y.Z thkit -V
```

1. Choose the version `X.Y.Z` from the titles of the commits since the previous version.
2. On a branch `tristan/enh/release-X.Y.Z`, put `X.Y.Z` in `[workspace.package]` and in the
   internal entries of `[workspace.dependencies]` of the root `Cargo.toml`.
3. Run `cargo check --workspace` to update `Cargo.lock`.
4. Generate the changelog again: `git-cliff --tag vX.Y.Z --output CHANGELOG.md`.
5. Open the PR `chore: release X.Y.Z`, then merge it with the usual workflow.
6. Tag the merge commit on `main`: `git tag -a vX.Y.Z -m "thkit X.Y.Z"`, then
   `git push origin vX.Y.Z`.
7. Follow `image.yaml` on the tag: the jobs `build` and `trial` must pass.
8. Check the published image:
   `docker run --rm archive.cds74.org/cds74/thkit:X.Y.Z thkit -V`.
