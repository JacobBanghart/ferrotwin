# Decisions from the 2026-11-03 spikes

One row per decision the spikes left for the owner. Status: **decided**, **direction** (decided in
principle, a question remains), **researching**, or **open** (not yet discussed). The networking, lists and
async write-ups are in `docs/spikes/`; the others were research on the ported app and stay with it.

## View language (spike-dsl)

| # | Decision | Status | Answer |
|---|---|---|---|
| D1 | Ship the editor support (rust-analyzer sees inside `view { }`, errors list options, generated reference) | decided | Ship it. |
| D2 | Rely on rust-analyzer specifically, and run the editor probe in CI | decided | Yes. Alternatives considered: see the reply of 2026-11-03 (own LSP, plain-Rust builder views, `.twin` files). |
| D3 | Theme defaults may hide values from the view | decided | Yes, and more defaults may follow (Card spacing 0, Text color). |
| D4 | `look:` takes several looks | decided | Yes: `look: [tile, warning]`, later looks override earlier ones, and an explicit attribute overrides every look. |
| D5 | Row `align: center` later becomes a no-op | decided | No: it stays an error that names `justify: center`. One spelling per meaning. |
| D6 | `components.rs` becomes a real module | decided | Yes, required: a loose file is an error. |
| D7 | README's element table becomes a link to the generated reference | decided | Yes. |
| D8 | Write down ferrotwin's opinions | decided | `docs/opinions.md`: each rule ferrotwin enforces on purpose, and why. |
| D9 | Card vs shared modifiers + `Box` | decided | Card is ferrotwin's own (a Column plus modifiers); only Button keeps the native look. Recommended: every element takes the same attributes in one fixed box model, Card becomes a look. Sub-questions D9a–j. (spike-dsl). |
| D10 | Rust expressions in views (`Text(name.len())`) | decided | Wanted. Prototyped on spike-expr: each expression becomes a hidden method, so rustc checks it. Sub-questions D10a–f. (spike-expr). |
| D11 | Attribute creep: Android's doing or ours? What theming should mean | decided | Ours: hand-written Compose and SwiftUI carry the same styling per element; ferrotwin's extra comes from copied branches and components without children. Sub-questions D11a–i. (spike-dsl). |
| D12 | Fewer brackets and Spacers | decided | Chaining vs shared attributes makes no difference; flattening wrappers does. Folded into D9. |
| D13 | Translations | decided | Needs a fix. Recommended: keep i18next JSON, Rust formats with arguments, checked at compile time, CLI writes the OS locale files. Sub-questions D13a–h. (spike-i18n). |

### Sub-questions (recommendation in brackets; all accepted 2026-11-03)

D11c: pixel parity stays the goal for the ported app (default). D13b: the app's own catalog is the source of truth, read-only here, so D13g waits.

**D9, modifiers and Box**
- D9a Normalize modifier order into one box model (margin, size, background, border, clip, padding) [yes]
- D9b A chained `.padding()` spelling as well [no: one spelling]
- D9c Component parameters that clash with shared attribute names (`label`) [error: shared names are reserved]
- D9d Fill: keep the implicit rule (containers fill, first Text in a Row fills) or explicit `fill` [explicit]
- D9e Rename Stack to Box [yes]
- D9f Card: a look plus an alias, or removed [look plus alias]
- D9g Irregular Spacers (an app's own rhythm) become margins [yes]
- D9h `frame:` for a fixed box, `size:` only for Icon, Image, Spacer [yes]
- D9i A pressed state for tappables on iOS [yes]
- D9j Components take children next [yes]

**D10, view expressions**
- D10a How much logic: any single Rust expression, no blocks or closures [yes]
- D10b A panicking expression: crash with the view line in the log, or fall back [crash, with a panic hook]
- D10c Rust formats bound numbers too, so `Text(x)` and `Text(x + 1)` agree [yes]
- D10d Row expressions: separate value lists or one generated row record [one record]
- D10e Accept two evaluations per action for now [yes]
- D10f Hidden method names: readable or numbered [readable]

**D11, theming**
- D11a Fix iOS text styles ignoring Dynamic Type and line height [yes, a bug]
- D11b Look: identical on both, native on each, or brand surfaces with native controls [brand surfaces, native controls]
- D11c Pixel parity with the hand-written app stays a goal for the ported app [owner]
- D11d A fixed core set of color and type roles, apps may add [yes]
- D11e Wallpaper (dynamic) color off when the theme sets colors [yes]
- D11f A filled Card has no border by default [yes]
- D11g Views name roles only, the raw palette stays in theme.toml [yes]
- D11h Subtree overrides now [no, when an app needs them]
- D11i Cap text scaling for large display text [yes, per style]

**D13, translations**
- D13a i18next JSON v4 or Fluent [JSON]
- D13b Whose catalog is the source of truth for the ported app [owner]
- D13c Release builds ship only the languages listed as reviewed; debug builds offer all [yes]
- D13d In-app language picker uses the OS per-app language [yes]
- D13e `t()` arguments may be expressions [yes, with D10]
- D13f A placeholder the app fills in code (a default argument, such as `supportPhone`) [yes]
- D13g Add `_zero` plural forms to the shared catalog [yes, if D13b allows]
- D13h iOS permission prompts and app name move into the catalog [yes]

## Async (spike-async)

| # | Decision | Status | Answer |
|---|---|---|---|
| A1 | Default executor: built-in pool with tokio opt-in, or tokio always | decided | Built-in pool by default; `tokio` feature opt-in. |
| A2 | Cancel a screen's tasks when it leaves, or keep them running | decided | Keep running; a screen cancels in `on_exit` if it wants. |
| A3 | `Loadable`'s error: a string, or typed errors the view can read | decided | String now; typed errors later through view expressions. A panic in the work is an error too, with the panic's message. |
| A4 | `update()` from inside an action: keep the panic, or queue it | decided | Keep the panic. `with_state` and a getter panic the same way there, and inside a read, where they'd deadlock. |

## Networking (spike-network)

| # | Decision | Status | Answer |
|---|---|---|---|
| N1 | Certificate pinning: needed? config or code? | decided | Needed. Pins are platform config (network security config, Info.plist) for the platform client. A pinned host is reached over verified TLS or not at all (docs/opinions.md). |
| N2 | Uploads that must finish while iOS suspends the app | decided | Not needed. |
| N3 | App cores that run off the phone (server, desktop) | decided | Not needed: phone builds only. |
| N4 | OkHttp on Android, or HttpURLConnection | decided | HttpURLConnection until HTTP/2 or a cache is needed. |
| N5 | `[http] cleartext-hosts` in ferrotwin.toml for dev servers | decided | Not now. |

## Big lists (spike-lists)

| # | Decision | Status | Answer |
|---|---|---|---|
| L1 | `List(key:)` stays opt-in | decided | Opt-in. |
| L2 | A dirty flag (`ferrotwin::Rows<T>`) so untouched lists cost nothing | decided | Wait for real-phone numbers. |
| L3 | Paging (`List(source:)`) as a later, separate feature | decided | Later, separate feature. |
| L4 | Real-phone measurements before tuning | decided | No phone available; emulator numbers only. |

## Lifecycle, escape hatch, giant screens (spike-lifecycle)

| # | Decision | Status | Answer |
|---|---|---|---|
| C1 | Replace `on_appear`/`on_leave` with `on_enter`/`on_exit`, `on_start`/`on_stop`, `on_resume`/`on_pause` (old names become errors) | decided | Adopt now. |
| C2 | The `Native("Name", …)` escape hatch, and "the app holds only Rust" becoming "unless it opts in" | decided | Ship, opt-in; documented in opinions.md as the one sanctioned exit. |
| C3 | The escape hatch's next steps: native dependencies, callbacks with values, children | decided | When an app needs them; native dependencies first. |
| C4 | Split threshold (40 lines), and splitting list rows too | decided | Adopt splitting now; tune the threshold later. |
| C5 | Pushed events (`on_opened(callback)`) instead of polling on resume | decided | Yes, with the async work. |

## Maintainer story (spike-maintainer)

| # | Decision | Status | Answer |
|---|---|---|---|
| M1 | Is ferrotwin meant for teams that don't maintain it? | decided | Yes: ferrotwin serves separate consumers. Releases, semver, changelog, CI. |
| M2 | Mac for CI: hosted runners (~$50–60/month) or a Mac mini (~$500 once) | decided | The owner's Mac, when available. Android first until it's at 100%, then iOS. Revisited (2026-12-17): the repository is public, so GitHub's macOS runners are free; CI builds every example and `ferrotwin new`'s app for iOS on them (`.github/workflows/ios.yml`). |
| M3 | Move the ported app out of the workspace | decided | Yes: it leaves the workspace. Then out of the repository (2026-11-07): it is in its own, on ferrotwin from git, and ferrotwin is the framework only (M1). |
| M4 | Report UniFFI's keyword-in-C-header bug | decided | Skip; keep the workaround and the generate-time check. |
| M5 | A declarative attribute table in the checker | decided | Yes, with the shared modifiers (D9). |
| M6 | ferrotwin.toml overrides for targetSdk, extra Gradle deps | decided | Not now. |
| M7 | Renovate/Dependabot on the CLI's pinned versions | decided | Not now. |

## Capabilities (docs/contributing/capabilities)

| # | Decision | Status | Answer |
|---|---|---|---|
| K1 | Remote push: APNs on iOS and FCM on Android, or FCM on both | decided (2026-12-22) | APNs and FCM: no SDK on iOS. FCM on iOS later, as an opt-in, so an app whose server speaks only FCM isn't left out (#67). |
| K2 | Maps: MapKit and Google Maps, or MapLibre on both | decided (2026-12-22) | MapKit on iOS, Google Maps on Android. |
| K3 | Biometrics, Android's prompt: androidx.biometric, or the framework's | decided (2026-12-22) | androidx.biometric. From 1.4 it prompts from a `ComponentActivity`, so every app's activity stays as it is, and there's no G7. |
| K4 | Google sign-in on iOS: OIDC in the system's browser sheet, or the GoogleSignIn SDK | decided (2026-12-22) | Both: OIDC is the default, the SDK an opt-in after it (#68). |
| K5 | Sign-in: OIDC first, or with Google and Apple at once | decided (2026-12-22) | OIDC first (#20), then Google (#68) and Apple (#69). |

## Landing

| # | Decision | Status | Answer |
|---|---|---|---|
| X1 | Land editor support, lifecycle and splitting separately, or with the rest | decided | With the rest, in one landing. |

## What's built

As of 2026-11-06, proven on Android. On iOS every example builds and runs on the simulator, and
what can be proven without a tap has been; taps and the ported app's flows couldn't run then (M2).
That app, a production app ported from Kotlin Multiplatform, proved them; it has been in its own
repository since 2026-11-07 (M3), and what's below about it is about that app. The decisions above are
built, except:

- **K2, half of K4 and K5's last step:** maps, the GoogleSignIn SDK opt-in and Apple's sign-in
  (docs/contributing/README.md). Push (K1, APNs and FCM), biometrics (K3), and sign-in with OIDC and
  with Google (K5's first two steps) are built.
- **D9 differs:** elements take the attributes in the table for what they have, not all of them.
  Button and Toggle are native, so they take size, margin and opacity; Spacer takes `size` and `id`;
  `frame:` is on eight elements. `docs/reference/elements.md` lists each.
- **D9d differs:** `Row(justify: center)` and `Text(align: center)` still fill unless they say
  `fill: false`, and what has no size of its own takes the space. Nothing else fills by itself.
- **D12 differs:** centered buttons that must match a reference pixel for pixel can stay
  `Row(justify: center) { Text }` rather than a flattened leaf: `Text(align: center)` rounds
  differently, 1 px off, and for the ported app pixel parity (D11c) outranked flatter code.
- **D13g, D13h:** `_zero` plurals and translated iOS permission prompts wait for keys in
  the ported app's catalog, which that app keeps (D13b). The app's name is in the catalog.
- **L2, L3, C3, M6, M7:** later or not now, as decided.
- **Not asked for, from the first iOS run:** no screen shows a system navigation bar: each draws its
  own header, on both platforms, and the edge swipe stays. A screen with no back button of its own
  has only that swipe on iOS.
- **Beyond C4:** what the 40-line rule leaves too big for ART to compile (a long run of small
  elements: the gallery's Scroll, past ART's real limit of 10,000 code units) is cut into runs
  by an estimate of its dex size made from the tree, in Compose only (`lower::PART_BUDGET`).
- **Inputs (2026-11-08):** Picker, Segmented, Slider and DatePicker. A day and a time of day are
  ferrotwin's own `ferrotwin::Date` and `ferrotwin::Time` (days since 1970-01-01, minutes since midnight
  underneath), not a date crate's: they cross to Kotlin and Swift as one number each, the
  platforms' own java.time and Foundation apply time zones from the OS's tz data (nothing bundled
  in the app), and the `time` crate can't find the local offset in a threaded process. A moment
  is an `i64` of ms since the epoch, as `ferrotwin_notifications` already takes it, picked in
  `zone: local` or `zone: utc`. A Picker binds the chosen option's index (`u32`), so options can
  be translated words.
- **Not asked for:** the Rust client holds pins too (N1 said the platform client), and
  `[platform] dynamic_color` is an opt-in beyond D11e.
- **Exact alarms:** from Android 14 exact alarms are off until the user allows them, so an app
  that must alert on time with the phone locked keeps an ongoing foreground service up
  (ferrotwin-notifications' ongoing notification) while it waits. ferrotwin can send the user to allow
  exact alarms (`open_exact_alarm_settings`), and an alert already set turns exact when they do.
