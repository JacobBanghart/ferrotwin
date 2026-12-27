# Versions, and what counts as breaking

ferrotwin is released as one unit: every crate in `crates/` (the runtime `ferrotwin`, `ferrotwin-dsl`,
`ferrotwin-macros`, the CLI `ferrotwin-cli` and each capability) has the workspace's one version, and a
release is the git tag `v<version>` on the commit that sets it, published to crates.io from that
tag (docs/releasing.md). An app takes all of its ferrotwin crates and its CLI from the same
release; `ferrotwin doctor` checks that, and `ferrotwin generate|build|run` refuses a mix.

## Pinning an app to a release

From 0.6.0, the crates are on crates.io. An app depends on a release exactly (`=`), the way the
crates depend on each other:

```toml
[dependencies]
ferrotwin = "=0.6.1"
# Each capability of the same release:
ferrotwin-links = "=0.6.1"
# ferrotwin's UniFFI, exactly (one library, one set of bindings): `ferrotwin doctor` prints it.
uniffi = "=0.33.0"
```

and installs the CLI of that release:

```sh
cargo install --locked ferrotwin-cli --version =0.6.1
```

The `=` keeps `cargo update` from moving one crate to the next patch release without the others
and the CLI. `ferrotwin doctor` says which release the app has (`ferrotwin 0.6.1: the app asks for
version =0.6.1`).

Releases before 0.6.0 are git tags only, and any release can be taken from its tag instead:

```toml
ferrotwin = { git = "https://github.com/JacobBanghart/ferrotwin", tag = "v0.6.1" }
```

with `cargo install --locked --git https://github.com/JacobBanghart/ferrotwin --tag v0.6.1
ferrotwin-cli`. Cargo.lock records the tag's commit. A `branch =` or `rev =` pin works too, but
only a release has a changelog section; `ferrotwin doctor` fails when a tag's crates carry another
version. A ferrotwin checkout as a path dependency (what the examples in this repository do) is
for working on ferrotwin itself.

## The version number

[Semantic Versioning](https://semver.org) as Cargo reads it. Before 1.0 the minor number is the
breaking one: 0.2.x → 0.3.0 may break an app, 0.2.0 → 0.2.1 may not. From 1.0 that's the major.

A release is **breaking** when an app that built and passed its tests on the previous release
can fail to build, fail its tests (unit tests or UI tests), or behave differently for its users,
without the app changing. Everything below is ferrotwin's public surface. A breaking change is
allowed in a breaking release only, and its CHANGELOG entry is under **Breaking**, says what
the app changes, and links the commit.

| Surface | Breaking | Not breaking |
|---|---|---|
| **The view language** (`screen!`: elements, attributes, keyword values, the view's arguments like `on_enter`, `for`/`if`/`List` rows, view expressions, `Native(…)`) | removing or renaming any of them; a new required attribute; an accepted program that becomes a compile error (a new reserved name, a stricter check); a different default (what an element does when the view doesn't say); a change in layout or behaviour the docs promise (docs/reference/elements.md) | a new element, attribute or keyword value; a new error for a program that was already wrong at run time; a better error message |
| **The Rust a screen generates** (`<Name>Model`, `::shared()`, `update`, `<Name>::ROUTE`, hidden expression methods' names when the app calls them) | renaming or changing a signature an app calls | new methods |
| **theme.toml** (`[spacing]`, `[radius]`, `[palette]`, `[colors]` with `dark` and `on`, `[text]`, `[defaults.X]`, `[look.name]`, `[platform]`) | removing or renaming a section or key; a key that changes meaning or unit; a new required key | a new optional key or section |
| **ferrotwin.toml** (`[app]`: `id`, `name`, `version`, `build`, `root`, `start`, `start-in-background`, `links`, `min-sdk`, `icon-background`, `android-icon-foreground`, `android-icon-background`, `orientation`; `[ios]`'s `devices`, `full-screen`, `info` and `[ios.privacy]`; `[i18n]`; `[[http.pins]]`; each capability's section) | removing or renaming a key; a new required key (a capability needing a new setting is breaking for the apps that use it) | a new optional key |
| **Test IDs** (`id:` on an element: Android's resource-id through `testTagsAsResourceId`, iOS's `accessibilityIdentifier`) and accessibility (`label:`, `value:`, the roles each element reports) | an ID that moves to another node or stops showing in the tree; a label or role an element reported before that changes; UI tests (Maestro, Espresso, XCUITest) find elements through these | — |
| **Capabilities** (each capability crate's Rust API, its `…Platform` foreign trait, which app tests implement as fakes, and its `[package.metadata.ferrotwin]`) | removing or changing a function or type; a new trait method without a default (every fake must add it); a new permission or entitlement the app must declare or explain | a new function; a trait method with a default |
| **The runtime's Rust API** (`ferrotwin::navigation`, `ferrotwin::task`, `Loadable`, `ferrotwin::platform`, the canvas) | what [cargo-semver-checks](https://github.com/obi1kenobi/cargo-semver-checks) calls major (scripts/semver-check) | what it calls minor |
| **The native runtime a capability builds on** (Android's `dev.ferrotwin.runtime`: `TwinResult` and its `launch`; `TwinRuntime.application`, `TwinRuntime.activity`, `TwinRuntime.onIntent`; `TwinStart`'s `afterStart`, `post` and `await`. iOS's, in the app's one Swift module: `TwinStart.afterStart` and `TwinStart.post`; with `ios-delegate`, the `TwinApplicationDelegate` protocol) | removing or changing any of them; one that behaves differently for an adapter that uses it | a new member; a new optional parameter |
| **The CLI** (`generate`, `build`, `run`, `doctor`, their `--flags`, the environment it reads: `FERROTWIN_KEYSTORE*`, `FERROTWIN_KEY_ALIAS*`, `FERROTWIN_ALLOW_MISMATCH`; where it writes: `target/ferrotwin/<app>/<platform>`, the APK and AAB paths) | removing or renaming a command, flag or variable; another output location | a new command or optional flag |
| **Native escape hatch** (`Native("Name", …)`: the Kotlin and Swift signature it calls, the app's `android/kotlin/` and `ios/` directories) | another signature for the same view | — |
| **Minimum platforms** (Android `min-sdk`'s default 26, iOS deployment target 17.0, the Rust toolchain, UniFFI's minor version, which an app's own UniFFI core must match) | raising any of them; a UniFFI minor (0.32 → 0.33) | — |
| **Target platforms** (targetSdk, compileSdk, AGP, Gradle, Kotlin, Compose BOM, AndroidX, JNA, the Swift language mode) | a change that needs the app to change (a new permission prompt, a manifest key) | a bump the app doesn't see, noted in the changelog's **Platforms** group (Google Play's targetSdk deadline lands every August 31: docs/upgrading.md) |

The native runtime's row is what a capability needs from ferrotwin to share the app's process: the
application, the activity in front, the intents the app is opened with, and an activity result
that survives the activity. A capability outside this repository compiles its adapter against
these, so they're a contract, whatever they look like from inside a release that moves as one
(`crates/ferrotwin/tests/native_runtime.rs` fails when an adapter here uses something else). The rest
of `dev.ferrotwin.runtime` is public to Kotlin only because the generated screens are in another
module: it's what generated code calls, and changes with it. On iOS the runtime's Swift and every
adapter share the app's one module, so an adapter can see every runtime type, but only what the
row lists is promised: `TwinStart.afterStart` (TwinNotifications.swift runs a tapped
notification's `notification_opened` after the app's start) and `TwinStart.post`
(TwinPostHog.swift queues calls behind the SDK's setup). The same test reads the Swift adapters.

Not public, and free to change in any release: the generated Kotlin and Swift text itself
(formatting, private names, how a body is split), as long as nothing above changes; files under
`target/ferrotwin/`; the rest of the Kotlin and Swift runtime; ferrotwin-dsl's Rust API (only the macro
and the CLI call it, and they're the same release); anything under `examples/`, `scripts/` and
`docs/spikes/`. Changes to generated code
still go in the changelog's **Generated code** group, because the goldens
(`crates/ferrotwin-dsl/tests/golden/examples/`) show an app what it gets.

A visual change (spacing, a color, a font size from the same attributes) is breaking if it
changes a value the reference documents, and otherwise a **Changed** entry with the ui-diff that
shows it.

Deprecation: where it's cheap, a rename keeps the old spelling for one breaking release as an
error that names the new one (as `on_appear` → `on_enter` did), never a silent alias.
