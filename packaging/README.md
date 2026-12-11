# Packaging and releases

| File | Used by |
|---|---|
| `awake.desktop` | every package, `install.sh` and the tray's "Start at login" (embedded in the binary) |
| `io.github.oabdallat.awake.metainfo.xml` | the RPM and `.deb`: the app's standard AppStream description |
| `awake.yml` | the RPM and `.deb`: the AppStream catalog that Discover and App Center read; keep its texts in sync with the metainfo |
| `awake.spec` | the Fedora RPM (COPR); `@VERSION@` is filled in from `Cargo.toml` |
| `../.copr/Makefile` | COPR: builds the source RPM with the crates vendored, so the RPM build runs offline |
| `../.github/workflows/release.yml` | GitHub releases: `.deb` and tarball with a static (musl) binary |
| `[package.metadata.deb]` in `../Cargo.toml` | the `.deb` (`cargo deb`) |

## Making a release
1. Bump `version` in `Cargo.toml`, run `cargo build` (updates `Cargo.lock`), commit.
2. `git tag v0.2.0 && git push --tags`

The workflow then publishes the `.deb`, the tarball and `SHA256SUMS` as a GitHub release, and COPR
rebuilds the RPM (once the webhook below is set up).

## One-time COPR setup
1. Sign in at <https://copr.fedorainfracloud.org> with a Fedora account
   (create one at <https://accounts.fedoraproject.org>).
2. **New project** → name `awake`. Under chroots, tick the `fedora-*-x86_64` and `fedora-*-aarch64`
   entries for the current releases and rawhide. Leave "internet access during builds" off; it isn't needed.
3. In the project, **Packages → New package → SCM**:
   - Package name `awake`, clone URL `https://github.com/oabdallat/awake`
   - Build SRPM with: **make srpm**
   - Tick **Auto-rebuild**
4. **Settings → Integrations** shows a GitHub webhook URL. Add it in the GitHub repo under
   **Settings → Webhooks** (content type `application/json`, "Just the push event").
5. Start the first build with **Rebuild** on the package.

Users then install with `sudo dnf copr enable oabdallat/awake && sudo dnf install awake`.

## Test locally
```bash
make -f .copr/Makefile srpm                                  # → target/srpm/*.src.rpm
rpmbuild --rebuild --nodeps target/srpm/*.src.rpm            # binary RPM (needs Fedora's cargo, or --nodeps)
cargo build --release --target x86_64-unknown-linux-musl && cargo deb --no-build --target x86_64-unknown-linux-musl
```
