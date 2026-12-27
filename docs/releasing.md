# Releasing ferrotwin

A release is a tag `v<version>` on main, on the commit that sets every crate to that version and
dates its CHANGELOG.md section, and every crate under `crates/` published to crates.io from that
tag. Apps pin the release exactly, from crates.io or the tag (docs/versioning.md).

## While working

Each PR that changes what an app sees adds its lines to CHANGELOG.md's `## [Unreleased]`, in its
group (Breaking, Added, Changed, Generated code, Platforms, Fixed, Maintainers), with the commit.
A **Breaking** entry says what the app changes. When the goldens change
(`FERROTWIN_BLESS=1 cargo test -p ferrotwin-dsl`), say how under **Generated code**. Whether a change
is breaking: docs/versioning.md's table, and `scripts/semver-check` for the Rust API.

## Making one

1. Pick the version. Breaking since the last tag (anything under **Breaking**, or
   `scripts/semver-check` failing): the next minor while 0.x (0.2.3 → 0.3.0), the next major
   from 1.0. Otherwise the next patch.
2. On an up-to-date main with a clean tree:

   ```sh
   CHECK=1 scripts/release 0.2.0   # the checks and scripts/verify, nothing changed
   scripts/release 0.2.0           # …then the version, the dated changelog, the commit and tag
   ```

   The Rust API is checked against the last tag, with cargo-semver-checks (`cargo binstall
   cargo-semver-checks`; the script stops first without it). The first release has no tag before
   it: name the commit, `SEMVER_BASE=b9b24ba scripts/release 0.2.0` (main's untagged 0.1.0), in
   both commands.

   It checks the branch, the clean tree, that the tag is new and after the last one, that every
   crate takes the workspace's version, that `[Unreleased]` has entries and no **Breaking**
   group in a non-breaking release; sets `[workspace.package] version` (and Cargo.lock);
   sets the version an app writes in the docs and the crates' READMEs (not in this file);
   moves `[Unreleased]` to `## [0.2.0] - <date>`; runs `scripts/verify` (the tests and goldens,
   the editor check, the Linux Swift check, every example's Gradle build, the semver check
   against the last tag); then commits `Release v0.5.0` and tags it, with the changelog
   section as the tag's message.
3. What the script can't run, before pushing:
   - the real apps on ferrotwin moved to the release's commit in their own repositories, with their
     checks and flows run there, when the release changes what an app sees;
   - `scripts/ui-diff base <last tag>` for examples/gallery's states, when the release changes
     visuals;
   - `scripts/verify ios` (every example and `ferrotwin new`'s app built for the simulator): CI's
     ios workflow runs it on each push to main, so check that its run on the commit you release
     from passed (or start it by hand on a branch). Simulator flows still need a Mac.
4. Push: `git push origin main v0.6.0` (the script prints it). CI runs on main.
5. Publish, on the tag: `git switch --detach v0.6.0`, then `DRY_RUN=1 scripts/publish 0.6.0`
   (`cargo publish --workspace --dry-run` over `crates/`: each crate packaged and built from its
   package, nothing uploaded, no token), then `NO_VERIFY=1 CARGO_REGISTRY_TOKEN=… scripts/publish
   0.6.0`, which uploads them one at a time, each after the crates it depends on. Crates already up
   at that version are skipped, so after a failure run it again (one is cargo giving up waiting for
   crates.io's index to show the crate before: the next crate then can't find it). crates.io limits how fast new
   crates (a first version) go up, past a few at once one every several minutes; the script waits
   and tries again, so a release that adds many new crates takes hours, while the docs on main
   already name it. Ask help@crates.io for a raise beforehand to skip that. The token needs the
   publish-new and publish-update scopes.
6. Check the release from outside: `cargo install --locked ferrotwin-cli --version =0.6.0`, then
   `ferrotwin new` a scratch app (it pins `=0.6.0` from crates.io), `ferrotwin doctor` and
   `ferrotwin build android`.

A mistake in a pushed tag isn't fixed by moving the tag (apps' lock files record its commit), nor
in a published crate (crates.io never replaces a version; `cargo yank` only stops new lock files
from choosing it): make the next patch release.

## A patch for an older release

Branch from the tag (`git switch -c release-0.5 v0.5.0`), fix, add the changelog entry, then
`RELEASE_BRANCH=release-0.5 scripts/release 0.2.1`, push the branch and tag, publish it from the
tag (`scripts/publish`, step 5), and carry the fix to main.
