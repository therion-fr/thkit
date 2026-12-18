# Release a version

A version applies to all the workspace: the library, the binary and the Docker image.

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
