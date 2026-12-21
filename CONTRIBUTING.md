# Contributing to ferrotwin

This page covers working on ferrotwin itself: the compiler, the runtime, the CLI and the
capabilities. To build an app with ferrotwin, start with
[docs/getting-started.md](docs/getting-started.md). To add a capability, start with
[docs/contributing/](docs/contributing/README.md), which has a spec for each missing one.

Read these first: [docs/how-it-works.md](docs/how-it-works.md) ("How it works" and "The pipeline"),
[docs/opinions.md](docs/opinions.md) (the rules ferrotwin enforces on purpose),
[docs/versioning.md](docs/versioning.md) (what's public and what counts as breaking) and
[docs/decisions.md](docs/decisions.md) (what the owner has decided, and why).

## The repository

| Path | What |
|---|---|
| `crates/ferrotwin-dsl` | The view language: parser (`ast.rs`), checker (`check.rs`), attribute table (`attributes.rs`), lowering (`lower.rs`), the emitters (`rust.rs` for the model, `kotlin.rs` for Compose, `swift.rs` for SwiftUI), theme, i18n, and the generated reference (`reference.rs`). Its tests hold most of ferrotwin's behaviour. |
| `crates/ferrotwin-macros` | `screen!` and `components!`: the proc macro, which calls ferrotwin-dsl. |
| `crates/ferrotwin` | The runtime: Rust (`src/`: navigation, tasks, platform, i18n, the canvas), Kotlin (`android/kotlin/dev/ferrotwin/runtime/`) and Swift (`ios/`). `src/view.rs` is generated, for the editor. |
| `crates/ferrotwin-cli` | The `ferrotwin` command: project discovery (`project.rs`), the Gradle project (`android.rs`), the XcodeGen project (`ios.rs`), running and signing on iOS (`ios_ship.rs`), `doctor.rs`, `bench/`, `new.rs` and its `templates/`. |
| `crates/ferrotwin-<name>` | The seven capabilities: links, notifications, contacts, photos, haptics, http, posthog. |
| `examples/*` | Apps on ferrotwin, taken by path. The gallery uses every element, attribute and keyword, and is what `scripts/ui-diff` compares. The others cover one area each (docs/how-it-works.md, "Layout"). |
| `scripts/` | `verify` (the checks), `release`, `semver-check`, `swift-check-linux`, `editor-check`, `ui-diff` and its helpers, `bench-*`. Each script's header says what it does. |
| `docs/` | The guides. `reference/elements.md` is generated. `spikes/` holds the networking, lists and async write-ups, and `comparisons/` the measured comparisons between commits. |

Apps on ferrotwin live in their own repositories, each pinning a ferrotwin commit.

## Building and checking

The toolchain is pinned in [mise.toml](mise.toml): `mise install` in the checkout, then the Android
SDK packages from docs/getting-started.md. Run cargo, adb and the scripts from the checkout, where
mise puts the tools on the PATH. `cargo run -p ferrotwin-cli -- <command> --app examples/<name>` is
the CLI built from your tree. An app outside the repository can use your tree too:
`ferrotwin new <dir> --path <this checkout>`.

**`scripts/verify`** runs the checks in stages. CI, a release (`scripts/release`) and you all run
the same thing:

| Stage | What |
|---|---|
| `rust` | `cargo test --workspace --locked`: the checker, emitters, goldens, the gallery's coverage, the generated reference, every example's model tests, and `ferrotwin new`'s app |
| `clippy` | `cargo clippy --workspace --all-targets` with every warning an error; the lints the workspace allows are in Cargo.toml's `[workspace.lints]` |
| `editor` | `scripts/editor-check`: starts rust-analyzer on the gallery and checks its hover, go to definition and completion inside `view { }` (decision D2) |
| `swift` | `scripts/swift-check-linux`: every example's Swift parsed, and the bindings and stores typechecked in Swift 5 and 6 modes (swiftc, or docker's swift image) |
| `android` | every example, and `ferrotwin new`'s app, built with Gradle for x86_64 |
| `semver` | `scripts/semver-check`: the Rust API of the runtime and the capabilities against the last release tag |
| `ios` | every example, and `ferrotwin new`'s app, built for the simulator; on a Mac only |

```sh
CARGO_INCREMENTAL=0 scripts/verify rust clippy editor swift android   # what CI runs, without semver
scripts/verify ios                                                    # on a Mac
```

**CI** (`.github/workflows/ci.yml`) runs `rust clippy editor swift`, then `semver-check` as advice, then
`android`, on a self-hosted runner. Pushes that only change docs don't run it. **iOS CI**
(`.github/workflows/ios.yml`) builds every example and `ferrotwin new`'s app for the simulator on
GitHub's macOS runners, on main and on PRs with the `ios` label: add it when you touch Swift, the
iOS project or a crate's `ios/`.

**Goldens.** Every example's generated Compose and SwiftUI is checked in under
`crates/ferrotwin-dsl/tests/golden/examples/<app>/`, so a change to an emitter shows as a diff of what
each app gets. After an intended change, read the diff, then bless it:

```sh
FERROTWIN_BLESS=1 cargo test -p ferrotwin-dsl
git diff crates/ferrotwin-dsl/tests/golden
```

Say why in the commit, and add a line under **Generated code** in CHANGELOG.md.
`docs/reference/elements.md` and `crates/ferrotwin/src/view.rs` are generated from the attribute table
the same way (`tests/reference.rs`), and are blessed with the same variable.

**Visual diffs.** Where pixels can change, run `scripts/ui-diff base <commit>` against the commit
you started from. It captures examples/gallery on the Android emulator in light, dark and
large-text modes, before and after, and prints a table of what changed (docs/how-it-works.md,
"Visual diffs"). Explain every difference in the PR.

**UI tests.** The examples have [Maestro](https://maestro.dev) flows in `examples/<app>/flows/`.
One file serves both platforms, with `runFlow: when: platform:` where they differ. Install the app,
then run the flows:

```sh
cargo run -q -p ferrotwin-cli -- run android --app examples/navigation --abis x86_64
maestro test examples/navigation/flows/
```

On a Mac, use `run ios`, or `cargo run -q -p ferrotwin-cli -- build ios --app examples/<app>` and
then `scripts/ios-flows examples/<app> [flow...]`: it installs that build on a simulator and runs
each flow, with a table of results. iOS CI runs it
for each example's flows (`.github/workflows/ios.yml` lists the exceptions). Each flow's header says what it proves.

**Emulators.** Start them with `-feature GuestAngle`. Without it, on a headless Linux host, the
emulator's renderer keeps about 140 MB for every app process that dies (scripts/ui-diff has the
command line).

## How code is written here

These are the conventions the code and docs already follow:

- **An error, not a fallback.** What would mean something different on the two platforms, or
  something other than what was written, fails when the crate compiles or the CLI generates.
  Nothing is dropped or guessed (docs/opinions.md). An error says what's wrong and what to write
  instead, at the span that's wrong, and lists what's accepted. `errors.rs` tests the messages.
- **One meaning on both platforms.** A new element or attribute behaves the same on Android and
  iOS, or it's an error where they can't agree. The decisions in lower.rs are made once, in the
  tree. kotlin.rs and swift.rs only spell them out (docs/how-it-works.md, "The pipeline").
- **One spelling per meaning.** No aliases. A rename keeps the old name for one breaking release,
  as an error that names the new one (docs/versioning.md, "Deprecation").
- **Tests assert behaviour.** Test names are sentences about what happens
  (`a_screen_gets_its_parameters_before_it_enters`). Model tests drive the real actions and check
  the resulting state. Capability tests install a fake platform and check what reached it.
- **Comments say why.** Doc comments on items, in full sentences, say what something is for and
  what isn't obvious (the platform quirk, the measured number). There's no rustfmt config and the
  code isn't run through rustfmt, so follow the surrounding code's wrapping and don't reformat
  code you aren't changing. That keeps diffs small and reviewable.
- **Errors in the CLI are `Result<_, String>`.** The message is for a person, with the path, the
  key or the command to run. Don't unwrap outside tests.
- **Docs are plain and short.** They use concrete examples and numbers that were measured, not
  estimated. The README has the overview, docs/ has the details, and docs/reference/elements.md is
  generated. Never hand-edit it. The docs site (https://jacobbanghart.github.io/ferrotwin/) is the
  pages book/SUMMARY.md lists, so a new reference page goes there too; `scripts/docs-site` builds
  it and fails on a broken link or anchor, and a type in prose goes in backticks
  (`Vec<String>`), as the site reads a bare `<String>` as HTML.
- **No other project's name.** ferrotwin is a framework: code, comments, docs, examples, test
  data, commit messages and PR text name no app built on it, nobody's private project, and no
  one's own machine (paths in their home directory, host names, device names). Say what the thing
  is instead: "a stand-in chat app", "an assistant", "measured on API 36". Where a real identifier
  must stay (an example that drives another app by its package name), it's the identifier alone,
  never a story about its app.
- **What an app sees goes in the CHANGELOG** under `## [Unreleased]`, in its group: Breaking,
  Added, Changed, Generated code, Platforms, Fixed, Maintainers (docs/releasing.md). A **Breaking**
  entry says what an app must change. docs/versioning.md's table decides what's breaking.

**Commit messages** start with the area, a colon, then what changed in plain words:

```
CLI: ferrotwin run ios, ferrotwin build ios --archive, [ios] signing, doctor's iOS checks
iOS adapters: check before presenting, not after; photos flow swipes from the header
docs: Image(url:) in the changelog; https: only in the opinions
examples/navigation: Maestro flows for tabs, back, links and process death
```

The body, when there is one, says why and what was measured or tried. Make small commits, one
change each, with their tests.

## Proposing a design change

[docs/decisions.md](docs/decisions.md) records each decision with a status:

- **decided**: settled, so build it as written.
- **direction**: decided in principle, with a question left. Build the decided part, and ask about
  the rest.
- **researching**: someone is finding out, so don't build on it yet.
- **open**: not discussed yet.

To change a design, open an issue or a draft PR that says what you'd change and why, with
evidence: a platform doc, a measurement, a failing case. The owner adds or updates the row in
decisions.md, and a new question starts as **open**. Build once it's **decided** or **direction**.
If the change touches one of ferrotwin's rules, edit docs/opinions.md first, as that file asks. A PR
that departs from a decision or a spec says so in its description. docs/contributing/README.md has
the same process for capability specs.

## Adding an element

An element passes through every stage of the pipeline. Picker, Segmented, Slider and DatePicker
(commit 25387a0) and `Image(url:)` (1eadffd) are complete examples to read alongside this list.

1. **The attribute table** (`crates/ferrotwin-dsl/src/attributes.rs`). Add the element's attributes,
   what each takes, which elements take it and the words that explain it. The checker, the
   reference, `ferrotwin::view` and the coverage test are all made from this table.
2. **The checker** (`check.rs`). Add the name to `ELEMENTS`, read its arguments into the checked
   tree, and give the errors for what can't mean the same on both platforms. Each error gets a
   test in `tests/errors.rs`. An Icon name it should know goes in `ICONS` (an SF Symbol and its
   Material icon).
3. **Lowering** (`lower.rs`). Decide here, once, what it takes of its parent, its defaults, what
   it reads of a row, and how it splits. Assert the tree in `tests/lower.rs`.
4. **The emitters** (`kotlin.rs`, `swift.rs`) print the lowered node, and `rust.rs` adds anything
   the model needs, like a setter for a bound value. `tests/emit.rs` checks the text.
5. **The runtime.** A control that's more than a line of Compose or SwiftUI goes in
   `crates/ferrotwin/android/kotlin/dev/ferrotwin/runtime/Twin<Name>.kt` and `crates/ferrotwin/ios/Twin<Name>.swift`,
   like `TwinInputs`. Keep the two in step.
6. **The reference.** `FERROTWIN_BLESS=1 cargo test -p ferrotwin-dsl --test reference` rewrites
   docs/reference/elements.md and `crates/ferrotwin/src/view.rs` from the table. Add the element to
   the lists in README.md and docs/how-it-works.md ("Elements").
7. **The gallery** (`examples/gallery/src/lib.rs`). Use the element with every attribute and
   keyword. `tests/coverage.rs` fails until you do, and building the gallery is what compiles
   every construct the emitters can write.
8. **The goldens.** `FERROTWIN_BLESS=1 cargo test -p ferrotwin-dsl`, after reading the diff.
9. **Flows.** Write a Maestro flow that proves it on both platforms: the gallery's `flows/`, or an
   example of its own. Prove taps, values and what TalkBack and VoiceOver read.
10. **Check it.** Run `scripts/verify rust clippy editor swift android`, `scripts/verify ios` on a Mac,
    and `scripts/ui-diff` if existing visuals could change. Add a CHANGELOG entry under **Added**.
    If an app's generated code changes, prove it on a real app too: move its pin, and run its
    checks and its flows.

## Adding a capability

[docs/contributing/capabilities.md](docs/contributing/capabilities.md) shows how a capability is
built, walking through ferrotwin-haptics file by file. It lists the rules, the CLI work some
capabilities need first (G1–G8) and the definition of done.
[docs/contributing/capabilities/](docs/contributing/capabilities/) has a spec for each missing
capability, and [docs/contributing/issues/](docs/contributing/issues/) has an issue draft for
each, with a size and labels. The share sheet is the one to start with.
