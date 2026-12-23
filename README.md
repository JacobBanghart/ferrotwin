# ferrotwin

ferrotwin lets you write a mobile app's screens once, in Rust, and ships them as **SwiftUI on iOS**
and **Jetpack Compose on Android**. A screen's state, its actions and its layout live in one
`screen!`. At build time, ferrotwin checks the screen and generates ordinary Compose and SwiftUI
source from it, and that source is what runs. The widgets are the platform's own, so text input,
accessibility, scroll physics and the look come from the OS. Your app crate holds only Rust (plus a
`ferrotwin.toml` and optional theme and translation files), and the `ferrotwin` CLI generates, builds and
runs the Android and iOS projects. ferrotwin is a prototype with one real app behind it: a production
app ported whole from Kotlin Multiplatform.

ferrotwin was called twinui until v0.5.0; docs/upgrading.md has what an app changes.

```rust
ferrotwin::screen! {
    pub struct Notes { draft: String, notes: Vec<String> }

    impl Notes {
        fn add(&mut self) {
            if !self.draft.trim().is_empty() { self.notes.push(std::mem::take(&mut self.draft)); }
        }
        fn remove(&mut self, index: u32) { self.notes.remove(index as usize); }
    }

    view {
        Column(gap: 12, padding: 16) {
            Row(gap: 8) {
                TextField(draft, placeholder: "New note", on_submit: add, fill: true)
                Button("Add", action: add)
            }
            List(notes) |note, index| {
                Text(note, fill: true)
                Button("Delete", action: remove(index), style: plain)
            }
        }
    }
}
```

A misspelled field, a wrong type, or an attribute one platform can't honour is a rustc error at
the right span, and your editor shows it too.

## Get started

**[docs/getting-started.md](docs/getting-started.md)** goes from installing the tools to an app
running on an Android emulator and an iOS simulator, then through a screen of your own, a
capability, a UI test and release builds:

```sh
cargo install --locked ferrotwin-cli
ferrotwin new places --id com.yourname.places && cd places
ferrotwin doctor
ferrotwin run android        # or, on a Mac: ferrotwin run ios
maestro test flows/
```

## What there is

- **Both platforms, from one source.** Android 8+ (API 26) through Compose, and iOS 17+ through
  SwiftUI. `ferrotwin run` builds, installs and starts the app on an emulator, phone or simulator.
  `ferrotwin build android --release` makes a signed APK and AAB, and `ferrotwin build ios --archive` a
  signed .ipa.
- **The desktop, as a spike:** `ferrotwin run desktop` draws the same screens in a window with
  GPUI, in the app's own process. Canvas and a few controls aren't drawn yet
  ([docs/spikes/desktop.md](docs/spikes/desktop.md)).
- **26 elements:** Column, Row, Box, Flow, Scroll, Card, Modal, Text, TextField, Button, Toggle,
  Picker, Segmented, Slider, DatePicker, List, Canvas (wgpu shaders), Image, Photo, Icon, Progress,
  Spacer, Divider, Native, Tabs and Tab. Every attribute is in
  [docs/reference/elements.md](docs/reference/elements.md).
- **The rest of an app:** components with children and slots, a theme of tokens and roles with
  light and dark colors, translations checked at compile time, a navigation stack in Rust with
  typed route parameters, tabs, deep links and navigation that survives the process, lifecycle
  hooks, background tasks, and `Native("Name", …)` for a view you write once per platform.
- **Capabilities**, each a crate you add to Cargo.toml:

  | Crate | What |
  |---|---|
  | `ferrotwin-links` | open URLs, dial, compose texts |
  | `ferrotwin-notifications` | alerts at a time, an ongoing countdown, tap-to-open |
  | `ferrotwin-contacts` | pick a phone number or a contact with the platform's picker; look people up by name |
  | `ferrotwin-photos` | a photo from the camera or the library |
  | `ferrotwin-haptics` | tap, warning, error and alarm haptics |
  | `ferrotwin-share` | the share sheet: text, a link or files, to what the user picks |
  | `ferrotwin-secure` | small secrets encrypted on the phone: the Keychain, the Android Keystore |
  | `ferrotwin-biometrics` | is it the phone's owner: Face ID, Touch ID, Android's biometric prompt, or the PIN |
  | `ferrotwin-auth` | sign in with an OpenID Connect or OAuth 2 server, in the system's sign-in browser |
  | `ferrotwin-auth-google` | sign in with Google: Android's account sheet, Google's page on iOS |
  | `ferrotwin-auth-apple` | sign in with Apple: iOS's sheet and Apple's button (nothing on Android) |
  | `ferrotwin-location` | where the phone is: one fix, or fixes while the app is in front |
  | `ferrotwin-maps` | a map in a screen with the app's places as pins: MapKit on iOS, Google Maps on Android |
  | `ferrotwin-web` | web pages without leaving the app: the system's in-app browser, and a web view in a screen with a bridge to Rust |
  | `ferrotwin-background` | Rust work while the app isn't open (sync, cleanup), when the system allows |
  | `ferrotwin-push` | push notifications from the app's server, and data for Rust: APNs on iOS (or Firebase), Firebase on Android, with no Kotlin or Swift in the app |
  | `ferrotwin-http` | HTTP through the platform's client, with certificate pins |
  | `ferrotwin-posthog` | PostHog analytics |
  | `ferrotwin-accessibility` | Android: an accessibility service that reads and drives other apps' screens |
  | `ferrotwin-assistant` | Android: be the digital assistant, a status card over the screen |
  | `ferrotwin-notification-listener` | Android: other apps' notifications, their Reply and open actions |
  | `ferrotwin-microphone` | 16 kHz PCM frames streamed into Rust, a Bluetooth headset preferred (Android) |
  | `ferrotwin-whisper` | speech to text in Rust: whisper.cpp from a ggml model |
  | `ferrotwin-speech` | text to speech sentence by sentence, done or stopped, tones (Android) |
  | `ferrotwin-installer` | install an APK; silent updates once the app installed it (Android) |
  | `ferrotwin-apps` | which apps are installed, their names, starting one or a link in it (Android) |
  | `ferrotwin-sms` | send a text without the messages app, sent and delivered (Android) |

- **Testing:** the screens' models are plain Rust that `cargo test` drives, and capabilities take
  fake platforms. Every element takes an `id:` that Maestro, Espresso and XCUITest find, and
  `ferrotwin bench` measures startup and scrolling on both platforms.

Measured on a production app port, ferrotwin vs the Kotlin Multiplatform original: about 4,400 lines
of Rust where the hand-written Kotlin and Swift UIs were 11,285, on the same core, and an arm64
build 0.33 MB larger. Its own Maestro flows pass unchanged on Android and on the iOS
simulator.

## What's not there yet

- **More capabilities.** There are no maps or in-app purchases yet. Each one has a spec ready
  to build in [docs/contributing/capabilities/](docs/contributing/capabilities/), and they're
  ordered in [docs/contributing/](docs/contributing/README.md).
- **A real iPhone.** Everything on iOS has run on the simulator only. The .ipa that `--archive`
  signs hasn't been installed on a phone, and `ferrotwin run ios` targets simulators.
- **iOS's edge swipe back** is unproven: XCTest's synthesized drags don't start it on the
  simulator, so no flow covers it. Each screen's own back button works on both platforms.
- **No hot reload and no previews:** a change means a rebuild. Phones only: no desktop or web.

## How it compares

- **Kotlin Multiplatform** shares the logic, but every screen is still written twice. ferrotwin
  generates both.
- **Compose Multiplatform** draws its own components on iOS. A ferrotwin screen is SwiftUI there.
- **React Native** and **Expo UI** drive native views from a JS engine at run time. ferrotwin has no
  runtime of its own: the generated code is ordinary Compose and SwiftUI.
- **Flutter** draws every control itself. ferrotwin uses the OS's controls.

The full comparison, WaterUI included, and how a screen becomes Compose and SwiftUI are in
[docs/how-it-works.md](docs/how-it-works.md).

## Documentation

The user-facing pages are also a website, with search: **https://jacobbanghart.github.io/ferrotwin/**.

| | |
|---|---|
| [docs/getting-started.md](docs/getting-started.md) | from nothing to an app on both platforms |
| [docs/using-ferrotwin.md](docs/using-ferrotwin.md) | building an app: ferrotwin.toml, navigation, capabilities, iOS signing, benchmarks |
| [docs/reference/elements.md](docs/reference/elements.md) | every element, attribute and theme section (generated) |
| [docs/how-it-works.md](docs/how-it-works.md) | the compiler, the generated projects, capabilities, the repository's layout |
| [docs/opinions.md](docs/opinions.md) | the rules ferrotwin enforces on purpose, and why |
| [docs/decisions.md](docs/decisions.md) | the owner's design decisions |
| [docs/versioning.md](docs/versioning.md), [docs/upgrading.md](docs/upgrading.md), [CHANGELOG.md](CHANGELOG.md) | what counts as breaking, moving an app to a new ferrotwin, what changed |
| [CONTRIBUTING.md](CONTRIBUTING.md) | working on ferrotwin: building, the checks, adding an element |
| [docs/contributing/](docs/contributing/README.md) | adding a capability, and a spec for each missing one |

Apps on ferrotwin live in their own repositories and pin a ferrotwin release
([docs/versioning.md](docs/versioning.md)).

## License

MIT or Apache-2.0, at your option: [LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE).
