# Getting started

From nothing to an app of your own on an Android emulator and an iOS simulator. Then you edit a
screen, add one, use a capability, write a UI test and make release builds. Installing takes most
of the hour.

Every command here was run as written on 2026-11-08: Android on Linux, iOS on a Mac with Xcode
27.2. Two kinds weren't. The tools' own installers (rustup, mise, Xcode, the Android SDK, Maestro)
had already run on those machines. `ferrotwin build ios --archive` stopped at the Mac's keychain,
which is locked over SSH; it needs a Terminal on the Mac (step 10).

[docs/using-ferrotwin.md](using-ferrotwin.md) is the reference for all of it.

## 1. Install the tools

**Rust and the ferrotwin CLI.** Install Rust with [rustup](https://rustup.rs). Then install the CLI of
the newest release in [CHANGELOG.md](../CHANGELOG.md), from crates.io:

```sh
cargo install --locked ferrotwin-cli --version =0.6.1
ferrotwin --version
```

The CLI and the ferrotwin your app depends on must be the same release. `ferrotwin new` pins the app
to the CLI's own release (`ferrotwin = "=0.6.1"`), and `ferrotwin doctor` and every build check that
they match. To work from a commit instead, install the CLI from git
([versioning.md](versioning.md#pinning-an-app-to-a-release)); `ferrotwin new` then pins that commit.

**The rest, with mise (recommended).** The app `ferrotwin new` makes has a `mise.toml` that pins what
ferrotwin is built with: Rust with the Android and iOS targets, a JDK 17, the Android command-line
tools, cargo-ndk and Maestro. Install [mise](https://mise.jdx.dev), make the app (step 2), then in
the app's directory:

```sh
mise trust && mise install
sdkmanager --install "ndk;29.0.14206865" "platforms;android-37.0" "build-tools;36.0.0" \
  "platform-tools" "emulator" "system-images;android-36;google_apis;x86_64"
```

On an Apple-silicon Mac, the system image is `system-images;android-36;google_apis;arm64-v8a`.
mise sets `ANDROID_HOME` in the app's directory, and ferrotwin finds the NDK under it.

**Without mise**, install the same tools yourself:

- `rustup target add aarch64-linux-android x86_64-linux-android`, plus `aarch64-apple-ios
  aarch64-apple-ios-sim` on a Mac.
- `cargo install --locked cargo-ndk@4.1.2`.
- A JDK 17 (Temurin).
- The Android SDK, from Android Studio or the command-line tools, with `ANDROID_HOME` set. Then
  the `sdkmanager` line above.
- [Maestro](https://maestro.dev): `curl -fsSL https://get.maestro.mobile.dev | bash`.

**On a Mac, for iOS:**

- Xcode from the App Store. Open it once to accept its license, then run `sudo xcode-select -s
  /Applications/Xcode.app`.
- An iOS simulator runtime: `xcodebuild -downloadPlatform iOS`.
- `brew install xcodegen`.

## 2. A new app

```sh
ferrotwin new places --name "Places" --id com.yourname.places
cd places
```

`--name` is what shows under the icon. `--id` is the Android application id and the iOS bundle id.
Without them, both come from the directory's name (`com.example.places`). The stores refuse
`com.example` ids, and an id can't change after the first upload, so pick yours now. A directory
that isn't empty is refused.

What you get:

| Path | What |
|---|---|
| `src/lib.rs` | two screens: Home, a list, and Detail, which opens with the place's id (`#[param] id`) |
| `src/components.rs` | `Tag`, a component any screen can use |
| `theme.toml` | spacing, radii, and colors for light and dark mode |
| `i18n/locales/en/app.json` | the words the views show, as `t("app:…")` |
| `ferrotwin.toml` | the app's id, name, version and first screen |
| `assets/icon.png` | the icon: 1024 px, opaque (replace it) |
| `tests/model.rs` | the screens' logic, tested without a phone |
| `flows/places.yaml` | a UI test for both platforms |
| `Cargo.toml` | ferrotwin from crates.io, at the CLI's release exactly |
| `mise.toml`, `.cargo/config.toml` | the toolchain; cargo fetching git dependencies with the git CLI |

## 3. Check it

```sh
ferrotwin doctor
cargo test
```

`doctor` checks that the CLI and the app's ferrotwin are the same release, that there's one UniFFI, and
that each platform's tools are there, under a heading per platform (`Android (ferrotwin build
android): ready`). It also lists what the generated projects are pinned to. It ends with
`all good for Android and iOS`, or a FAIL line for each thing to fix and an exit code that isn't 0.

It holds the machine to every platform that builds there: Android anywhere, iOS on a Mac (off a
Mac, iOS is listed but not counted). A machine set up for one platform says so:

```sh
ferrotwin doctor --platform ios       # a Mac with Xcode and no Android tools
ferrotwin doctor --platform android   # just Android's tools
```

With `--platform`, only that platform's tools (and the app's own checks) count; without it, a Mac
missing the Android tools fails and names the command that checks iOS alone. `cargo test` runs
`tests/model.rs`, which drives the screens' models the way the native screens do.

## 4. Run it on Android

Make an emulator once, then start it:

```sh
avdmanager create avd -n ferrotwin -k "system-images;android-36;google_apis;x86_64" -d pixel_7
emulator -avd ferrotwin &
```

Android Studio's Device Manager works too, and so does a phone with USB debugging on. Then:

```sh
ferrotwin run android
```

This builds the Rust library for arm64 and x86_64, generates the Gradle project under
`target/ferrotwin/places/android`, builds it, installs it and starts it. With several devices
connected, pick one with `--serial emulator-5554`. `--abis x86_64` builds for the emulator only,
which is faster.

Now run the UI test:

```sh
maestro test flows/places.yaml
```

It opens a place, flips its toggle, comes back and checks that Home shows the visit.

## 5. Run it on iOS (on a Mac)

```sh
ferrotwin run ios --device "iPhone 17 Pro"
```

This builds for the simulator, boots it if needed, installs the app, starts it and prints the
app's output until you press Ctrl-C. Without `--device`, it uses the simulator that's booted, or
else the newest runtime's first iPhone. Then, in another terminal:

```sh
maestro test flows/places.yaml
```

The same flow runs on both platforms. It finds elements by their `id:`, which is a resource-id on
Android and an accessibility identifier on iOS.

## 6. Edit a screen

Show how many places you've been to. In `src/lib.rs`, add a method to `impl Home`:

```rust
fn visited_count(&self) -> usize {
    self.places.iter().filter(|place| place.visited).count()
}
```

and a line to Home's list header, under the count:

```rust
Text(t("app:home.visitedCount", count: visited_count), style: caption, id: "home-visited")
```

Then add the words to `i18n/locales/en/app.json`, under `"home"`. A message that takes `count` has
a form for each plural:

```json
"visitedCount_one": "{{count}} visited",
"visitedCount_other": "{{count}} visited",
```

`cargo build` checks the view, so a mistake is a compile error at the right place, in your editor
too:

```
error: no field `visted_count` on Home (available: places); anything else an expression names needs its path (`crate::visted_count`)
  --> src/lib.rs:87:56
   |
87 |                 Text(t("app:home.visitedCount", count: visted_count), style: caption, id: "home-visited")
   |                                                        ^^^^^^^^^^^^
```

A key that isn't in the catalog fails the same way. Run `ferrotwin run android` or `ferrotwin run ios`
again to see the change; there's no hot reload. The view language, every element and attribute:
[reference/elements.md](reference/elements.md).

## 7. Add a screen and go to it

Add an About screen at the end of `src/lib.rs`:

```rust
ferrotwin::screen! {
    /// What the app is. It has no route parameters, so it's opened with `About::ROUTE`.
    pub struct About {
        version: String,
    }

    impl About {
        fn load(&mut self) {
            self.version = env!("CARGO_PKG_VERSION").into();
        }

        fn back(&mut self) {
            navigation::back();
        }
    }

    view(on_enter: load) {
        Column(gap: md, padding: lg) {
            Button(t("app:detail.back"), action: back, style: plain, id: "about-back")
            Text(t("app:about.title"), style: title, id: "about-title")
            Text(t("app:about.body"))
            Text(t("app:about.version", version: version), style: caption, id: "about-version")
        }
    }
}
```

Open it from Home. Add an action to `impl Home`:

```rust
fn about(&mut self) {
    navigation::push(About::ROUTE);
}
```

and a button to Home's header:

```rust
Button(t("app:home.about"), action: about, style: plain, id: "home-about")
```

Then add the words to `app.json`: `"about": "About"` under `"home"`, and a new section:

```json
"about": {
  "title": "About Places",
  "body": "Places to go, and the ones you've been to.",
  "version": "Version {{version}}"
}
```

A screen whose fields are marked `#[param]`, like Detail, has a route struct instead of a `ROUTE`:
`navigation::push(DetailRoute { id: 3 })`. Leaving a parameter out is a compile error. A screen
can also be a tab bar (`Tabs { Tab(Home, title: …, icon: …) }`). See
[using-ferrotwin.md](using-ferrotwin.md), "Navigation".

## 8. Add a capability

A capability is what the phone does beyond the screen, such as opening links, notifications,
contacts, photos or HTTP. Each one is a crate. Depending on it is the whole install: the CLI adds
its Kotlin and Swift, its permissions and its entitlements to the generated projects.

The app's `Cargo.toml` already has a line for `ferrotwin-links`, commented out, from the same release
as ferrotwin. Uncomment it:

```toml
ferrotwin-links = "=0.6.1"
```

Detail gets a button that shows the place on a map. Add a field to `Detail`:

```rust
/// What became of "Show on a map".
status: String,
```

an action to `impl Detail`:

```rust
/// The place on OpenStreetMap, in the browser or a maps app. The answer comes back on the
/// UI thread, after this action has returned.
fn show_on_map(&mut self) {
    let url = format!("https://www.openstreetmap.org/search?query={}", self.name.replace(' ', "%20"));
    ferrotwin_links::open(&url, |opened| {
        DetailModel::shared().update(|detail| {
            detail.status = if opened { String::new() } else { "Nothing on this phone opens maps".into() };
        });
    });
}
```

and two lines to its view, under the Card:

```rust
Button(t("app:detail.map"), action: show_on_map, id: "detail-map")
Text(status, style: caption, id: "detail-status")
```

with `"map": "Show on a map"` under `"detail"` in `app.json`. On Android it opens Chrome, and on
iOS it opens Safari.

Tests don't need a phone. Install a fake platform and assert what the app asked for, in
`tests/map.rs`:

```rust
use std::sync::{Arc, Mutex};

use places::{DetailModel, DetailRoute};
use ferrotwin_links::{LinksPlatform, install_links_platform, links_open_finished};

/// A phone with no browser: it records the link and says nothing opened it.
struct NoBrowser(Mutex<Vec<String>>);

impl LinksPlatform for NoBrowser {
    fn open_url(&self, id: u64, url: String) {
        self.0.lock().unwrap().push(url);
        links_open_finished(id, false);
    }

    fn compose_text(&self, _recipients: Vec<String>, _body: String) {}
}

#[test]
fn a_place_on_the_map() {
    let phone = Arc::new(NoBrowser(Mutex::new(Vec::new())));
    install_links_platform(phone.clone());
    ferrotwin::navigation::push(DetailRoute { id: 2 });
    DetailModel::shared().load();
    DetailModel::shared().show_on_map();
    // The answer runs on the UI thread; this runs its queue here.
    ferrotwin::task::settle();
    assert_eq!(*phone.0.lock().unwrap(), ["https://www.openstreetmap.org/search?query=Old%20harbour"]);
    assert_eq!(DetailModel::shared().status(), "Nothing on this phone opens maps");
}
```

The seven capabilities, and the `ferrotwin.toml` settings some of them need, are in
[using-ferrotwin.md](using-ferrotwin.md), "Capabilities". The ones ferrotwin doesn't have yet are specified
in [contributing/capabilities/](contributing/capabilities/), ready to build.

## 9. Write a flow

A flow is a [Maestro](https://maestro.dev) YAML file. Steps find elements by `id:` or by their
words, and Maestro waits for each one. `flows/about.yaml`:

```yaml
# Home's About, and back.
appId: com.yourname.places
---
- launchApp:
    clearState: true
- assertVisible:
    id: home-visited
    text: "0 visited"
- tapOn:
    id: home-about
- assertVisible:
    id: about-title
    text: "About Places"
- assertVisible: "Version 0.1.0"
- tapOn:
    id: about-back
- assertVisible:
    id: home-title
```

With the app installed (`ferrotwin run android` or `ferrotwin run ios`), run every flow:

```sh
maestro test flows/
```

Where the platforms differ (the system's own screens, Android's back button), a flow uses
`runFlow: when: platform: Android`. ferrotwin's `examples/*/flows` have many of these.

## 10. Release builds

**Android.** Make an upload key once, keep it out of git, and back it up: losing it means you
can't update the app.

```sh
keytool -genkeypair -keystore release.jks -alias places -keyalg RSA -keysize 4096 -validity 10000
FERROTWIN_KEYSTORE=$PWD/release.jks FERROTWIN_KEYSTORE_PASSWORD=… FERROTWIN_KEY_ALIAS=places FERROTWIN_KEY_PASSWORD=… \
  ferrotwin build android --release
```

This makes an R8-shrunk APK (`…/outputs/apk/release/app-release.apk`) and an AAB for Google Play
(`…/outputs/bundle/release/app-release.aab`), both signed with that key. Without the variables they
get the debug key. `$ANDROID_HOME/build-tools/36.0.0/apksigner verify --print-certs <apk>` shows
which key signed it. Raise `build` in `ferrotwin.toml` for every upload.

**iOS** (on a Mac). Add the Apple Developer team to `ferrotwin.toml`. The team id is your
certificates' OU, which `ferrotwin doctor` lists:

```toml
[ios]
team = "ABCDE12345"
export = "development"     # or ad-hoc, app-store, enterprise
```

```sh
ferrotwin doctor --platform ios
ferrotwin build ios --archive
```

This makes an `.xcarchive` and a signed `.ipa` under `target/ferrotwin/places/ios/archive/`. With Xcode
signed in to the team (Xcode › Settings › Accounts), the first archive registers the app id and
makes its profile. Run it in a Terminal on the Mac: over SSH the keychain is locked, and
`ferrotwin doctor` says so. ferrotwin never uploads anything; Transporter or Xcode's Organizer takes the
`.ipa` to App Store Connect. Profiles, manual signing and what `doctor` checks are in
[using-ferrotwin.md](using-ferrotwin.md), "iOS".

## When something's wrong

- **`ferrotwin doctor` first.** It names a CLI that doesn't match the app's ferrotwin, a second UniFFI,
  and a missing tool, target or SDK, per platform (`--platform ios` or `android` for one).
- **Fetching ferrotwin fails.** git must reach it from the command line
  (`git ls-remote https://github.com/JacobBanghart/ferrotwin`).
- **A compile error inside `view { }`** lists what's accepted. The reference has every element:
  [reference/elements.md](reference/elements.md).
- **Something the elements can't do.** `Native("Name", …)` calls a Composable and a SwiftUI view
  you write yourself, in the app's `android/kotlin/` and `ios/` (using-ferrotwin.md, "Navigation",
  at its end).
- **What ferrotwin doesn't do yet** is in the [README](../README.md#whats-not-there-yet). To add it,
  see [CONTRIBUTING.md](../CONTRIBUTING.md).
