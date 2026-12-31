# Using ferrotwin in your app

For a team building an app on ferrotwin, outside this repository. You write Rust: the screens'
state, actions and layout (`screen!`), the app's name and id (`ferrotwin.toml`), and optionally a
theme. The `ferrotwin` CLI generates the Android (Compose) and iOS (SwiftUI) projects under
`target/ferrotwin/<app>/` and builds them. You don't edit what it generates.

The examples in this repository (`examples/notes` is the small one) are apps like yours, except
that they take ferrotwin by path.

## What you need

- Rust, with the Android targets: `rustup target add aarch64-linux-android x86_64-linux-android`
  (and `aarch64-apple-ios aarch64-apple-ios-sim` on a Mac);
- [cargo-ndk](https://github.com/bbqsrc/cargo-ndk) (`cargo install cargo-ndk`);
- a JDK 17, and the Android SDK (`ANDROID_HOME`) with an NDK (`ANDROID_NDK_HOME`, or
  `$ANDROID_HOME/ndk/<version>`), platform 37 and build-tools 36;
- for iOS, a Mac with Xcode and `xcodegen`.

ferrotwin's own [mise.toml](../mise.toml) pins all of these; copying it into your app is the quickest
way to the same toolchain (`mise install`, then `sdkmanager --install "ndk;29.0.14206865"
"platforms;android-37.0" "build-tools;36.0.0"`). `ferrotwin doctor` says what's missing.

## A new app

`ferrotwin new <dir>` writes a starter app with all of this (two screens, a theme, a catalog, tests and
a flow), pinned to the CLI's own release (or, for a CLI built from git, its commit): [getting-started.md](getting-started.md) walks through it.
This section is what's in it, by hand.

### 1. The CLI, of the release you use

Pick a release from [CHANGELOG.md](../CHANGELOG.md). The CLI and the crates must be the same one:

```sh
cargo install --locked ferrotwin-cli --version =0.6.1
ferrotwin --version                # ferrotwin 0.6.1
```

(Or from git, any release or commit: [versioning.md](versioning.md#pinning-an-app-to-a-release).)

### 2. The crate

```sh
cargo new --lib myapp && cd myapp
```

`Cargo.toml`:

```toml
[package]
name = "myapp"
version = "0.1.0"
edition = "2024"

[lib]
# lib: your tests; cdylib: Android. `ferrotwin build ios` makes iOS's static library itself.
crate-type = ["lib", "cdylib"]

[dependencies]
# Exactly the CLI's release: the crates and the CLI move together (versioning.md).
ferrotwin = "=0.6.1"
# On ferrotwin's UniFFI minor version: one library, one set of bindings (ferrotwin doctor fails on two).
uniffi = "=0.33.0"
```

`ferrotwin.toml`, beside it:

```toml
[app]
id = "com.example.myapp"     # the Android application id and the iOS bundle id
name = "My App"              # under the icon
version = "1.0.0"            # what the stores show
build = 1                    # versionCode / CFBundleVersion: raise it for every upload
root = "Counter"             # the screen! the app opens on
# Optional:
# start = "start"            # a #[uniffi::export] fn the app calls once at launch (open a database)
# start-in-background = true # …on a thread of its own while the first frame is prepared; the app waits for it
# links = ["myapp"]          # URL schemes; each link reaches ferrotwin::platform::on_link
# min-sdk = 26               # Android's minimum API level (default 26; 24 at the lowest, which adds java.time desugaring and a square launcher icon)
# icon-background = "#FFFFFF"  # behind assets/icon.png (1024 px, opaque) on Android, in the launcher and the splash
# android-icon-foreground = "assets/android-foreground.png"  # Android's adaptive icon drawn for it, in place of assets/icon.png there: square, all 108 dp (launchers show the middle 72, cut to their shape inside the middle 66), used as it is
# android-icon-background = "assets/android-background.png"  # its background layer as an image (square, 108 dp), in place of icon-background
# backup = true              # let Android and iCloud back the app's data up (off by default)
# restore-navigation = true  # after the OS ends the app in the background, come back on its screens
# orientation = "portrait"   # lock to portrait on both platforms (default "any": as the phone is held)

# [android]
# bindings = "jna"           # UniFFI's JNA bindings instead of its JNI ones (docs/reference/android-bindings.md)
```

`src/lib.rs`:

```rust
uniffi::setup_scaffolding!();

ferrotwin::screen! {
    /// Counts taps.
    pub struct Counter {
        count: i32,
    }

    impl Counter {
        fn add(&mut self) {
            self.count += 1;
        }

        fn reset(&mut self) {
            self.count = 0;
        }

        fn label(&self) -> String {
            format!("Tapped {} times", self.count)
        }
    }

    view {
        Column(gap: 12, padding: 16) {
            Text(label, style: title, id: "label")
            Row(gap: 8) {
                Button("Tap", action: add, id: "tap")
                Button("Reset", action: reset, style: plain)
            }
        }
    }
}
```

### 3. Check, generate, build, run

```sh
ferrotwin doctor                          # the release, the CLI, the pins, the tools per platform
ferrotwin doctor --platform ios           # …just iOS's (a Mac set up for iOS alone)
ferrotwin build android --abis x86_64     # an APK for the emulator (both ABIs without --abis)
ferrotwin run android                     # …installed and started on the device or emulator
ferrotwin run ios                         # on a Mac: built, on a simulator (booted if need be), started,
                                       # and its output followed until Ctrl-C
ferrotwin generate ios                    # anywhere; ferrotwin build ios needs a Mac
ferrotwin build ios --release             # the Release configuration, for the simulator
ferrotwin build ios --archive             # an .xcarchive and a signed .ipa for devices ([ios], below)
ferrotwin build android --release         # an R8-shrunk APK and an AAB, signed with
                                       # FERROTWIN_KEYSTORE, FERROTWIN_KEYSTORE_PASSWORD,
                                       # FERROTWIN_KEY_ALIAS, FERROTWIN_KEY_PASSWORD (debug key without)
```

Each prints where its output is (`target/ferrotwin/myapp/android/…/app-debug.apk`).

**iOS.** `ferrotwin run ios` runs on a simulator: `--device` takes its udid or name (`--device
"iPhone 17 Pro"`); without it, the booted one, else the newest runtime's first iPhone, which it
boots. It builds the Debug configuration (`--release`: Release), installs it, starts it and prints
what the app writes: Rust's `log` lines and a panic's, NSLog, prints. Ctrl-C stops the app.

For a phone, `ferrotwin build ios --archive` builds the Release configuration for devices, archives it
(`target/ferrotwin/myapp/ios/archive/Myapp.xcarchive`) and exports a signed
`…/archive/export/Myapp.ipa`, with `[app]`'s version and build (CFBundleShortVersionString and
CFBundleVersion: raise `build` for every upload) and `assets/icon.png`. Signing is ferrotwin.toml's:

```toml
[ios]
team = "ABCDE12345"            # the Apple Developer team id (FERROTWIN_IOS_TEAM overrides it)
export = "development"         # development (the team's devices), ad-hoc, app-store, enterprise
# profile = "Myapp App Store"  # manual signing with this provisioning profile (its name or UUID)
# provisioning-updates = false # automatic signing with only what's on this Mac
```

The rest of `[ios]` is the app's shape, all optional:

```toml
[ios]
devices = "iphone"             # TARGETED_DEVICE_FAMILY, always written: "iphone" (the default) or "iphone-and-ipad"
full-screen = true             # UIRequiresFullScreen: no iPad multitasking (an iPad app locked to portrait needs it)
info = { ITSAppUsesNonExemptEncryption = false }   # extra Info.plist keys: strings, booleans, numbers, arrays, tables

[ios.privacy]                  # PrivacyInfo.xcprivacy, always generated
# tracking = false
# tracking-domains = []
api = { NSPrivacyAccessedAPICategorySystemBootTime = ["35F9.1"] }  # the app's required-reason APIs, with their reasons
# collected = [{ NSPrivacyCollectedDataType = "NSPrivacyCollectedDataTypeProductInteraction", NSPrivacyCollectedDataTypeLinked = false, NSPrivacyCollectedDataTypeTracking = false, NSPrivacyCollectedDataTypePurposes = ["NSPrivacyCollectedDataTypePurposeAnalytics"] }]
```

The privacy manifest always has the runtime's own required-reason APIs (UserDefaults, CA92.1, for
the per-app language; with `Image(url:)`, file timestamps, C617.1, for its disk cache), and
`NSPrivacyTracking` false with no collected data unless `[ios.privacy]` says otherwise. What the
app's Rust and its other dependencies reach is the app's to declare in `api`: Rust's
`Instant::now` reads the time since boot, for one (35F9.1). An `info` key that ferrotwin writes itself
(the version, a usage description, orientations) is an error that says where to set it.

The team id is your certificates' OU (`ferrotwin doctor` lists each identity's), not the code in
parentheses after your name. Without `profile`, signing is automatic, as in Xcode: with Xcode signed
in to the team's account (Xcode › Settings › Accounts), the first archive registers the app id and
makes its profile, and a certificate if there's none. With `profile`, the archive and the .ipa are
signed with that profile and the export's certificate (Apple Development for `development`, Apple
Distribution otherwise). ferrotwin writes the .ipa and never uploads it: Xcode's Organizer or
Transporter takes it to App Store Connect and TestFlight. `ferrotwin doctor` checks the team's
identities in the keychain and the profile: its team, app id, kind, expiry, and the entitlements the
capabilities ask for (ferrotwin-notifications' time-sensitive notifications, which the app id must
have turned on).

**Baseline Profile.** `ferrotwin profile android` cold-starts the release build on a connected API 33+
emulator or a phone (`--serial` or ANDROID_SERIAL picks one), records what that start runs, and
writes `android/baseline-prof.txt` and `android/startup-prof.txt` in the app crate. Commit them:
every build after that ships them, ART compiles that code ahead of time on install (profileinstaller
does it on a sideload too), and R8 puts the startup classes first. Without them a release build's
first launches run Compose interpreted. Record them again when the first screen changes much.

**Benchmarks.** The same generated `baselineprofile` module holds a Macrobenchmark
`StartupBenchmark`: cold starts with time to initial display, time to full display (the runtime
reports the app fully drawn once the first screen's `on_enter` has applied) and the main
thread's CPU time, with no ahead-of-time compiling (`none`) and with the Baseline Profile
(`baselineProfile`). An app's own journeys, a list to scroll say, go in its
`android/baselineprofile/` (package `dev.ferrotwin.baselineprofile`, where `APP` and `iterations()`
are). Build `:app:assembleBenchmarkRelease :baselineprofile:assembleBenchmarkRelease` in the
generated project, install both, and run `adb shell am instrument -w -e class
dev.ferrotwin.baselineprofile.StartupBenchmark -e iterations 10
dev.ferrotwin.baselineprofile/androidx.test.runner.AndroidJUnitRunner`. `scripts/bench-stats` reads
results as JSON lines (its header has the format) and prints medians and bootstrap intervals.

### 4. Test the model in Rust

A screen's state is plain Rust behind a generated `CounterModel`: its actions, and a getter for
each field and method the view reads, which is what the native screens call. `cargo test` drives
it the same way:

```rust
// tests/model.rs
#[test]
fn tapping_counts() {
    let model = myapp::CounterModel::new();
    model.add();
    model.add();
    assert_eq!(model.label(), "Tapped 2 times");
}
```

A view may also compute what it shows inline (`Text(format!("Tapped {} times", count))`, a view
expression), but then there's no getter to test it by.

UI tests (Maestro, Espresso, XCUITest) find elements by their `id:`, which is the Android
resource-id and the iOS accessibility identifier.

### 5. Measure it (iOS)

`--perf` adds XCTest's performance tests to the iOS project, a UI-test target in the app's
scheme: cold launch until the first frame and until the app responds (`XCTApplicationLaunchMetric`,
testLaunch and testLaunchResponsive), and a fast swipe and its deceleration on one screen
(`XCTOSSignpostMetric.scrollingAndDecelerationMetric`: hitch time ratio, frame rate; testScroll).
ferrotwin.toml says which screen, by the `id:`s tapped from the root to reach it (none: the root
screen):

```toml
[bench]
scroll-through = ["home-list"]
```

```sh
ferrotwin build ios --release --perf      # the app and its tests, built for testing
TEST_RUNNER_FERROTWIN_PERF_ITERATIONS=30 xcodebuild test-without-building \
  -project target/ferrotwin/myapp/ios/Myapp.xcodeproj -scheme Myapp -configuration Release \
  -destination 'platform=iOS Simulator,name=iPhone 17 Pro' -resultBundlePath perf.xcresult
```

Each iteration's numbers are in the result bundle (`xcrun xcresulttool get test-results metrics
--path perf.xcresult`); Xcode's report navigator shows them too. The default is 10 iterations a
test, after one XCTest doesn't count. A simulator records no scrolling (it signposts none:
testScroll passes with no numbers), so scrolling needs a device; and on a simulator XCTest can drop
launch iterations, or a whole run's, without saying so: count what's in the result bundle.

## The view language

Elements (Column, Row, Card, List, Modal, TextField, …), their attributes, view expressions and
lifecycle hooks (`view(on_enter: load, every_second: tick) { … }`) are in the generated reference,
[docs/reference/elements.md](reference/elements.md). Errors are compile errors in your editor
(rust-analyzer sees inside `view { }`) and list what's accepted.

A `theme.toml` beside `ferrotwin.toml` holds design tokens (`[spacing]`, `[radius]`, `[colors]` with
`dark`, `[text]`), what elements get by default (`[defaults.Text]`) and named looks (`[look.card]` is what every Card gets)
(`[look.tile]`, used as `look: tile`). examples/gallery/theme.toml has every kind.

## Navigation

The navigation is in Rust (`ferrotwin::navigation`): a stack of screens the native hosts show.
`push(Settings::ROUTE)`, `back()`, `reset(Home::ROUTE)` (no going back: the end of onboarding),
`current()` and `stack()` for tests.

**Route parameters.** A screen that needs to know what to show marks those fields `#[param]`:

```rust
ferrotwin::screen! {
    pub struct Note {
        /// Which note: what opens the screen says.
        #[param]
        id: u32,
        title: String,
    }

    impl Note {
        /// The id is there before this runs.
        fn load(&mut self) {
            self.title = store::note(self.id).title;
        }
    }

    view(on_enter: load) { … }
}

ferrotwin::navigation::push(NoteRoute { id: 42 });
```

`NoteRoute` is generated, a struct of the screen's parameters: a missing or mistyped one is a
compile error, and `Note` has no `ROUTE` to push it without them. A parameter is a String, bool,
integer, float or an Option of one; pass what identifies the thing and load the rest in
`on_enter`. The model gets the parameters each time the screen comes to the top: pushed, back to
it, its tab chosen again, restored. The same screen pushed with other parameters is a new visit
(one model: back gives it the earlier parameters again, then `on_enter`). A link is a push:
`ferrotwin::platform::on_link(|url| …)` parses it and pushes the route.

**Tabs.** A screen whose view is a tab bar:

```rust
ferrotwin::screen! {
    pub struct Main {
        unread: i32,
    }

    view {
        Tabs {
            Tab(Inbox, title: t("tabs:inbox"), icon: "envelope", badge: unread)
            Tab(People, title: t("tabs:people"), icon: "person.2.fill")
        }
    }
}
```

Each Tab is the root of a stack of its own, a screen of the crate without parameters (rustc
checks the name). Make it the app's `root`, or `push`/`reset` its `ROUTE`. Its badge and icon
come from its state, like any view's values (a badge of `0` or `""` shows nothing). What's pushed
goes onto the chosen tab's stack, under the bar; `select_tab(i)` chooses one.

The platforms' conventions, which ferrotwin follows:

| | Android (Material NavigationBar) | iOS (TabView) |
|---|---|---|
| Another tab | its stack, as it was left | the same |
| The chosen tab again | back to its root | the same |
| Back | the tab's stack, then the first tab, then out of the app | the swipe pops the tab's stack; no back across tabs |
| A tab switched away | covered: its top screen exits (and stops), and enters when it's chosen again | the same |

`on_enter`/`on_exit` keep their meaning: a screen enters as it comes to the top of the stack that's
showing and exits as it leaves it, popped or covered, by a push or by another tab. A tab screen's
own hooks run while its tab bar shows.

**After the OS ends the app.** With `restore-navigation = true` in `[app]`, the navigation (every
stack, each screen's parameters, the chosen tab) is kept while the app is in the background
(Android's saved instance state; on iOS a file in Caches, written as the scene goes to the
background and removed as it's active again), and comes back when the OS ends the app there and
the user returns: each screen's model is new, gets its parameters, and enters. On iOS that's also
after the user swipes the app away from the switcher, which iOS doesn't tell an app apart from
the OS ending it; Android starts afresh then, as it removes the task. SwiftUI's
`@SceneStorage` was tried first: on the iOS 26.4 simulator it gave the state back on 2 of 12
relaunches by Maestro, and none of 4 from the icon after a SIGKILL in the background.

It's off by default
because a screen its opener fills in (`OtherModel::shared().update(…)` then `push`) can't fill
itself in a new process; turn it on once the app's screens load what they show from their
parameters. examples/navigation has all of it, and its flows prove it on both platforms.

**A screen's own state, after the OS ends the app.** Mark the fields worth keeping `#[saved]`
(what was typed, what was chosen), and they come back too, whether or not the navigation does:

```rust
ferrotwin::screen! {
    pub struct Compose {
        #[saved]
        draft: String,
        #[saved]
        due: Option<ferrotwin::Date>,
        sending: bool,          // a new process starts it over
    }
    …
}
```

They're kept the same way and at the same times as the navigation, and given back before the
first screen, after the app's `start`: a model that's there already (the start made it) takes
them at once, any other as it's made. The first screen's `on_enter` runs after that: one that
fills in a default should leave a saved field that's set alone. The process that kept them ignores them (an Android
activity made again after a rotation): its state is current. A field's type is
`ferrotwin::saved::Saved`: text, numbers, `bool`, `Date`, `Time`, and `Option`s and `Vec`s of them;
implement it for your own (an enum the screen chooses from). A value that no longer reads back
(an update changed the field's type) leaves the field as the screen starts it, with a line in the
log. A capability's answer that comes to the new process (a photo picked while the OS ended the
app) has its own hook: ferrotwin-photos' `on_pick_after_restart`, set in the app's `start`.

What ferrotwin doesn't have, you can write once per platform with `Native("Name", …)`: your own
@Composable in `android/kotlin/` and SwiftUI View in `ios/` in the app crate, with the state
staying in Rust; what the view needs can sit beside it, in the same file or another. The CLI says
the signature it calls when one is missing ([how-it-works.md](how-it-works.md), "The app holds
only Rust"). A capability can ship such views too (its `android-views` and `ios-views`): the
screen names them the same way, and two views of one name (the app's and a capability's, or two
capabilities') are an error.

## Capabilities

What the phone does beyond the screen comes from capability crates. Depend on one, of the same
release as ferrotwin, and call its Rust API; the CLI puts its Android and iOS side, permissions and
entitlements into the generated projects.

```toml
ferrotwin-notifications = "=0.6.1"
```

| Crate | What | ferrotwin.toml |
|---|---|---|
| `ferrotwin-links` | open URLs, dial, texts (one or several people); each answers whether the phone took it | — |
| `ferrotwin-notifications` | alerts at a time, an ongoing countdown, tap-to-open. For an alert that must be on time with the phone locked, keep the ongoing notification up until it's over: from Android 14 exact alarms start off. `exact_alarms()` says whether they're on, and `open_exact_alarm_settings()` takes the user to the system's page: say why first, ahead of the moment it matters, and read it again in `on_resume`. `open_settings()` opens the app's notification settings. After an app that scheduled its own notifications: `cancel_legacy(LegacyIds { android, ios })` and `delete_channel(id)` clear what it left, and `on_legacy_opened(&["extra"], …)` hears taps on its notifications | `[notifications] ongoing-reason` (Android shows it to reviewers for the foreground service); optional `small-icon = "assets/notification.xml"`, the status bar's icon on Android (a vector drawable, PNG or WebP: a white shape on transparent) in place of ferrotwin's bell |
| `ferrotwin-contacts` | `pick_phone` picks a phone number in the system's picker with no permission on either platform; `pick` a contact (Android asks for the contacts permission); `find` people by name with their numbers (asks with `request_permission`). `pick`, `find` and the permission are the `address-book` feature, on by default: an app that only picks numbers turns it off (`default-features = false`) and its manifest has no contacts permission | with `address-book`: `[contacts] contacts-reason` (iOS's prompt for `find`) |
| `ferrotwin-photos` | a photo from the camera or the library, cropped square (and the `Photo` element shows it); `pick_with(source, PickOptions { max_side: Some(1024) }, …)` caps its size; `on_pick_after_restart(…)` takes an answer that comes to a new process (Android ended the app while the picker or camera was up) | `[photos] camera-reason`, `library-reason` (iOS's permission prompts) |
| `ferrotwin-haptics` | tap, warning, error and alarm haptics | — |
| `ferrotwin-share` | the share sheet with text, a link or files from the data directory; answers the target chosen where the platform says (docs/reference/ferrotwin-share.md) | — |
| `ferrotwin-secure` | small secrets (tokens, keys) encrypted on the phone, synchronous, gone with the app (docs/reference/ferrotwin-secure.md) | — |
| `ferrotwin-store` | sell through the App Store and Google Play: consumables, non-consumables and subscriptions, with the store's prices and sheet; a purchase is handed over again until the app finishes it (docs/reference/ferrotwin-store.md) | — (`[store] storekit-config` to test, below) |
| `ferrotwin-biometrics` | is it the phone's owner: Face ID, Touch ID, Android's biometric prompt, and the PIN or passcode if the app allows it (docs/reference/ferrotwin-biometrics.md) | `[biometrics] face-id-reason` |
| `ferrotwin-auth` | sign in with an OpenID Connect or OAuth 2 server in the system's sign-in browser, and refresh; the app gets tokens (docs/reference/ferrotwin-auth.md) | `[auth] redirect-scheme` |
| `ferrotwin-auth-google` | sign in with Google: Android's own account sheet, Google's page in iOS's sign-in browser (its own SDK with the `ios-sdk` feature); the app gets an ID token for its server (docs/reference/ferrotwin-auth-google.md) | `[auth] redirect-scheme`, for ferrotwin-auth; `[auth-google] ios-url-scheme` with `ios-sdk` |
| `ferrotwin-auth-apple` | sign in with Apple on iOS: the system's sheet, Apple's button for a screen (`Native("TwinAppleButton", …)`), and whether the person has since taken it back. Android has none, and the button shows nothing there (docs/reference/ferrotwin-auth-apple.md) | — |
| `ferrotwin-location` | one fix, or fixes while the app is in front; asks "while using the app" (docs/reference/ferrotwin-location.md) | `[location] when-in-use-reason` |
| `ferrotwin-web` | a web page in the system's in-app browser, the user staying in the app, or a web view in a screen (`Native("TwinWebView", …)`) with a bridge to Rust (docs/reference/ferrotwin-web.md) | — |
| `ferrotwin-background` | Rust work while the app isn't open, when the system allows: perhaps never on iOS (docs/reference/ferrotwin-background.md) | `[background] jobs` |
| `ferrotwin-push` | push notifications from the app's server, whose tap opens the app where the message says, and data for the app's Rust: APNs on iOS (Firebase too, with the `ios-fcm` feature), Firebase on Android. The page has what the server sends each (docs/reference/ferrotwin-push.md) | `[push] firebase-project-id`, `firebase-app-id`, `firebase-api-key`, `android-channel`; optional `small-icon`; with `ios-fcm`, `ios-firebase-app-id` and `ios-firebase-api-key`; and ferrotwin-notifications' `ongoing-reason` |
| `ferrotwin-http` | HTTP through the platform's client (or ureq + rustls with `rust`) | `[[http.pins]]` |
| `ferrotwin-posthog` | PostHog analytics | — |
| `ferrotwin-accessibility` | Android only: an accessibility service the user turns on; other apps' windows and node trees, actions, gestures, Back, the accessibility button (docs/reference/ferrotwin-accessibility.md) | `[accessibility] packages`, `description`, `accessibility-tool` |
| `ferrotwin-assistant` | Android only: the app as the digital assistant; the assist gesture shows a status card over the screen, and the same card as an activity (docs/reference/ferrotwin-assistant.md) | `[assistant] status` |
| `ferrotwin-notification-listener` | Android only: other apps' notifications posted and removed, their messages, Reply and content intent (docs/reference/ferrotwin-notification-listener.md) | — |
| `ferrotwin-microphone` | 16 kHz mono PCM frames into Rust, a Bluetooth headset preferred, a cancel flag, whether the system silences it (Android; docs/reference/ferrotwin-microphone.md) | — |
| `ferrotwin-whisper` | speech to text in Rust, whisper.cpp from a ggml model file (docs/reference/ferrotwin-whisper.md: CMake, libclang) | — |
| `ferrotwin-speech` | text to speech sentence by sentence, done or stopped; tones; headset connected (Android; docs/reference/ferrotwin-speech.md) | — |
| `ferrotwin-installer` | install an APK, silently for updates of apps it installed and of itself (Android; docs/reference/ferrotwin-installer.md) | — |
| `ferrotwin-apps` | which apps are installed and their names, the launcher's apps, starting one or a link in it (Android; docs/reference/ferrotwin-apps.md) | — |
| `ferrotwin-sms` | send a text without the messages app, multipart, sent and delivered (Android; docs/reference/ferrotwin-sms.md) | — |

A setting a capability needs that `ferrotwin.toml` doesn't have is a build error naming the key.
Each capability's Rust calls go through a `…Platform` trait; your tests install a fake of it
(`ferrotwin_links::install_links_platform(Arc::new(MyFake))`) and assert what the app asked the phone
to do.

### Android-only capabilities

Eight capabilities have no iOS side yet: accessibility, apps, assistant, installer, microphone,
notification-listener, sms and speech. Each stops an iOS build with a compile error, so an app
can't ship one to iOS by accident and find it does nothing there. An app for Android alone depends
on them as on any other. An app for both platforms takes them for every target but iOS, and calls
them only there:

```toml
[target.'cfg(not(target_os = "ios"))'.dependencies]
ferrotwin-apps = "=0.6.1"
```

```rust
#[cfg(not(target_os = "ios"))]
fn has_maps() -> bool {
    ferrotwin_apps::installed("com.google.android.apps.maps").is_some()
}
```

`not(target_os = "ios")`, not `target_os = "android"`: the CLI writes the Kotlin bindings from your
crate built for the computer you're on, which has to include it. The iOS project leaves its Swift
out. Keep the calls out of what screens and `#[uniffi::export]` items show iOS (examples/capabilities
does this with ferrotwin-apps). When one of them gets an iOS side, its compile error goes, and the
`cfg`s can too.

### StoreKit Testing (iOS)

In-app purchases can run on the simulator without App Store Connect from a StoreKit configuration
file (Xcode › File › New › StoreKit Configuration File: products, prices, subscriptions).
ferrotwin.toml names it, relative to the app crate. `ferrotwin run ios` has the simulator's App Store
sell from it, and `generate` sets it on the scheme's run action, for Product › Run in Xcode. Archives
don't use it. Edit the app's file, not the copies, which the next run replaces.

```toml
[store]
storekit-config = "store/Products.storekit"
```

It stays on that simulator for the app, however it's started (a tap, `simctl`, Maestro), and so do the
test purchases, until the app is deleted (Maestro's `clearState` does that) or `xcrun simctl erase`. Prices, Ask to Buy and more are in the file's editor in
Xcode, or its `settings`: `"_askToBuyEnabled": true` makes every purchase wait for a parent, and
`"_disableDialogs": true` buys without the sheet. On a new simulator the first answer to `entitlements`
can take minutes, and a purchase shows no sheet before that.

Apple offers this for Xcode's run action and tests only. `ferrotwin run ios` copies the file to where
Xcode keeps it on the simulator (seen with Xcode 26.6 and the simulators of iOS 26.2, 26.4 and 26.5), so
another Xcode may need another way. The app has to ask the store something as it starts, as
ferrotwin-store's `start` does.

## Android bindings: JNA or JNI

Kotlin calls the app's Rust through UniFFI's bindings: its JNI ones by default, which make each
call and callback far cheaper than JNA's and leave JNA out of the APK, or with `[android] bindings
= "jna"` its JNA ones. The JNI generator is experimental upstream, and it reads the crates'
sources: a UniFFI type a build script writes goes into `src/`, and the app crate depends on each
UniFFI crate directly. An app that can't do that yet stays on JNA.
docs/reference/android-bindings.md has the details, docs/spikes/uniffi-jni.md the numbers.

## Measuring startup and scrolling

`ferrotwin bench` measures how long the app takes to start and how smoothly it scrolls, the same way
on Android and iOS, and compares it with another app (another build, or the same app written
another way) in one table. The numbers come from the OS, recorded underneath the run, not from
the test driver's step times: on Android a Perfetto trace of each iteration (the system's
`Displayed` and `Fully drawn` launch events, the main thread's time on a CPU, SurfaceFlinger's
FrameTimeline), on an iOS simulator the system's signposts (the launch measurement
XCTApplicationLaunchMetric reads, and UIKit's update cycle in the app, once per frame it draws).

```sh
ferrotwin bench                                   # the app here: built (release), installed, 10 cold launches
ferrotwin bench --compare kmp=com.example.kmp     # …and an installed app, interleaved with it (--compare again for a third)
ferrotwin bench --flow bench/scroll.yaml --iterations 20
ferrotwin bench --scroll                          # through ferrotwin.toml's [bench] scroll-through ids, then flings
ferrotwin bench --platform ios --device <simulator udid> --compare kmp=com.example.kmp
ferrotwin bench --id com.example.myapp --no-build # an installed app, by its package or bundle id
ferrotwin bench --compilation baseline            # Android: with each app's Baseline Profile compiled (one without, without)
ferrotwin bench stats a.jsonl b.jsonl             # the table again, for results already written
```

A journey is a [Maestro](https://maestro.dev) flow, one YAML file for both platforms, written
with `appId: ${APP_ID}` (the CLI sets it for each app) and finding elements by their `id:`. Each
iteration starts cold: every app measured stopped until its process is gone (on Android the
app's shader cache and the kernel's page cache dropped too, as Macrobenchmark does). Without
`--flow` the journey is a cold launch. Steps above a `# bench: measure` line get the app to
where the measuring starts and aren't measured:

```yaml
# bench/startup.yaml: cold launch to a settled first screen
appId: ${APP_ID}
---
- launchApp
- assertVisible:
    id: home-title
```

```yaml
# bench/scroll.yaml: open a screen, then measure flinging it
appId: ${APP_ID}
---
- launchApp
- tapOn:
    id: home-list
- assertVisible:
    id: list-title
# bench: measure
- swipe:
    start: 50%, 80%
    end: 50%, 20%
    duration: 150
- swipe:
    start: 50%, 25%
    end: 50%, 85%
    duration: 150
```

A plain `- launchApp` that starts the measured steps is done by the CLI, the way the home screen
launches an app: on Android `am start` with the launcher's intent in a new task (what
Macrobenchmark does; Maestro starts it from its own app, which the system launches differently),
on iOS `simctl launch`. There are no fixed sleeps. Maestro waits for what the steps name, and
after the measured steps the CLI waits for the OS: the launch event, then the app's frames going
idle, before it takes the numbers. A journey whose measured steps launch the app gives startup
numbers; one that measures after the launch gives frame numbers.

| Platform | Metric | What |
|---|---|---|
| Android | `startup_ttid_ms` | time to initial display: ActivityTaskManager's `Displayed` |
| Android | `startup_ttfd_ms` | time to full display: `Fully drawn`, when the app reports it |
| Android | `startup_main_cpu_ms` | the main thread's time on a CPU over the iteration |
| Android | `frame_duration_p50_ms`, `_p90_ms`, `_p99_ms` | the app's frames, start to end, as FrameTimeline saw them |
| Android | `jank_pct` | the share of those frames FrameTimeline found late because of the app (App Deadline Missed) |
| Android | `main_cpu_ms` | the main thread's time on a CPU over the measured steps (a journey that doesn't launch) |
| iOS | `startup_launch_ms` | the launch to the app's first frame (`ApplicationFirstFramePresentation`) |
| iOS | `startup_responsive_ms` | …to the app responding after it (`…Responsive`) |
| iOS | `scroll_main_fps` | frames per second the app's main thread drew while scrolling (UIKit's update cycles) |
| iOS | `scroll_main_late_ms_per_s` | ms per second by which those frames came later than the next refresh |

On iOS the startup numbers are XCTApplicationLaunchMetric's (XCTest's `Duration (AppLaunch)` of
the same launch is 0.3 ms more), without XCTest, which on a simulator drops most launches. A
simulator has no Hitches or graphics instruments and signposts no scrolling for XCTest, so it
has no hitch ratio (`scroll_hitch_ratio_ms_per_s`, `scroll_fps`): those need a device. What it
has is UIKit's update cycle in the app, once per frame its main thread draws, so iOS scrolling
on a simulator is the main thread's frames (`scroll_main_…`), not the render server's: enough to
see one app's main thread fall behind where another's doesn't, not the hitches a user sees.

Each iteration's numbers go to `target/bench/<run>/results.jsonl`, one JSON line per metric
(`{"platform","app","variant","metric","iteration","value","build","device"}`, the shape
Macrobenchmark's and XCTest's results are written in too), and the CLI prints the table: each
app's median, and the first app's difference from the other with a bootstrap 95% confidence
interval. Two apps with the same id can't be installed side by side; measure them in two runs
and give both files to `ferrotwin bench stats`.

It needs Maestro, and for iOS Xcode with a booted simulator (`--device` takes its udid). Measure
release builds on a quiet machine, and compare numbers from the same device only: an emulator or
simulator says which app is faster and by about how much, a phone says how fast.

## Upgrading ferrotwin

Releases are on crates.io (and tagged in git); [CHANGELOG.md](../CHANGELOG.md) says what each one changes, with a **Breaking**
group that says what your app must change. [docs/versioning.md](versioning.md) is what counts as
breaking (the view language, theme.toml and ferrotwin.toml keys, test IDs, capability traits, CLI
flags, minimum SDKs). To upgrade: change the version on every ferrotwin crate, install that release's CLI,
then follow [docs/upgrading.md](upgrading.md) (doctor, read what changed in the generated code,
build both platforms, run your UI tests).

`ferrotwin doctor` fails, and `generate`/`build`/`run` refuse, when the CLI isn't your app's ferrotwin
or your ferrotwin crates come from different tags: the Rust and the Kotlin/Swift of one screen would
come from different emitters.

## Where things are

- **The reference:** [docs/reference/elements.md](reference/elements.md), every element and
  attribute (generated from the checker).
- **The opinions:** [docs/opinions.md](opinions.md), the rules ferrotwin enforces on purpose and
  why (one spelling per meaning, looks in the theme, …).
- **Getting started:** [docs/getting-started.md](getting-started.md), from installing the tools
  to release builds, with `ferrotwin new`'s app.
- **How it works:** [docs/how-it-works.md](how-it-works.md).
- **Versions:** [docs/versioning.md](versioning.md), [CHANGELOG.md](../CHANGELOG.md),
  [docs/upgrading.md](upgrading.md).
