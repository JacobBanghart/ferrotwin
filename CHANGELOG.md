# Changelog

What changed in each ferrotwin release, for the apps on it. The groups: **Breaking** (what an app
must change, by docs/versioning.md), **Added**, **Changed**, **Generated code** (what the
goldens in `crates/ferrotwin-dsl/tests/golden/examples/` show changing), **Platforms** (the pinned
Android and iOS versions), **Fixed**, and **Maintainers** (ferrotwin's own tooling and docs, nothing
an app sees). docs/upgrading.md is how to take a release; docs/releasing.md how one is made.

## [Unreleased]

### Added

- **ferrotwin-store**: in-app purchases from Rust, through StoreKit 2 on iOS and Google Play Billing (9.2.1) on Android, with no Kotlin or Swift in the app: `start(products, on_purchase)`, `products` with the store's prices, `purchase`, `finish`, `entitlements` and `restore`, for consumables, what's kept, and subscriptions. Every payment reaches the app once in a launch, and again in the next until it's finished: one made while the app was killed, a pending one that's paid later, a renewal on iOS (docs/reference/ferrotwin-store.md, #25). Not tried yet: a purchase from Google Play, which needs a Play Console account; iOS's were made in the simulator's App Store.
- `[store] storekit-config` in ferrotwin.toml names a StoreKit configuration file: `ferrotwin run ios` has the simulator's App Store sell its products, with no account and no charge (docs/using-ferrotwin.md, "StoreKit Testing").

### Fixed

- ferrotwin-contacts: an Android app without the `address-book` feature no longer has the Kotlin that reads the address book, as on iOS (#7). A capability's `android-features.<feature>` takes `kotlin = true`: its `android/kotlin-<feature>/` is compiled only with the feature, and `android/kotlin-no-<feature>/` only without.
- An app whose package has the name of one of its dependencies builds: `ferrotwin new plain` made one that didn't ("specification `plain` is ambiguous"), as UniFFI depends on a `plain`.

### Changed

- `ferrotwin new`'s app no longer lists `staticlib` in its `crate-type`: `ferrotwin build ios` makes iOS's library itself, so the entry only had every other build write one more large file. An app that has it can drop it.

### Maintainers

- Test and dev builds of this repository make no static libraries, and keep debug info to files and lines of its own crates: `target/` is a fraction of its size.
- `scripts/ios-flows` puts an app's `[store] storekit-config` in the simulator's App Store too, so a flow can buy: `examples/capabilities/flows/shop.yaml`.

## [0.6.1] - 2026-12-27

### Added

- **ferrotwin-auth-apple**: sign in with Apple from Rust, on iOS: the system's sheet (`sign_in`), Apple's own button for a screen (`Native("TwinAppleButton", tap: …)`), and whether the person has since taken it back (`state`, `on_revoked`). The entitlement comes with the crate. Android has no Sign in with Apple: `Unavailable`, and no button (docs/reference/ferrotwin-auth-apple.md, #69). Not tried yet: a sign-in that succeeds, which needs an Apple Account on the device.
- **ferrotwin-auth-google**: sign in with Google from Rust. Android's own account sheet (Credential Manager), and on iOS Google's page in the system's sign-in browser, by way of ferrotwin-auth, with no Google SDK unless the app asks for it (the `ios-sdk` feature: GoogleSignIn 10.1.0). `sign_in(&request, answer)` gets an ID token for the app's server, and who it says they are; `sign_out` for when they leave (docs/reference/ferrotwin-auth-google.md, #68). Not tried yet: a sign-in that succeeds, which needs a Google Cloud project's OAuth clients.
- **ferrotwin-auth**: sign in with an OpenID Connect or OAuth 2 server from Rust, in the system's sign-in browser: `ASWebAuthenticationSession` on iOS, Auth Tab or a Custom Tab on Android. `discover`, `sign_in` (an authorization code with PKCE and `state`) and `refresh`, with no Kotlin or Swift in the app; `[auth] redirect-scheme` in ferrotwin.toml is the redirect URI's scheme, checked when the app is built (docs/reference/ferrotwin-auth.md, #20).
- **ferrotwin-biometrics**: ask that the phone's owner is there, with Face ID, Touch ID or Android's biometric prompt, and the PIN or passcode if the app allows it. `authenticate(request, answer)`, `availability` and `kind`; `[biometrics] face-id-reason` in ferrotwin.toml is what iOS shows the first time. Android's prompt is androidx.biometric 1.4.0, which needs nothing of the app's activity (docs/reference/ferrotwin-biometrics.md, #18).
- **ferrotwin-push**: push notifications from the app's server, through APNs on iOS and Firebase Cloud Messaging on Android, with no Kotlin, Swift or google-services.json in the app. `register`, `on_token`, `on_opened` (a tap, from a cold start too), `on_message` (data, on a thread of its own, the app's process started for it) and `unregister`; `[push]` in ferrotwin.toml has the Firebase project's values and Android's default channel (docs/reference/ferrotwin-push.md, #23). ferrotwin-notifications' Swift passes it the remote notifications; without it they're handled as before. With the `ios-fcm` feature iOS registers with FCM too, by way of Firebase's SDK (13.3.0), for a server that speaks only FCM (#67). Not tried yet: a registration that succeeds and a message sent by APNs or FCM themselves, which need their accounts and a phone; the messages tried were handed to a simulator and an emulator.

### Changed

- ferrotwin-photos: Android's square cropper is in the app's colors instead of its library's (a white page around the photo, a grey toolbar, a light band behind the status bar in dark mode): its page, bars and toolbar are the theme's `background` and its icons and text `twin_text`, in the mode the app shows, and the bars' icons follow the background's lightness. Its activity's theme is `Theme.FerrotwinPhotos.Crop` (was AppCompat's DayNight), and the crate depends on AppCompat 1.7.0 itself, the version the cropper already brought. Apps change nothing; the crop button's id (`crop_image_menu_crop`) is the same.

### Generated code

- `values/twin_splash.xml` and `values-night/twin_splash.xml` have `twin_text` beside `twin_window`: the color of content on the theme's `background` (its `on`, then `on_background`, then `text`; with none, Material's on-surface for a light window and its dark one for a dark window), for an activity the app doesn't draw (ferrotwin-photos' cropper) to take the app's colors and stay readable on them.

### Platforms

- ferrotwin-posthog pins PostHog's iOS SDK exactly at 3.98.2 (`exact`, was `from = "3.56.0"`, which resolved to the newest 3.x, 3.98.2), as its Android SDK is pinned. An app gets the same SDK on every build until ferrotwin moves it (#34).

### Fixed

- `ferrotwin build android`: a capability's crate that the app has only under `[dev-dependencies]` gets the message that asks for it under `[dependencies]`, not the compiler's errors in generated code.
- ferrotwin-notifications: on Android an app opened again from Recents, after its activity had finished, no longer hears the last tapped alert a second time.
- ferrotwin-photos: iOS's pick is square on iOS 26.5's simulator too, whose image picker gave back the whole photo (256 x 192 for a 4:3 one capped at 256): when the edited image isn't square, the original is cut to the editor's crop rectangle (or, with none, to the photo's centre square), so a picked photo comes back square, as on Android (#59). On iOS a `max_side` of 0 is taken as no cap (it failed the pick).
- `Catalog::build` looks each key up in a map of a locale's entries instead of scanning them, so a catalog made at runtime builds in near-linear time, not quadratic (a key's first entry still wins, and a key a locale lacks is still empty there) (#53).

### Maintainers

- `scripts/release` moves the version an app writes, in the docs and the crates' READMEs, with the release. They said 0.6.0 for crates that came after it.
- iOS CI builds the capabilities example once more with ferrotwin-push's `ios-fcm`, and runs its push flow (#67).
- A capability's `ios-features.<feature>` takes `packages`, as `ios-packages`: a Swift package only for the apps that turn the feature on. `ferrotwin doctor` lists them. Two capabilities that want one Swift package differently get a warning that names both; the first one's is taken, as before (#68).
- iOS CI's flows can't hang a job: a Maestro command that takes over ten minutes is ended and its flow run again, on a new driver (`scripts/limited`, `FLOW_LIMIT`), and the capabilities example's flows run in two jobs (`SHARD=1/2 scripts/ios-flows`), which one job's hour no longer had room for. A failed flow's system prompt no longer stays over the next ones (SpringBoard is started again), push's and notes' flows wait for the notification prompt and tap Allow until it's gone, and notes' set the reminder again if that took its 10 s.
- iOS CI runs the examples' Maestro flows on the simulator after each build (`scripts/ios-flows`, which also runs on a Mac): the flows of each example built for iOS (not the adb-driven background-* and web-view*), and the starter's. A failed flow runs once more and the table says so. A flow its script drives runs there too if the script says it can (push.sh). Flows changed for iOS 26.5: gallery's scrolls wait longer, up to 3 min to the canvases, since each look at its long page takes seconds there (#58); capabilities' share sheet is dismissed with a tap above it (no Close), its keyboard with Return (no hide key), location scrolls to its fix count, and its scrolls and web's wait longer (#60). notes' reminder flows tap the reminder's banner on iOS (iOS 26.5's Notification Center doesn't open the app for Maestro's tap), and launch with `permissions: all: unset` on iOS: Maestro's default, `all: allow`, taps the notification prompt's Allow itself, so the flow's own tap landed on Notes (#57).

## [0.6.0] - 2026-12-17

### Breaking

- The eight Android-only capabilities (accessibility, apps, assistant, installer, microphone, notification-listener, sms, speech) stop an iOS build with a compile error, where on iOS they used to build and answer `Unavailable`. An app for both platforms takes them under `[target.'cfg(not(target_os = "ios"))'.dependencies]` and gates its calls with `#[cfg(not(target_os = "ios"))]`; the iOS project then leaves their Swift bindings out (docs/using-ferrotwin.md, "Android-only capabilities"). examples/driver and examples/voice are Android-only apps, and iOS CI and `scripts/verify ios` skip them; examples/capabilities takes ferrotwin-apps that way.
- ferrotwin-accessibility: `AccessibilityPlatform` has a new method, `edge_glow(color: Option<u32>)`, which an app's test fake must add (it can do nothing), and `A11yAction` has a new case, `ImeEnter`, which a `match` on it must handle.

### Added

- **On crates.io.** Every crate under `crates/` is published from this release on: `ferrotwin = "=0.6.0"` and `cargo install --locked ferrotwin-cli --version =0.6.0` (docs/versioning.md, docs/upgrading.md "From the git tag to crates.io"). Git tags work as before. `ferrotwin new` pins crates.io at its own release when the CLI came from there (`--version <v>` to say which), and the commit it was built from when it came from git, as before.
- Capability metadata `ios-libraries`: system libraries the app links on iOS (`-l<name>`), `c++` for C++ inside a capability's Rust.
- A capability's `ios-entitlements` takes a table of key → value besides its list of keys: `true`, a string, a list of strings, `{ setting = "key" }` from its ferrotwin.toml section, or `{ debug = …, release = … }` (`aps-environment`). An archive signed by a named distribution profile (`[ios] profile`, `export` not `development`) gets the `release` values in `<App>.release.entitlements`; automatic signing keeps Debug's, which exporting for distribution re-signs, and `ferrotwin doctor` checks the provisioning profile grants each value, not only each key. Apps whose capabilities list keys generate what they did.
- A capability's `ios-features.<feature>` is also a Swift compilation condition when the app turns the feature on: `FERROTWIN_<NAME>_<FEATURE>` (`FERROTWIN_CONTACTS_ADDRESS_BOOK`), in the target's `SWIFT_ACTIVE_COMPILATION_CONDITIONS`, so a capability's Swift can leave out what only that feature needs with `#if`. Apps whose capabilities have none generate the project.yml they did.
- A capability's `ios/Info.plist` (and `ios/Info.<feature>.plist`, used only with that Cargo feature on): a plist fragment merged into the app's Info.plist, for the keys `ios-info` can't write (arrays and dictionaries such as `UIBackgroundModes`, `BGTaskSchedulerPermittedIdentifiers`, `LSApplicationQueriesSchemes`). Arrays gain the entries they lack, once each, dictionaries merge, and one key with two values is an error naming who gave each. `$(ferrotwin:<key>)` takes text from the capability's ferrotwin.toml section, and `$(ferrotwin-each:<key>)` in an array makes one entry per item of a list there. Apps whose capabilities have none generate what they did. docs/contributing/capabilities.md says how.
- ferrotwin-location (#19): where the phone is, from Rust. `current(request, answer)` gives one fix and `watch(request, handler)` fixes as the phone moves, paused while the app is in the background, until the returned `LocationUpdates` drops. `request_permission` asks "while using the app" (the user may pick approximate); `current` and `watch` never prompt and answer `Denied` without it. Android's fused location provider (Google Play services, `Unavailable` without it), iOS's Core Location; `[location] when-in-use-reason` in ferrotwin.toml is iOS's prompt text. docs/reference/ferrotwin-location.md. The capabilities example has "Where am I?", Follow and Stop, and flows/location.yaml and location-denied.yaml.
- A capability's `ios-delegate = "TwinPush.delegate"` (#28): the app gets an iOS application delegate (`TwinAppDelegate`, through `@UIApplicationDelegateAdaptor`) that forwards the remote-notification device token, its failure, and remote notifications with their completion handler to the capability's `TwinApplicationDelegate`. Apps without such a capability generate the App.swift they did.
- `ferrotwin doctor` lists what the app's capabilities add to the generated projects: each one's Maven dependencies (with those of the features the app turns on) and Swift packages, with their versions.
- A capability can ship native views (#29): `android-views = ["TwinMap"]` (`@Composable` functions in its namespace's package, with `android-compose = true`) and `ios-views = ["TwinMap"]` (SwiftUI views) in `[package.metadata.ferrotwin]`. A screen shows one with `Native("TwinMap", …)` as it would the app's own; the generated Kotlin imports it where it's shown. A name shipped by two capabilities, or by a capability and the app, is an error naming both, as are `android-views` without `android-compose = true`, a listed view the capability doesn't declare (or declares `private` or `internal`), and an Android view outside the capability's `android-namespace` package. Apps that don't use one generate what they did.
- A capability's `ios-packages` takes `exact = "…"`, which pins the Swift package (XcodeGen's `exactVersion`); `from` keeps working and still lets SwiftPM take a later version before the next major. A package with both, or neither, is an error that says so.
- ferrotwin-share (#16): the platform's share sheet from Rust. `share(ShareItem { text, url, files, subject }, answer)` shows Android's chooser or iOS's `UIActivityViewController`, and answers the target the user chose where the platform says (Android: the app's package, and from Android 15 its own Copy; iOS: the activity type). Files only from the app's data directory or cache, shared in place; one sheet at a time (`Busy`). docs/reference/ferrotwin-share.md. The capabilities example has Share text, Share a file and Three files, and flows/share.yaml.
- ferrotwin-background (#22): Rust work while the app isn't open, when the system allows. `schedule(BackgroundJob { name, earliest_in_ms, needs_network, needs_charging, long, repeat_every_ms })` and `cancel(name)`; `on_run(name, handler)` in the app's `start` gets each run on a thread of its own, with the app's process started for it if need be, and finishes it `Done`, `Retry` or `Failed` before its deadline. Android's WorkManager, iOS's BGTaskScheduler (where a run may never come). Each job is declared in ferrotwin.toml (`[background] jobs = ["sync"]`), which iOS's Info.plist needs. docs/reference/ferrotwin-background.md has what each platform guarantees. The capabilities example has "Sync every 15 min", "Long job in 1 h" and Cancel, and flows/background.sh runs them on an emulator.
- ferrotwin-secure (#17): small secrets kept encrypted on the phone, from Rust. `set`/`get`/`remove`/`clear` (and `set_string`/`get_string`), synchronous, with `SecureAccess::AfterFirstUnlock` or `WhenUnlocked`. iOS: Keychain items, `…ThisDeviceOnly`, wiped at the first launch after an install so they go with the app as on Android. Android: AES-256-GCM files in `noBackupFilesDir` under a Keystore key; a value whose key is gone answers `Lost` once. No dependency, permission or entitlement. docs/reference/ferrotwin-secure.md; the capabilities example has a secret row and flows/secure-storage.yaml.
- ferrotwin-accessibility: `edge_glow(Some(0xAARRGGBB))` shows a glow breathing around the screen's edge while the app is at work, over whatever app is on screen, and `edge_glow(None)` hides it. It's an accessibility overlay: touches pass through it, other services, trees and window screenshots never see it (on Android 11 to 13 it's hidden for the moment a screenshot takes), and it comes back when the service reconnects. `A11yAction::ImeEnter` presses the keyboard's Enter (search, go, send) on a focused text box, on Android 11 and later.
- ferrotwin-web (#21, part 1): web pages without leaving the app, from Rust. `browse(url, answer)` shows an https or http page in iOS's `SFSafariViewController` (answering `Closed` when the user closes it) or an Android Custom Tab (answering `HandedOff` as it opens; the browser itself where none has Custom Tabs). `NotWeb` for any other URL, `Busy` while iOS's is up. No permission or setting. docs/reference/ferrotwin-web.md; the capabilities example has Open a page and flows/web.yaml.
- ferrotwin-web's web view (#21, part 2): web content inside a screen, `Native("TwinWebView", web: "article", height: 480)`, driven from Rust by name: `configure(web, WebSettings { javascript, bridge_origins, allowed_hosts })`, `load(web, WebContent::Url | Html)`, `reload`, `go_back`, `post_message`, `on_event` (`Started`, `Finished`, `Failed`, `Message`, `LeftForBrowser`) and `release`. Settings and content set before the view shows wait for it. The page gets `window.ferrotwin` (`postMessage`, `onmessage`) only in its main frame and only for the origins listed, and messages from frames or other origins are dropped; a tap on a link to another host goes to the browser, and a page can't leave the view by itself. Android's `WebView` (with `androidx.webkit`'s web message listener, never `addJavascriptInterface`) is kept per name, so a configuration change doesn't reload the page; iOS's `WKWebView`. No file access or mixed content. The crate's manifest adds `INTERNET`. docs/reference/ferrotwin-web.md; the capabilities example shows one, and flows/web-view.sh runs it.
- `ferrotwin run desktop` (and `generate`, `build`): a spike that runs an app's screens in a window on the desktop, drawn with GPUI. Each `screen!` also expands to its view as GPUI elements, kept only with ferrotwin's `unstable-gpui` feature, so nothing is translated and nothing crosses a boundary. examples/notes and examples/navigation run unchanged. Canvas, Native, Photo, Modal, components with children, and the Picker, Segmented and DatePicker inputs show placeholders. The runtime is ferrotwin's `unstable-gpui` feature, and GPUI needs Rust 1.100 or later. docs/spikes/desktop.md has what works and what's missing.
- ferrotwin.toml `[store] storekit-config = "Products.storekit"`: Xcode's StoreKit Testing file, copied into the generated iOS project and set on the app scheme's run action, so purchases run on the simulator without App Store Connect when Xcode runs the app (Product › Run). A missing file is an error naming the key; archives are unaffected.
- `ferrotwin doctor` and every build count a `ferrotwin-…` crate as one of ferrotwin's only when it comes from ferrotwin's repository (or names none, as releases before 0.6.0): a capability someone else publishes under that prefix isn't held to ferrotwin's release. Ferrotwin crates half from crates.io and half from git are refused, as two git sources were.

### Generated code

- Each screen's desktop view is a golden too: `tests/golden/examples/<app>/<Screen>Screen.desktop.rs`. Every `screen!` now also writes its GPUI view, inside `ferrotwin::__gpui_view!`, which keeps it only with ferrotwin's `unstable-gpui` feature: without the feature (an Android or iOS build) nothing of it is compiled.

### Platforms

- Rust 1.100.1 (was 1.99.0), in mise.toml and in `ferrotwin new`'s: an app on ferrotwin's pins raises its own mise.toml's `rust` to match. Nothing in an app changes with it.

### Fixed

- ferrotwin-whisper links on iOS: whisper.cpp needs libc++ and Accelerate, which the app didn't link (`ios-libraries = ["c++"]`, `ios-frameworks = ["Accelerate"]`). examples/voice built for Android only until CI's iOS builds.
- ferrotwin-contacts (#7): an app with `default-features = false` (only `pick_phone`) no longer compiles CNContactStore into its iOS binary, which App Store Connect rejected without NSContactsUsageDescription (ITMS-90683). Not yet confirmed by an upload: keep the string in `[ios] info` until a build without it passes App Store Connect.

### Maintainers

- Releases publish to crates.io: `scripts/publish <version>` on the pushed tag: the crates under `crates/` uploaded one at a time in dependency order, skipping any already up and waiting out crates.io's limit on new crates; `DRY_RUN=1` packages and builds them all (`cargo publish --workspace --dry-run`) without uploading, `NO_VERIFY=1` then uploads without building again; docs/releasing.md step 5. The crates depend on each other at exactly the release (`version = "=<version>"` in `[workspace.dependencies]`, which `scripts/release` moves and checks), and carry `repository` and `homepage`. Cargo.lock moves off the yanked serde 1.0.229 and pin-project-lite 0.2.17. The license texts (LICENSE-MIT, LICENSE-APACHE) are at the root and in every crate's package; `ferrotwin` and `ferrotwin-cli` have READMEs of their own for crates.io.
- iOS CI (`.github/workflows/ios.yml`): every example and `ferrotwin new`'s app built for the simulator on GitHub's macOS runners (free now that the repository is public; decision M2), on main, tags, monthly and on pull requests labeled `ios`. examples/notes' binary is checked for no CNContactStore reference, the App Store's ITMS-90683 trigger (#7), and examples/capabilities' for one.
- CI runs clippy (`scripts/verify clippy`): `cargo clippy --workspace --all-targets` with every warning an error. The workspace allows `type_complexity` (`[workspace.lints.clippy]`, which each member takes with `[lints] workspace = true`), and the DSL's expansion-time enums allow `large_enum_variant`; the 57 findings clippy 1.100 had are fixed, most of them nested `if`s written as let-chains.
- .gitattributes (#13): the goldens count as generated (out of GitHub's language stats, collapsed in a PR's diff), and the platforms' hand-written Kotlin and Swift stay out of the language stats.
- The docs site (#45): https://jacobbanghart.github.io/ferrotwin/, mdBook over the user-facing pages (getting started, using ferrotwin, how it works, the reference, versioning, upgrading, the changelog) at their repository paths, so links between them work on GitHub and on the site; a link to any other file goes to its GitHub page. `scripts/docs-site` builds it and fails on a broken link or anchor, or a reference page book/SUMMARY.md doesn't list; the docs workflow runs it on pull requests and deploys from main.
- scripts/editor-check reads a completion's name from rust-analyzer 1.100's labels too (`justify = Attribute` for a field in a struct literal, where it was `justify`).

## [0.5.0] - 2026-12-15

### Breaking

- twinui is now **ferrotwin**: the crates (`ferrotwin`, `ferrotwin-cli`, `ferrotwin-contacts`, …), the `ferrotwin` command, `ferrotwin.toml`, `[package.metadata.ferrotwin]`, the `FERROTWIN_*` variables, the `dev.ferrotwin` Kotlin package, the `uniffi.ferrotwin` bindings, `target/ferrotwin/`, and the repository (github.com/JacobBanghart/ferrotwin). The old names aren't read: a `twinui.toml`, `[package.metadata.twinui]` or `TWINUI_*` variable is an error that names its replacement. `Twin*` types and `twin_` resources keep their names, and so does what installed apps keep on the device (scheduled alerts, the contacts and language settings, the image cache), so an update loses nothing; only the accessibility service, notification access and assistant role, granted to a class by name, are granted again. docs/upgrading.md ("twinui is now ferrotwin") has the steps.
- A change that leaves everything a screen shows as it was (a timer's tick, a lifecycle hook, the action a TextField runs after each keystroke) no longer calls the stores back. In an app's flows that was half of all callbacks: a third of the main thread's time spent telling stores on JNA, a quarter on JNI (measured in the batched-crossings spike, #8). A screen with a canvas is still told every change, since its shader may read state the view doesn't show. The generated stores need nothing; an app's own Rust test that observes a screen without a canvas and counts its calls, or expects an empty `changed(names)`, now sees none for such a change.
- Android builds use UniFFI's JNI bindings unless ferrotwin.toml says `[android] bindings = "jna"`. With JNI a call is 5–9× cheaper, one carrying a String 30–100×, a callback 50–150×, and the app reaches its first screen sooner; the APK is ~350 KB bigger, and a list of 100 or more records lifts 20–30% slower. JNI's generator reads the crates' sources, so every UniFFI crate is a direct dependency of the app crate and every export is written out, and a few generated Kotlin names move (`Disposable`, `NoHandle`): docs/upgrading.md ("JNI bindings by default") has what to check, and `bindings = "jna"` keeps an app as it was.

### Fixed

- JNI bindings ran on Android 13 (API 33) and later only: below it, the app crashed at launch (`NoClassDefFoundError: java.lang.ref.Cleaner`, the bindings' default cleaner). Below 33 they now bring their own.
- JNI bindings named UniFFI crates the app doesn't build (a dev-dependency, or an optional dependency that's off), and the app's library failed to compile.

### Maintainers

- examples/driver and examples/voice drop their `bindings = "jni"` (the default now); examples/biglist is on JNA, for its FFI probes. `scripts/verify android` also builds examples/capabilities, notes and feed on JNA, so CI keeps the capabilities' Kotlin building against both.

## [0.4.0] - 2026-12-07

### Breaking

- twinui.toml `min-sdk` below 24 is an error (it was accepted, and nothing below 26 was tested).

### Added

- **DSL:** `actions: [("Name", action), …]` on any element: custom accessibility actions that TalkBack and VoiceOver offer by name (Compose `customActions`, SwiftUI `.accessibilityAction(named:)`). The gallery's rows have "Move up" and "Remove".
- **DSL:** `Modal(sheet: true, on_dismiss: …)`: a bottom sheet, dragged down to dismiss (Material 3's `ModalBottomSheet`, fully expanded; on iOS a sheet sized to its content, with the drag indicator). `dismiss_outside: false` keeps it up until the app closes it; `margin` is the space inside it.
- **twinui:** `#[saved]` on a screen's fields: kept when the OS ends the app in the background, and given back in the new process before the first screen (a model the app's start made takes them at once, any other as it's made). `twinui::saved::Saved` covers text, numbers, `bool`, `Date`, `Time`, `Option`s and `Vec`s of them; implement it for an app's own types. Independent of `restore-navigation`.
- **twinui-photos:** `on_pick_after_restart(|photo| …)`: a pick's answer that comes to a new process (Android ended the app while the picker, camera or cropper was up). An answer that comes before it's set waits for it. The pick's size cap is kept on disk for the cropper the library's answer starts.
- **DSL:** `Row(stacks: true)`: side by side when the children fit at their natural widths, else a column with the same gap (leading, or centered with `justify: center`), as at large text on a narrow phone. Compose measures the row's max intrinsic width (`dev.twinui.runtime.TwinFitsOrStacks`); SwiftUI's `ViewThatFits(in: .horizontal)`. Only the one chosen is measured, placed and read by TalkBack.
- **Icons:** `timer` (Material `Timer`), `iphone` (`PhoneIphone`) and `plus.circle` (`AddCircle`).
- twinui.toml `android-icon-foreground` and `android-icon-background`: Android's adaptive icon layers drawn for it, in place of assets/icon.png there (iOS keeps it). The foreground is all 108 dp, so it goes in as it is, not inset like assets/icon.png; the background is an image in place of `icon-background`'s color (both is an error). Layers are square, shipped as WebP up to 1152 px, in the launcher and both splashes.
- twinui.toml `min-sdk` down to 24: below 26 the build adds core library desugaring (java.time, for the pickers) and a square launcher icon; below 28 the bindings' `Reference.reachabilityFence` goes through `dev.twinui.bindings.TwinFence` (API 24 to 27 have none, and crashed on the first model). Haptics, the installer and the microphone's notification channel take their pre-26 paths.

### Changed

- Android: the activity's soft input mode is `stateHidden|adjustResize`. The keyboard waits for a tap on a field: below API 28 the first field took focus as the window opened, and the keyboard came with it.

### Generated code

- A `Row(stacks: true)` lowers its children twice, as a row and as a column; Compose's `TwinFitsOrStacks` composes both, and SwiftUI's `ViewThatFits` builds both.
- Every Android app's `MainActivity` saves `twinui.saved` (`savedState()`) in its instance state and gives it back (`savedRestore`) before the navigation starts. Every iOS app watches its scene phase for `TwinSaved`, and calls `TwinSaved.restore()` before `TwinNavigation.shared.start`.

## [0.3.0] - 2026-12-07

### Breaking

- **iOS: iPhone only by default.** The generated project writes `TARGETED_DEVICE_FAMILY`; it's
  iPhone (`1`) unless twinui.toml says `[ios] devices = "iphone-and-ipad"`. XcodeGen's own
  default was iPhone and iPad, which put the app in the iPad App Store without asking. An app
  that ships for iPad adds that line.
- **twinui-posthog:** `PostHogPlatform` gains `flush` and `reset` (UniFFI's foreign traits can't
  have default methods): a test fake implements them.
- **twinui-photos:** `PhotosPlatform::pick` takes a `PickOptions` too: a test fake adds the
  parameter.
- **twinui-contacts:** `ContactsPlatform` gains `pick_phone`: a test fake implements it.
- **twinui-haptics:** `Haptic` has a new variant, `Tap`: a `match` on it adds the arm.
- **twinui-notifications:** `NotificationsPlatform` gains `open_settings`, `cancel_legacy`,
  `delete_channel` and `watch_extras`: a test fake implements them.

### Added

- **twinui-posthog:** `flush()` sends the queued events now (an event that must arrive though a
  crash may follow), and `reset()` forgets the identity, the anonymous id and stored properties
  (an account deleted).
- **twinui-notifications:** `open_settings()` opens the app's notification settings (Android's
  page for the app's notifications, iOS's Settings › Notifications › the app).
- **twinui-notifications:** for an app that replaces one which scheduled its own notifications:
  `cancel_legacy(LegacyIds { android, ios })` cancels pending and takes down delivered ones by the
  platform's ids (Android notification ids, iOS request identifiers), `delete_channel(id)` deletes
  an Android channel, and `on_legacy_opened(&["extra"], |tap| …)` hears a tap on one of them: on
  Android an intent the app is opened with that carries a named extra, on iOS any tapped
  notification twinui didn't post (`LegacyTap { identifier, extras }`).
- **twinui-photos:** `pick_with(source, PickOptions { max_side: Some(1024) }, …)` caps the
  photo's longest side (Android's cropper `RESIZE_INSIDE`, iOS scales before encoding), so a
  50 MP camera's photo isn't a 7,000 px JPEG.
- **twinui-contacts:** `pick_phone(|pick| …)`: the person picks one phone number in the
  system's picker (Android's `ACTION_PICK` on the phone numbers, which grants the app that entry;
  iOS's contact picker on the phone numbers), and the app gets that number and the name, with no
  permission on either platform. Permissions are opt-in: `pick`, `find`, `permission` and
  `request_permission` are the `address-book` feature, on by default, which brings
  READ_CONTACTS and WRITE_CONTACTS (in the app's manifest, no longer the module's) and
  `[contacts] contacts-reason`. An app that only picks numbers sets `default-features = false`
  and asks for nothing. Capabilities can put permissions and Info.plist keys behind a feature
  (`android-features.<f>.permissions`, `ios-features.<f>.info`).
- **Runtime:** `twinui::platform::app_version()` and `app_build()`: the installed package's
  version and build as the OS reads them (Android's `versionName`/`versionCode`, iOS's
  `CFBundleShortVersionString`/`CFBundleVersion`), so an About screen shows what was built,
  whatever stamped twinui.toml's `[app] version` and `build` before the build.
- **twinui.toml:** `[app] orientation = "portrait"` locks the app to portrait on both platforms
  (Android's `screenOrientation`, iOS's `UISupportedInterfaceOrientations`). `[ios]`:
  `devices` (`"iphone"`, `"iphone-and-ipad"`), `full-screen` (`UIRequiresFullScreen`), `info`
  (extra Info.plist keys, `ITSAppUsesNonExemptEncryption = false`, say), and `[ios.privacy]`
  (`tracking`, `tracking-domains`, `collected`, `api`).
- **iOS:** every app gets a `PrivacyInfo.xcprivacy`: the runtime's required-reason APIs
  (UserDefaults; file timestamps with `Image(url:)`) and the app's from `[ios.privacy]`.
- **twinui-notifications:** `[notifications] small-icon` in twinui.toml: the app's status-bar
  icon on Android (a vector drawable, PNG or WebP) in place of twinui's bell. Capabilities take
  such a file through `android-drawables` in `[package.metadata.twinui]`.
- **Views:** three accessibility attributes on Column, Row, Box, Flow, Card and Text.
  `heading: true` makes it a heading TalkBack and VoiceOver jump between (Compose `heading()`,
  SwiftUI `.isHeader`). `checked: done` (a bool of the state, or the row's: `checked:
  step.done`) makes a tappable one a checkbox its `action:` toggles: Compose's `toggleable` with
  the Checkbox role, SwiftUI's selected trait while checked. `value:` (words, or a String of the
  state or the row) is what it's at, read after its words (Compose's state description, SwiftUI's
  `accessibilityValue`): a checked row's "Done"/"Not done" in the app's words. They aren't shared
  attributes: a component's parameter can still be called `heading` or `value`.
- **Views:** a Text in runs. With a block instead of its words, `Text(style: body) { Span("Call
  ") Span(name, weight: bold) }` is one paragraph made of Spans, each with its own `color:`,
  `background:` (behind the words only, as a highlighter's), `weight:`, `italic:` and `strike:`;
  `for` and `if` go around Spans, so a list of parts from Rust shows with its blanks highlighted.
  It wraps as one and screen readers read it as one: Compose's `AnnotatedString`, SwiftUI's
  Texts joined (the runtime's `twinHighlighted` for a background).

- **Icons:** `lightbulb.fill`, `tshirt.fill` (Material's hanger, `Checkroom`: it has no shirt),
  `doc.text.fill` and `bell.fill`.
- **twinui-haptics:** `Haptic::Tap`, a light tap: iOS's light impact, Android's view click
  haptic.

### Generated code

- Every screen imports `androidx.compose.ui.semantics.heading`.

### Changed

- **twinui-photos:** the picked photo is copied (Android) and scaled and encoded (iOS) off the UI
  thread.

- **twinui-links:** `dial` keeps `,` (a pause) and `;` (wait), RFC 3966's dialer extensions, so
  an extension after the number (`"+15550100100,,123"`) reaches the dialer. They used to be
  dropped with the punctuation.

## [0.2.0] - 2026-12-07

Everything since main (b9b24ba, the untagged 0.1.0): the port of a production app from Kotlin
Multiplatform (in its own repository now), the spikes and their decisions (docs/decisions.md). The next release is breaking (0.2.0): `scripts/semver-check
b9b24ba` fails 10 major checks in the capabilities' Rust API alone (twinui-links 6,
twinui-notifications 4); the runtime crate `twinui` passes.

### Breaking

- **twinui-microphone:** `MicOptions` has three new fields (`source`, `echo_cancel`,
  `noise_suppress`; `..MicOptions::default()` keeps the old behaviour), `MicEvent` a new
  `Effects` variant, and `MicrophonePlatform` takes the whole `MicOptions` in `start` plus four
  new methods (`start_foreground`, `stop_foreground`, `notices_allowed`, `request_notices`): a
  test fake implements them.
- **twinui-whisper:** `TranscribeOptions` has two new fields (`audio_ctx`, `max_tokens`).
- **twinui-contacts:** `ContactsPlatform` has three new methods (`permission`, `request_permission`,
  `find`): an app's test fake implements them. The crate now needs `[contacts] contacts-reason`
  in twinui.toml (iOS's prompt for reading the address book, `NSContactsUsageDescription`).
- **UniFFI 0.33.0** (was 0.32.2): an app's own `uniffi` dependency moves with twinui's (`uniffi =
  "=0.33.0"`; `twinui doctor` fails on two). The generated Kotlin packages (`uniffi.<crate>`) and
  Swift modules keep their names: 0.33 names a module after the library rather than the package,
  and every twinui crate's are the same. An app crate whose `[lib] name` differs from its package
  name gets its library's name in Kotlin's `uniffi.<name>` package and Swift's module; nothing
  twinui generates depends on which. docs/upgrading.md, "UniFFI 0.33".
- **Translations:** `t("ns:key")` in a view and `t!` in Rust are errors in a crate with no `[i18n]`
  in twinui.toml, which used to compile and show the key. Add `[i18n]` and a catalog (D13);
  `set_translator` no longer stands in for one. 323d578
- **Lifecycle hooks:** `view(on_appear:)` is gone, an error that names its replacement. A view
  takes `on_enter`/`on_exit` (top of the navigation stack), `on_start`/`on_stop` (showing),
  `on_resume`/`on_pause` (interactive), `every_second` and `on_back`, with one meaning on both
  platforms (C1; docs/reference/elements.md, "The view's arguments"). 5be5b76
- **The box model (D9, D12, M5):** one set of attributes on every element, in one order; each old
  name is an error that says what to write, and docs/upgrading.md walks through it.
  - `spacing:` is `gap:`; `Stack` is `Box`; a Card's `size:` is `frame:` (`size:` stays on Icon,
    Image, Photo and Spacer); a Modal's `padding:` is `margin:`; `[defaults.Card]` is `[look.card]`.
  - Fill is explicit (D9d): `rigid` is gone, and containers and a Row's first Text no longer fill
    by themselves. `fill: true` says so; a Card's look does, and `fill: false` turns that off. What
    has no size of its own (TextField, Canvas, Progress, Toggle, Flow) takes the space anyway.
  - A component's parameter named like a shared attribute is an error (D9c).
  82faf81, ceea417
- **Wallpaper colors:** a theme that sets colors no longer gets Material You's; `[platform]
  dynamic_color = true` opts back in (D11e). afe5fad
- **Theming (D11):** views name roles, not raw colors: a `[palette]` name in a view is an error
  that names the roles of that color (D11g). A Card with no fill is `surface` edged in `border`, a
  Card that names its fill has no edge unless it names one (D11f), and a Card's gap is 0 (D3). Text
  and Icons that name no color take the role under them. `[field]` is `[defaults.TextField]`.
  docs/upgrading.md, "Theming". afe5fad
- **Components:** a `src/components.rs` the crate doesn't declare as `mod components;` is an error
  that names the line to add (D6). 7acccc8
- **View expressions:** one expression, no closures, blocks or statements, in `t()` arguments too;
  logic that needs more is a `fn` called as `self.…()` (D10a). A panic in one crashes the app, with
  the screen, expression and view line in the log (D10b). A number shown only in Text is no longer
  exported to the store: Rust writes it (D10c). d69afa9
- **twinui-notifications:** `take_opened()` is gone; a tapped alert reaches `on_opened(|id| …)`, on
  the UI thread (C5). a735228
- **Row:** `align` is across the row and `justify` along it; `Row(align: center)` is an error
  that names `justify: center` (D5). 2879e91
- **Reserved names:** a screen method named `close`, `destroy`, `to_string` or `hash_code` is an
  error (UniFFI's Kotlin and Swift objects own them). d2a642f
- **iOS:** two crates exporting one type name is a `twinui generate ios` error (iOS compiles
  every crate's bindings into one module). 01f4936
- **`with_foreign` methods:** one named with a Swift keyword (`open`) is a `twinui generate` error
  on both platforms (M4): UniFFI's C header can't hold it, and only Xcode used to say so. e320950
- **twinui-links:** the platform trait's `open` is `open_url`, and it gains `compose_text`
  (texts to several people): a test fake of `LinksPlatform` changes. 30db9f1, 4be2b8e
- **twinui-notifications:** `request_permission` takes a callback with the answer, and
  `NotificationsPlatform` gains `exact_alarms`: fakes change. 684000b, f427d90
- **twinui-photos:** `PhotosPlatform::pick` takes a `PickOptions` too: a test fake adds the
  parameter.
- **twinui-contacts:** `ContactsPlatform` gains `pick_phone`: a test fake implements it.
- **twinui-notifications:** `NotificationsPlatform` gains `open_exact_alarm_settings`: fakes
  change.
- **Backup is off:** a generated Android app has `android:allowBackup="false"` and data-extraction
  rules that exclude everything, so its data reaches neither Google's cloud nor a new phone
  (`allowBackup` alone doesn't stop a transfer from Android 12). An app whose users' data should
  follow them says `backup = true` in `[app]`. An app that relied on Auto Backup loses it on this
  release. f9f17c6 A generated iOS app does the same: Documents and Application Support are
  excluded from backups at every launch, so an app that relied on iCloud backup loses it too.
- **twinui.toml:** an unknown key in `[http]` is an error (a misspelled `[[http.pin]]` gave zero
  pins and no complaint), and so is an `id` that isn't an app id (`com.example.app`). f9f17c6
- **twinui-links:** `open`, `dial`, `sms` and `sms_to` take an answer instead of returning a bool,
  because iOS only knows once it has tried: `twinui_links::dial(number, |opened| …)`. The platform
  trait's `open_url` takes an id and answers through `links_open_finished`, so fakes change. Every
  answer, `compose_text`'s too, comes on the UI thread outside any action. 9b89d0f
- **twinui-notifications:** `cancel_all` on Android also takes down what already went off, as iOS's
  always did. 9b89d0f
- **twinui-http:** the Rust client refuses `http:` to a pinned host (`HttpError::Pinning`) and a
  redirect from `https:` to `http:` (`HttpError::NotPermitted`). An app that followed one loses it.
  0227fc2
- **Reading a screen from its own action:** `with_state` or a getter of the screen's model, from
  one of its own actions or reads, is a panic that says so. It was a deadlock. 383bb34
- **CLI:** `generate`, `build` and `run` refuse a CLI whose twinui-dsl isn't the app's (another
  version, checkout or commit) and an app whose twinui crates come from more than one release;
  `TWINUI_ALLOW_MISMATCH=1` goes on anyway. cea1ae9

- **Stricter checks (the compiler review):** what compiled and then lost something or failed in
  Gradle is an error that says what to write. docs/opinions.md has each rule.
  - Names: a field, getter, action or theme token that's a Kotlin or Swift keyword, names equal
    once camelCased (`item_1`, `item1`), a color and a text style with one name, and the reserved
    `update`, `with_state`, `shared`, `model`, `pending`, `notify`, `notify_all`, `wait`,
    `get_class`, `finalize`. `__twinui_` names are twinui's.
  - Modals: one in a `for` or a List row.
  - Numbers: negative lengths, past 1,000,000, `opacity:` past 1, `lines:` under 1.
  - `max_scale` is more than 1 (1 turned text scaling off, which the rule never allowed).
  - `enabled:` needs an `action:`, and nothing inside that takes its own taps.
  - `color:`, `placeholder_color:` and `padding:` need a styled TextField.
  - `fill:` on a Flow's child in an `if` or `for`, or from a look or default; a look's `fill: true`
    beside a fixed width. A Scroll in a Scroll or a List. A Native's argument it can't pass.
  - A component argument an expression can't read, or a parameter left out where nothing can go.

### Added

- **twinui-microphone** (Android): an open microphone. `start_foreground` runs a foreground
  service of type `microphone` with an ongoing notification and a Stop action
  (`ForegroundEvent`), so recordings keep hearing in the background on Android 14+;
  `MicOptions::open_mic()` records from `VOICE_COMMUNICATION` with `AcousticEchoCanceler` and
  `NoiseSuppressor`; `request_notices` for POST_NOTIFICATIONS. examples/voice "Listen in the
  background" and flows/background-mic.
- **twinui-speech:** `quiet_for()`, how long the app has been silent (`None` while it speaks or a
  tone plays), so a listening app drops its own voice.
- **twinui-whisper:** `TranscribeOptions::sized` (an encoder window and token cap sized to a short
  clip: 4 to 5x faster on 1 to 5 s clips), `collapse_repeats`, `examples/transcribe` (timings).
- **twinui-apps** (Android): whether an app is installed, its label, the launcher's apps, and
  `launch`/`view` in a new task; docs/reference/twinui-apps.md.
- **twinui-accessibility:** `[accessibility] dynamic = true` (optional): `set_readable` chooses the
  readable apps at run time, past twinui.toml's `packages` (then only the set before the first
  call), and the service's XML has no package filter. Default unchanged: `set_readable` only
  narrows. `AccessibilityPlatform::dynamic()` is new (a test fake implements it). CLI: capability
  metadata `android-resources-if` (an optional twinui.toml switch → raw resource values).
- **twinui-accessibility:** `A11yNode::source`, the platform node's id (window id and source node
  id), the same across reads, so a node is found again in a newer tree.
- **Three Android-only capabilities** for apps that drive the phone (each with a reference page in
  docs/reference/ and examples/driver, which drives Fixture Chat, a stand-in chat app, on the emulator):
  `twinui-accessibility` (an accessibility service: windows, node trees, actions, gestures, Back,
  the accessibility button, screen and lock state), `twinui-assistant` (the digital assistant's
  session as a bottom status card, and a fallback card activity) and
  `twinui-notification-listener` (other apps' notifications, Reply, content intents).
- **`android-resources`** in a capability's `[package.metadata.twinui]`: `string/<name>` or
  `bool/<name>` resources from the app's twinui.toml, for XML a manifest placeholder can't reach
  (an accessibility service's `res/xml`). Required, like `android-placeholders`.
- **Voice capabilities** (Android adapters; iOS answers Unavailable until it has its own):
  `twinui-microphone` (PCM frames streamed into Rust, headset preferred, silenced flag),
  `twinui-whisper` (whisper.cpp speech to text from a ggml model, any platform), `twinui-speech`
  (text to speech, done/stopped, tones), `twinui-installer` (PackageInstaller, silent updates),
  `twinui-sms` (send without the messages app, sent/delivered); `twinui_contacts::find` by name with
  `permission`/`request_permission`. Reference pages in docs/reference/twinui-*.md; the example is
  examples/voice (JNI bindings), with Maestro flows for each.
- **`android-cxx-shared`** in a capability's metadata: the APK ships the NDK's `libc++_shared.so`,
  and CMake builds find the NDK (`ANDROID_NDK_ROOT`).

- **JNI bindings on Android, opt-in:** `[android] bindings = "jni"` in twinui.toml (or
  `TWINUI_ANDROID_BINDINGS=jni` for one command) generates UniFFI's experimental
  `uniffi-bindgen-kotlin-jni` bindings instead of JNA's: no JNA in the APK, nothing registered at
  launch, and calls and callbacks 30–150× cheaper (docs/spikes/uniffi-jni.md). JNA stays the
  default. The generator parses sources, so an exported type a build script or a macro other than
  `screen!` makes isn't seen, and the app crate depends on every UniFFI crate in it directly
  (docs/reference/android-bindings.md).
- **`twinui bench --compare` more than once:** three apps or more, every one interleaved with the
  others, each compared with the first.
- **`twinui new <dir>`**: a starter app that builds and runs on both platforms as it is. Home (a
  List) and Detail (opened with a `#[param] id`), a component, a theme with light and dark roles,
  a catalog with a plural, an icon, model tests, a Maestro flow, a README, and a mise.toml with
  twinui's toolchain and Maestro. twinui is a git dependency at the CLI's own commit (`--rev`,
  `--tag` for another; `--path <checkout>` for working on twinui and an app together), and
  .cargo/config.toml fetches it with git while the repository is private. `--name` and `--id`
  are checked for both stores (no `_` in an id, no Java keyword part). docs/getting-started.md
  walks through it. f6ea12c
- **Shipping to iOS from the CLI.** `twinui run ios [--device <udid|name>] [--release]` builds for
  the simulator, boots one if need be (the booted one, else the newest runtime's first iPhone),
  installs and starts the app and prints its output (Rust's `log` lines and panics, NSLog) until
  Ctrl-C. `twinui build ios --archive` builds the Release configuration for devices into an
  .xcarchive and exports a signed .ipa, never uploaded, with `[app]`'s version and build and the
  app icon; twinui.toml's new `[ios]` signs it: `team` (or TWINUI_IOS_TEAM), `export`
  (development, ad-hoc, app-store, enterprise), automatic signing by default, a manual `profile`,
  and `provisioning-updates = false` to keep automatic signing off the team's account.
  `twinui doctor` checks Xcode, xcodegen, a simulator runtime, the team's signing identities,
  the profile (team, app id, kind, expiry, and the capabilities' entitlements) and a keychain
  locked over SSH. docs/using-twinui.md, "iOS".
- **Inputs:** Picker, Segmented, Slider and DatePicker, the platform's own controls bound to a
  field as Toggle is, so an app needs no `Native` for them. `Picker("Size", bind: size, options:
  ["Small", "Medium", t("sizes:large")])` (Material's exposed dropdown, a SwiftUI menu) and
  `Segmented(bind: unit, options: units, label: "Units")` (SegmentedButton, a `.segmented`
  Picker) bind a `u32` index into options written in the view or a `Vec<String>`;
  `Slider(bind: volume, min: 0, max: 10, step: 1, label: "Volume")` binds an `f64`, read by
  TalkBack and VoiceOver as the number Rust writes (or `value:`) rather than a percentage;
  `DatePicker("Birthday", bind: birthday)` binds a `twinui::Date`, a `twinui::Time`, or an `i64`
  moment (ms since the Unix epoch) with `zone: local` or `zone: utc` (Material's DatePicker and
  TimePicker dialogs, SwiftUI's compact DatePicker). Each takes `enabled:`, `color:` (its accent)
  and the size and margin parts of the box. The checker names what to write for a field of the
  wrong type, a missing `label:`, `options:` or `zone:`, and a `step:` that doesn't divide the
  range. examples/gallery's Inputs screen has every attribute, and its flows/inputs.yaml sets
  each on both platforms.
- **`twinui::Date` and `twinui::Time`:** a day and a time of day in no time zone, what a
  DatePicker binds: `Date::new(1990, 7, 14)`, `Date::today()`, `Time::new(7, 30)`, ISO 8601 when
  shown (`Text(birthday)`: "1990-07-14"). A state field may also be a `u32` or an `i64`, and a
  record's field a `u32` or an `i64`; Rust writes them as text, as it does an `i32`.
- **Pictures from the web:** `Image(url: post.avatar, placeholder: "person.circle", failure:
  "broken.png", label: "Author")`. `url:` is an https: address in a String of the state (a field,
  a method, a row's field, an expression); `placeholder:` shows while it loads and while the
  String is empty, `failure:` when it doesn't load (default the placeholder), each an asset or an
  Icon's symbol; a color behind it is `background:`. It's decoded at the size it's shown, kept in
  memory and on disk (250 MB), not loaded again as a row scrolls back, and cancelled when a row
  leaves. https: only, on both platforms: an http: address, or a redirect to one, is the failure.
  A host with `[[http.pins]]` keeps its pins. Android: Coil 3 over HttpURLConnection, added only
  to an app that has one; iOS: the runtime's loader on URLSession and ImageIO
  (docs/reference/elements.md, "Image"). The checker refuses a url that isn't a String, a
  literal one (an asset's job), `asset:` with `url:`, and a placeholder on an asset.
- **Route parameters:** fields of a screen's state marked `#[param]` make `<Screen>Route`, pushed
  as `twinui::navigation::push(NoteRoute { id: 42 })`. rustc checks it like any struct literal,
  and a screen with parameters has no `ROUTE`. The model gets them each time its entry comes to the
  top (pushed, back to it, its tab chosen, restored), before `on_enter`. A `Param` is a String,
  bool, integer, float or an Option of one.
- **Tabs:** a view can be `Tabs { Tab(Screen, title:, icon:, badge:) … }`, Material's
  NavigationBar and SwiftUI's TabView, each tab a stack of its own in Rust. Reselecting a tab pops
  it to its root; Android's back leaves a tab's stack, then goes to the first tab; a tab switched
  away from covers its top screen (exit, then enter when it's chosen). The screen's `ROUTE` is a
  `navigation::Tabs`; `select_tab`, `selected_tab`. docs/using-twinui.md, "Navigation".
- **Restored navigation:** `restore-navigation = true` in `[app]` keeps the navigation (every
  stack, the parameters, the chosen tab) while the app is in the background (Android's saved
  instance state; on iOS a file written as the scene goes to the background), so the app comes
  back on its screens after the OS ends it there. Off by default: a screen its opener fills in
  can't fill itself in a new process.
- **examples/navigation:** tabs with a badge, typed routes, `twinnav://` links, restored
  navigation, and Maestro flows for each on both platforms.

- **A start off the main thread:** `start-in-background = true` in `[app]` runs the app's `start` on
  a thread of its own while the main thread prepares the first frame (Android: the activity and
  its window; iOS: the background frame). The first screen waits for it, and so does everything
  else that touches the app, in the order it came: links, tapped notifications, activity results,
  configuration changes, the notification receivers and service, and what Rust and the adapters
  post to the main thread. PostHog's setup stays on the main thread. With it and the R8 change,
  measured on a production app port (twinui vs the Kotlin Multiplatform original), TTFD on
  Android is −23 ms against KMP and its main-thread CPU level with it.
- **Baseline Profiles (Android):** `twinui profile android` records the app's Baseline Profile and
  startup profile on a connected API 33+ emulator or phone (a cold start to the first screen) and
  keeps them in the app's `android/`; every build ships them, with profileinstaller, and R8 lays
  out the startup classes first. Without one an adb-installed release build runs interpreted
  (`status=verify`). On the API 36 emulator (Macrobenchmark, `none` vs `baselineProfile`) a
  production app's cold start to its first screen took ~100 ms less (1,472 → 1,371 ms) and its
  main thread 35% less CPU (306 → 200 ms). 146a8f1
- **Benchmarks (Android):** the generated `baselineprofile` module has a Macrobenchmark
  `StartupBenchmark` (time to initial and full display, main-thread CPU; `none` and
  `baselineProfile`), and an app's own journeys from its `android/baselineprofile/`. The runtime
  reports the app fully drawn once the first screen has entered. 696a368
- **CLI:** `twinui bench`: an app's startup and scrolling, measured the same way on Android and
  iOS from the OS's own numbers (Perfetto's launch events, main-thread CPU and FrameTimeline on
  Android; the launch measurement and the main thread's update cycles on an iOS simulator, whose
  hitches need a device), around Maestro
  journeys, against another installed app, with each iteration in `target/bench/<run>/results.jsonl`
  and a table of medians and bootstrap 95% CIs (docs/using-twinui.md, "Measuring startup and
  scrolling").
- **iOS performance tests:** `twinui build ios --perf` (and `generate ios --perf`) adds XCTest's
  cold launch and scrolling tests, a UI-test target in the app's scheme; twinui.toml's
  `[bench] scroll-through` names the `id:`s tapped to reach the screen scrolled (docs/using-twinui.md,
  "Measure it"). Without `--perf` the project is as before.
- **Elements:** `Modal` (the app's own dialog: `shown:`, `on_dismiss`, `scrim`, `max_width`,
  `dismiss_outside`), `Flow` (wrapping chips), `Progress`, `Photo` (a file or URI, with
  twinui-photos), and `Native("Name", …)`: the app's own @Composable and SwiftUI View for what no
  element does, the one sanctioned exit from "the app holds only Rust" (C2). 72094d9, 6b1d422,
  924e6ce, 253c01e
- **Shared attributes:** margin (`margin`, `_x`, `_y`, `_top`, `_bottom`, `_start`, `_end`), the same
  for `padding`, `frame`, `width`, `height`, `min_width`, `fill`, `shadow`, `radius`, `background`,
  `border`, `border_width`, `border_style`, `opacity`, `action`, `label`, `enabled` and `dimmed`, on
  every element that has the part (docs/reference/elements.md lists each), and given at a
  component's use they go on its root (D9c). A childless `Box` is a shape (D9e), the `card` look goes
  on anything (D9f), and a slot may sit in a Row or a Flow. 82faf81, ceea417
- **Numbers:** `gap`, `radius`, `lines`, `tracking`, `thickness`, `max_width` and every other number
  take `if` and Rust expressions, as `padding` did. 82faf81
- **Attributes:** Card `enabled`, `border_style: dashed`, `progress`/`progress_color`;
  `Scroll(padding:, scrolled:)`; styled TextFields; Row `align: top`; `List(key:)` for row
  identity (opt-in, L1); and more, all in the generated reference
  (docs/reference/elements.md, D7). 6e0baf0, 261fed4, 83cdb87, 0610e44, 1725111
- **View expressions:** a single Rust expression wherever a view reads a bool, words or a number
  (`if !items.is_empty()`, `Text(format!("{}/{}", done, total))`, `Progress(done as f64 / total as f64)`),
  compiled into a method of the state so rustc checks it (D10). A row's expressions reach the
  native side in one generated record per row (`ItemsRow` for a List of `items`, D10d). ba89c7b, d69afa9
- **Values chosen by the state:** colors, numbers, keywords and Icon symbols take `if … { a } else
  { b }` (`background: if overdue { error } else { accent }`), so the element stays one element and a
  field keeps its focus. 5eef116
- **Bindings:** `field == "value"` as a bool and `set(field, "value")` as an action; a state
  field of a record type holds a whole form. ab60c4a
- **Components:** `src/components.rs` components every screen can use, optional parameters
  (13679d5, f427d90). Components take children: `children` in a body, a named slot written alone,
  `?` for optional, each filled at the use; one with children is generated as a Compose function
  and a SwiftUI View (D9j). 81d9939
- **Theme:** `[defaults.Element]` (what every element of a kind gets) and `[look.name]`, with
  `look: [a, b]` on any element (D3, D4) (2879e91, f427d90). `[palette]` for raw values with `[colors]`
  roles over them, light and dark, an `on` role for what sits on a fill, `white@40%` alphas; core
  color and type roles that become Material's theme and iOS's tint (D11d); `max_scale` per text
  style (D11i); `[platform] dynamic_color` (D11e). afe5fad
- **Editor support:** rust-analyzer sees inside `view { }` (completion and hover, also inside
  expressions); errors list what there is (D1). 7ad2010, 72ee69e
- **Runtime:** `twinui::task` (work off the UI thread on a built-in pool, `tokio` feature
  opt-in, A1), `Loadable`, `update()` from any thread (4ca4e17, e1801cb, 325f845);
  `twinui::platform` (data dir, locale, dark mode, `format_date`, incoming links through
  `on_link`) (13679d5, d071eca, 31ac25d).
- **Translations (D13):** i18next JSON catalogs named by twinui.toml `[i18n]`, compiled in and
  checked when the crate builds: keys, placeholders, plurals and contexts. `t("ns:key", name: value)`
  in views, `t!` in Rust, `{ t = "app:name" }` in twinui.toml, `shipped` languages for a release,
  `set_language`, and the OS's locale files from the CLI. a91fcaf, 956e3b6
- **twinui.toml:** `start` (an exported function run once at launch, before any screen) and
  `links` (URL schemes the app opens). 13679d5, d071eca
- **Capabilities:** twinui-contacts (pick and import), twinui-photos (camera and library),
  twinui-haptics, twinui-posthog (analytics), twinui-http (the platform's client by default,
  ureq + rustls with `rust`). fddd25a, 924e6ce, e6fedd8, f427d90, d7d04ff, dc9ef07, 91382c5
- **Certificate pins:** `[[http.pins]]` in twinui.toml become the platforms' own config, held by
  both HTTP clients; a failure is `HttpError::Pinning` (N1). ad811d6
- **CLI:** `twinui doctor`: this CLI against the app's twinui (the release the app asks for, the
  one it gets, whether every twinui crate is that one, whether a pinned tag is that release),
  the pinned platform versions, the next Google Play targetSdk deadline, the tools. Capabilities
  may declare Maven repositories and R8 rules; a capability only in dev-dependencies stays out of
  the app. cea1ae9, 91382c5, e2db36c

- **Exact alarms:** `twinui_notifications::open_exact_alarm_settings()` takes the user to the
  system's page for them (Android 12 and up; false where there's nothing to open), and alerts
  already scheduled turn exact the moment it's allowed, with no restart. examples/notes asks with
  it.
- **Splash (Android):** every generated app shows its launcher icon from the first frame of a
  launch, on the color its first screen fills, light and dark, until that screen is drawn
  (`androidx.core:core-splashscreen`). It comes from `assets/icon.png`, `icon-background` and
  theme.toml's `background`; there's nothing to set, and without an icon it's Android's default,
  as in the launcher.

### Changed

- **Navigation:** `push` and `reset` take `impl Into<Route>` (a `ROUTE`, a route struct, a tab
  screen's `ROUTE`), so `push(X::ROUTE)` compiles as before. A screen pushed before the host
  starts the stack (a link the app was opened with) now lands above the root, so back goes to it,
  rather than being the root itself. The native hosts observe `NavigationHost` (the whole
  navigation as `NavigationState`); `NavigationObserver` still gets the screens showing by name.

- **Capabilities: one system UI at a time.** twinui-contacts' and twinui-photos' `pick`,
  twinui-links' `compose_text` and twinui-notifications' `request_permission`: a call while one is
  showing (a double tap) shows nothing and is answered at once with `Cancelled` (the permission:
  whether notifications are allowed now), and the one showing keeps its answer. Before, the second
  call took the first's answer, the first never heard back, and Android stacked a second picker.
  `request_permission`'s answer also comes through `on_main` now, never before the call returns.
  docs/contributing/capabilities.md, "One system UI at a time". 6a39933
- **Android release builds:** R8 shrinks the UniFFI bindings like any code, keeping only what JNA
  reaches by reflection and the native methods' names. JNA registers every native method of a
  component on the main thread when the app first uses it, and the ones nothing called were most:
  a production app port registers 489 at launch instead of 1,525 (its TTFD against the Kotlin
  Multiplatform original −20 ms, from −11). f006bc9
- **twinui-notifications:** alarms are exact where the phone allows it, which adds
  `SCHEDULE_EXACT_ALARM` to the app's manifest, and on the elapsed-time clock, so changing the
  phone's time doesn't move them. A `time_sensitive` alert is `CATEGORY_ALARM`, which Do Not Disturb
  lets through. Tapping the ongoing notification reaches `on_opened` with id 0. 9b89d0f
- **Lists cross as splices:** only the rows that changed reach Compose and SwiftUI, so a big
  list's update costs its change, not its length (docs/spikes/lists.md). 1725111, 8913ee0
- **Big views are split** into composables and Views of their own (over 40 lines, a list's rows
  too: a row's piece takes the row's item and index), under the JVM's method-size and ART's compile
  limits (C4). 1f0d852, 3428c5a
- **Long runs of small elements are cut too (Compose).** A list of elements that would weigh more
  than 6,000 dex code units where it's written, by an estimate made from the view's tree
  (`lower::PART_BUDGET`, `Node::weight`), after its 40-line pieces moved, is cut into runs of
  consecutive elements, each a private composable of its own; in a component's function a run
  takes the function's parameters and slots. ART compiles no method over 10,000 code units (it
  skips it silently; from 16,383 it logs "Method exceeds compiler instruction limit"), JIT or ahead
  of time, Baseline Profile or not: the gallery's screen, a Scroll of some 200 elements none of
  them a piece, was 32,337 in a debug build and 15,888 in a release one, and always ran
  interpreted. Now no method in any example is over 5,344 (debug). SwiftUI is unchanged. 496f509

### Generated code

- **Inputs are the runtime's:** a Picker, Segmented, Slider or DatePicker is one call to a
  function in the runtime's TwinInputs.kt and TwinInputs.swift, named in full in Kotlin so a screen
  without one imports nothing new. A `twinui::Date` crosses to Kotlin and Swift as its days since
  1970-01-01, a `twinui::Time` as its minutes since midnight (an `Int`, an `Int32`).
- **examples/notes:** its focus length is a `Slider`; the `Native("FocusSlider")` and its Kotlin
  and Swift are gone.
- **Image(url:)** is `TwinRemoteImage(…)` with `TwinStand` placeholders in Compose (imported only
  by a screen that has one) and `TwinRemoteImage(url:size:shape:label:placeholder:failure:)` in
  SwiftUI; the gallery's and feed's goldens show them. A screen without one is unchanged.
- **The hosts show navigation entries:** `TwinNavHost` (Android) and `TwinNavRoot` (iOS) show
  each screen through a generated `TwinRoute(key)`, which tells it its entry (`Note#7`); the
  lifecycle goes by entry, so two visits to one screen are two. Android's back calls
  `navigationSystemBack`. Screens' own generated code doesn't change (the ported app's goldens are
  byte for byte the same); a tab screen's is a call to the runtime's `TwinTabs`.

- **Android icons are `TwinIcon`** (the runtime's), not Material's `Icon`: drawn the same, pixel
  for pixel, but every Icon of one vector at one size draws one immutable bitmap. Material's gives
  each Icon a mutable bitmap of its own, which the renderer re-pins every frame: a production app's list of 60
  rows held 160 of them while scrolling. On the emulator the scroll's p99 frame went from
  93–129 ms to 36–44; its median didn't move. 9899b15
- **Android projects** get a `baselineprofile` module, the `androidx.baselineprofile` plugin and
  profileinstaller on the app. 146a8f1

- **The first iOS builds (2026-11-06):** in SwiftUI only, the ported app's Kotlin is unchanged. An Icon's
  `size:` is the box the symbol fits, not a font size. A container with an `id:` is an accessibility
  container, so it keeps its children's IDs. `enabled:` on an element with an `action:` disables the
  tap's Button. A multi-line field's placeholder wraps. A Modal centers on the screen, holds
  VoiceOver, and a Modal in a Modal-rooted component's slot draws once. Scroll content is the
  viewport's width, and dragging it closes the keyboard. A Text's state-chosen weight under a theme
  style compiles.
- The shared attributes are one chain: `around` and `boxed` in kotlin.rs, `dress` in swift.rs. A
  Card is a Column; `Card { Text }` flattened in an app's view is one node in the generated code.
  SwiftUI clips to `radius:` as Compose does, and `.padding(0)` is gone.
- iOS: an `action:` is a plain Button around the element (`.twinTappable`, a new runtime file), so
  a press shows, as Android's ripple does (D9i). A List's `on_select:` row too.
- **The gallery's Scroll is seven runs** (`GalleryPart13`–`GalleryPart19`, each named by its first
  test ID): only the gallery's Kotlin changes. An app with long lists of small elements gets runs
  where they're written: in the ported app, three screens' slot content is cut, though
  none of its composables was past ART's limit (the biggest, 7,976 code units). Its Swift doesn't
  change. 496f509
- Every screen's Compose and SwiftUI changed with the hooks, splitting, splices and expressions
  above: diff `crates/twinui-dsl/tests/golden/examples/` between the tags for each example app.
- Compose stores refresh on the main thread (4ca4e17); test IDs show as resource-ids inside
  dialog windows too (3984af6).

- The model's private `read`, `write` and `lock` are `__twinui_…`: nothing an app calls.
- iOS: a TextField or Toggle that doesn't fill gets `.fixedSize(horizontal: true, vertical: false)`,
  and the overlay writes the `if`s around a Modal. Compose: a Rust-computed `margin:` or `padding:`
  is `coerceAtLeast(0.0)`, and computed `lines:` `coerceAtLeast(1)` (`max(…, 1)` on iOS). The ported
  app's generated code doesn't change.
- A screen's root reads `fill:` by the normal rule in the generated code (D9d), but a running Android
  app doesn't show it: the host gives the root the whole screen, so a root Row or Column laid out the
  same with no `fill:`, with `fill: true` and with `fill: false`, and a root Flow the same, before and
  after (measured on an emulator). No example's generated code changes. 4211697

- **Android:** `MainActivity` calls `installSplashScreen()` first, the manifest names
  `Theme.Twin` and `Theme.Twin.Splash` (res/values/twin_splash.xml), and a light app's window is
  no longer Material's dark default under the first screen.

- **iOS:** the app's first frame is the theme's `background` alone (the system's without one, as
  the generated launch screen), and `TwinNavRoot` builds the NavigationStack and the first screen
  on the next turn of the run loop. iOS starts its launch fade at an app's first frame, so the
  screen is now built under the fade instead of before it: a production app's first screen
  settles about 70 ms sooner on the simulator. `on_first_frame` on iOS waits for the first
  screen's frame, as on Android. No screen's generated code changes. 98831cf

- **Android:** the app icon is `res/drawable-xxxhdpi/twin_icon_foreground.webp`, 768 px, the largest
  Android draws it, in place of the PNG `assets/icon.png` copied into `drawable-nodpi`. A production
  app's release APK is 288 KB smaller. iOS still takes the 1024 px source.

### Platforms

- Coil 3.6.3 (coil-compose, coil-network-core; no OkHttp) in an Android app with an
  Image(url:), and nowhere else. `twinui doctor` prints it.

- UniFFI 0.33.0 (was 0.32.2). On Android its JNA bindings no longer build a JNA `Structure`
  for each call's status, only for a call that fails (upstream #3011): an empty call went from
  13.8 µs to 0.16 µs on the x86_64 emulator (docs/spikes/uniffi-jni.md).

Unchanged: AGP 9.4.1, Gradle 9.8.0, Kotlin 2.4.20, Compose BOM 2026.09.00, compileSdk 37,
targetSdk 36, minSdk 26 by default, iOS 17.0, Swift 5 mode, wgpu/naga 30.

### Fixed

- **An Icon, an Image or a Photo that fills is drawn at its `size:`, at the start, on both.**
  Android centered a filling Icon's symbol in its share of a row and stretched a filling picture
  to it (a 24-tall strip as wide as the share); iOS drew both at their size at the start. `size:`
  is what's drawn and `fill:`, like `width:`, the box around it (docs/opinions.md), so Android
  now does as iOS does. The card look's Icon, which fills, moves its symbol to the start too.
  The gallery's golden is the only one that changes.
- **Android: a Toggle with `fill: false` keeps its natural width.** Its words were weighted, so
  the Toggle was as wide as it was offered and what came after it in a row got nothing; it is its
  words and its switch now, as on iOS. The gallery's golden is the only one that changes.
- **The gallery's rows fit a phone.** "Fills the row" went a letter to a line on both platforms
  (a 280-wide natural field beside the rest left it nothing), and "What fills" ran off an
  iPhone's edges and went a letter to a line on Android. The field there is 120 wide, the long
  row is four, and `examples/gallery/flows/rows.yaml` holds the first.
- **A mistake in a shared component is reported at its line.** One in src/components.rs (an
  unknown attribute, a style the theme doesn't have) was reported at the whole `screen!` that used
  the component, since `screen!` reads that file. `components!` now also defines a hidden macro
  with its tokens, and a screen with errors is checked again through it with their spans in
  src/components.rs (`crates/twinui/tests/component_errors.rs` pins what rustc shows).
- **`twinui doctor` per platform.** On a Mac set up only for iOS it failed on the Android checks
  and exited non-zero. It now lists the tools under a heading per platform and counts a problem
  only for the platforms in scope: `--platform android|ios` if given, else each that builds on
  the machine (Android anywhere, iOS on a Mac). The app's own checks count either way, and a
  failure on one platform names the command that checks the other alone.
- **docs/reference/elements.md says what the checker takes.** It listed `display`, `label` and
  `small` as styles a view names without the app's own, and `round` as a built-in radius; the
  checker takes `title`, `headline`, `body` and `caption` alone (the others once theme.toml's
  `[text]` has them), and `round` is a `[radius]` token (`twinui new`'s theme has it). The
  reference's table now says which is which, from the checker's list (`PLATFORM_TEXT_STYLES`),
  and tests/reference.rs holds the two together.
- **iOS: every screen on the theme's `background`.** It colored only the launch screen and the
  first frame; behind each screen was the system's white or black. Now TwinRoute puts it behind
  every screen (the stack's root, each pushed one, a tab screen and each tab's), safe areas
  included, as Android's Surface does, and a List no longer paints the system's background over
  it (`.scrollContentBackground(.hidden)`, as a LazyColumn is transparent). A theme without
  `background` keeps the system's. App.swift's goldens are crates/twinui-cli/tests/golden/; the
  gallery's theme has a `background` now, to show it.
- **twinui-contacts, twinui-photos: answers on the UI thread.** The app's closure ran on the
  adapter's thread, and with no platform installed inside the action that called `pick`, where an
  `update()` panics. It now comes through `twinui::task::on_main`, as twinui-links' does. f2339f4
- **iOS: a picker swiped away answers.** Contacts' and photos' pickers and links' message
  composer answer `Cancelled` when swiped away (UIImagePickerController doesn't report it
  itself), and `Failed` when UIKit won't present from the screen in front. 8fe4725, c90ba5a
- **iOS:** the app's Rust static library builds its C (ring's, say) for iOS 17.0, the app's
  deployment target, not the SDK's (27.2 with Xcode 27.2: the linker warned of each object, 24 in
  feed's device build).
- **Android: no empty first screen.** The process's first screen runs `on_enter` as it first
  composes, as iOS's `onAppear` does, so the first frame after the splash has what it loaded:
  a production app's first screen showed one frame without what it loaded (~0.1 s on the
  emulator). a880946

- **CLI:** `twinui build ios --release` builds the Release configuration (for the simulator); it
  built Debug, as `--release` reached only Android.
- **iOS: WebP image assets show.** check.rs accepted `Image(asset: "logo.webp")` and the CLI put
  the file in an image set, which Xcode's asset catalog drops with only a warning ("not a valid
  extension"): the app built and the image was blank. A WebP now ships as a file of the bundle
  (`Sources/Images/twin_asset_<stem>.webp`), and the SwiftUI is `Image(uiImage: UIImage(named:
  "twin_asset_<stem>.webp") ?? UIImage())`; PNG and JPEG assets stay in the catalog. Android was
  right already (a WebP drawable).
- **Image assets:** an asset whose format changed (logo.png, now logo.webp) no longer fails the
  next Android build with a duplicate resource: the CLI removes the `twin_asset_` drawables, image
  sets and bundle files an earlier build left, the old file of a changed asset and the whole of a
  removed one.
- **iOS:** a component with children used in a Row beside something that fills, and what a use
  puts in a slot in a Row, keep their natural width first, as they do written in place (a
  component as a function of its own lost `.layoutPriority(1)`). No example's generated code
  changes. 8634614
- **iOS:** the generated project links (arm64 simulator only; a catalog of images without an icon),
  no screen shows a system navigation bar over its own header, and Rust's `log` lines and a panic's
  one line reach NSLog (only Android had a logger).
- `t()` with a row's argument compiles: it read `t_a_b.label`, and Gradle failed.
- iOS Modals keep their context: the `if`s around them, their `id:`, one draw of a Modal in a Modal.
- A slot's children take the fill around the slot, and uses on different fills get functions of
  their own, where they took the first's colors. A fill with an `on` works in a theme without `text`.
- A component's parameter reads its argument after `..` and in format captures (they read the
  state's field of that name), and `C(k: 3)` in `n + k` stays `3`.
- Rows named `store`, `object` or the like, `r#type`, and names UniFFI re-cases (`FAQ`, `URLItem`,
  `K02ARow`) compile; a field `read`, `write` or `lock` no longer clashes in Rust.
- `set_language` reaches rows: stores are told the lists its row expressions changed, and their
  patches bring them.
- `Native(…)` passes a held record's field. `id:` on a `for` reaches its rows on Android.
- `fill: false` on a TextField or Toggle holds on iOS, and `Flow(width:)` on Android.
- `Spacer` in a Box or Flow, control characters in a literal, comment text in an id and two
  `on_change:` fields on one binding no longer fail Gradle.
- A format's named argument (`format!("{x}", x = count)`) is no longer called an assignment.
- `Text("x", color: a, color: b)` says it's given twice.

- iOS text styles follow Dynamic Type and keep their line height (D11a). afe5fad
- iOS couldn't build an app with twinui-links (a Swift keyword in UniFFI's C header). 30db9f1
- Dialog content keeps its taps; iOS reorder ends on cancel. d4ae933
- A panic in a task's work ends only that task (325f845): in `blocking` work too, whose task used
  to run for ever, and in a `Loadable` it's now the load's `error`, not `loading` for ever. 7bf166d
- A task's job that posts itself again no longer holds the UI thread: a drain of the queue runs
  what was queued when it started. 7bf166d
- `navigation::push` does nothing when the route is already on top, so a double tap can't leave
  back on the screen it just left. 7bf166d
- A new language reaches a list's rows: a row expression kept the old one. 383bb34
- Certificate pins in the Rust client: a pin matches only certificates on the signed path from the
  leaf, not any the server staples beside it, and a pinned IP address is checked. 0227fc2
- The rustls-platform-verifier AAR and its cleartext CRL hosts come only with the `platform-verifier`
  feature. They reached every app on twinui-http, through the pins' config and through the AAR's
  own manifest. Capabilities declare such things under `android-features`. f9f17c6
- iOS's `open` reports what happened: an iPad said a call had opened before trying (not run on a
  device). 9b89d0f

### Maintainers

- **For newcomers:** docs/getting-started.md (from installing the tools to release builds, every
  command run on Android and the iOS simulator), CONTRIBUTING.md (the layout, the checks and what
  CI runs, goldens, conventions, design changes, adding an element), a README for a first read
  with the details in docs/how-it-works.md, and docs/contributing/issues/: a draft issue per
  capability spec and per CLI gap (G1–G8), not filed. `scripts/verify android` and `ios` build
  `twinui new`'s app too. b08f3d5
- `examples/feed/flows/pictures/run android|ios`: Image(url:) on a device against an HTTPS
  server of its own (a test CA trusted for the run): placeholder, picture and failure cropped and
  checked by color; 200 rows scrolled down, up and down with each picture served once; a fling
  with slow answers, which the server sees cancelled.
- **examples/capabilities** installs twinui-contacts, twinui-photos, twinui-haptics and
  twinui-posthog, which no example did, so `scripts/verify` compiles their Kotlin and Swift; its
  flows (contacts, photos, haptics-analytics) drive them on the emulator and the simulator. e7e2ff3
- docs/versioning.md's native-runtime row lists what iOS adapters use (`TwinStart.afterStart`,
  `TwinStart.post`); it said they used nothing. `native_runtime.rs` reads the Swift adapters too.
  3a1ae20
- `scripts/verify ios` builds every example for the simulator.
- `twinui bench`'s hook server goes on past a connection that isn't a hook (T3's server scans new
  ports, and its probe ended the server, so the bench hung on its first iteration); the gallery
  has a `[bench]` scroll journey. 42f8c3d, 343e524
- **The ported app moved out.** The production app ported whole here from Kotlin Multiplatform
  is in its own private repository, pinned to a twinui commit, where its flows pass and its generated code matches what twinui's goldens held byte for byte. Why: twinui
  is the framework only, for apps in their own repositories (the owner's decision). The app
  depends on twinui from git as any app does, and twinui's checks and CI no longer reach into a
  private app's checkout (M3's own workspace, the checks that skipped without it, a catalog-less
  parse for its goldens). With it went its goldens, its check and flow scripts, the emulator
  memory scripts, scripts/verify's stage for it, its build doc, and scripts/ui-diff's comparison
  with the hand-written app (`ui-diff base <ref>` stays, on examples/gallery). Three of its screens,
  kept for a while as an example, went too, with the comparisons and reports about
  it. The tests that used the app as their big input
  (`split_screens_are_the_whole_screens_cut_up`, `component_functions_are_the_components_written_in_place`,
  tests/lower.rs) read a test-only app instead, crates/twinui-dsl/tests/big-app, and the
  splitting test also cuts every screen at 20, 10, 5 and 1 lines.
- examples/gallery (every element, attribute and keyword, held to it by tests/coverage.rs),
  examples/feed and examples/biglist; goldens of every example's generated code.
- `scripts/swift-check-linux` (parse all Swift, typecheck bindings and stores on Linux),
  `scripts/semver-check` (cargo-semver-checks on the runtime and capabilities),
  `scripts/release`.
- `scripts/editor-check`, the `editor` stage of scripts/verify and CI (D2): starts the toolchain's
  rust-analyzer on the gallery and holds its hover, go to definition and completion inside
  `view { }` to scripts/editor-probes.json, with a deadline, so a change in rust-analyzer or in
  `rust::view_refs` fails the build instead of quietly costing the editor. 766ab4f
- The attributes are one table, attributes.rs: each with what it takes, the elements that take
  it and its words (M5). The checker reads an element's attributes from it, and the reference,
  `twinui::view` (the editor's completion and hover) and tests/coverage.rs are made from it.
- CI (.github/workflows/ci.yml): tests, goldens, the editor check, the Linux Swift check and every
  example's Gradle build; the macOS job waits for the owner's Mac (M2).
- docs/versioning.md has a row for the native runtime a capability builds on (`TwinResult`,
  `TwinRuntime`'s application, activity and `onIntent`), held to what the adapters here use.
- `lower.rs`, a layer between the checker and the emitters: both print one tree, with what they'd
  each decide (fill, parents, row scope, a piece's parameters, defaults) decided once, and
  tests/lower.rs asserts on it. README.md, "The pipeline". 710cb5f
- docs: decisions.md, opinions.md, versioning.md, releasing.md, using-twinui.md, upgrading.md,
  and the networking, lists and async spike reports in docs/spikes/.
