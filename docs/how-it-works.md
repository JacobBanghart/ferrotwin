# How ferrotwin works

What ferrotwin is, set against the alternatives, then how a screen becomes Compose and SwiftUI, what
an app crate holds, how capabilities plug in, and the repository's layout. To build an app, start
with [getting-started.md](getting-started.md); the view language is in
[reference/elements.md](reference/elements.md).

## How it differs

ferrotwin is a compiler, not a UI layer that runs on the phone. A screen becomes ordinary Compose and
SwiftUI source when the app builds, and that source is what runs: there's no JS engine, no renderer
of its own and no view tree in Rust. What ships is a Rust library (the state and the logic), the
generated screens, and about 3,400 lines of Kotlin and Swift runtime (navigation, lifecycle, dialogs,
the canvas view and the like). The only pixels ferrotwin draws itself are inside a `Canvas`.

As of 2026-11, and the others move:

| | You write | Who draws | On the phone |
|---|---|---|---|
| **ferrotwin** | Rust, once | SwiftUI and Compose, generated at build time | Rust library, generated native UI |
| **Kotlin Multiplatform, native UI** | Kotlin logic, then each UI by hand | SwiftUI and Compose | Kotlin library, your two UIs |
| **Compose Multiplatform** | Kotlin, once | Compose on Android, its own canvas on iOS | Kotlin, the Compose runtime |
| **React Native** | JS or TS, once | Native views, created and updated at run time | JS engine, your bundle |
| **Expo UI** | JS or TS, once | SwiftUI and Compose, driven from React at run time | JS engine, your bundle |
| **Flutter** | Dart, once | Its own widgets, through its own engine | Engine, compiled Dart |
| **WaterUI** | Rust, once | UIKit on iOS, self-drawn on Android | Rust library and its backend |
| **Tauri** | Web UI, Rust backend | The system's WebView | Rust binary, your web bundle |
| **Electron** (desktop) | Web UI, JS | Bundled Chromium | Chromium, Node.js, your bundle |

- **Kotlin Multiplatform** is the closest in shape: a shared core under native UI. It stops at the
  logic, so every screen is still written twice, which is what ferrotwin generates. Measured on a production app port:
  the Kotlin Multiplatform original's hand-written Compose and SwiftUI over a shared core are
  11,285 lines; on that core, its ferrotwin app is about 4,400.
- **Compose Multiplatform** shares the UI too, but on iOS it draws its components on a canvas. A
  ferrotwin screen is SwiftUI there.
- **React Native** shows native widgets as well, through a tree that JS builds and diffs while the
  app runs, and what TypeScript doesn't catch turns up there. In ferrotwin it's a rustc error at the
  right span. **Expo UI** is the nearest thing in TypeScript: real SwiftUI and Compose, with React
  still driving them.
- **Flutter** takes the other side. It has its own implementation of every control, so an app looks
  the same on every OS version. ferrotwin follows the OS, and that means text input, accessibility and
  scroll physics are the OS's too.
- **Tauri** is Rust behind a web UI, and **Electron** ships a browser with the app. Neither shows
  native widgets.

What that costs:

- Phones only: no desktop and no web.
- No hot reload and no previews. A change is a rebuild.
- 26 elements, and what the two platforms can't do alike is an error or a `Native`.
- One real app, not yet on a real iPhone, and seven capability crates against years of packages.

### ferrotwin and WaterUI

WaterUI is the nearest Rust project, and from outside they look alike: an app crate that holds only
Rust, and a CLI that generates and manages the native projects. Both are pre-1.0. They part over
what happens to a view. This is WaterUI's `dev` branch in 2026-11; its 0.5.2 release still lists
Android Views.

| | ferrotwin | WaterUI |
|---|---|---|
| A view is | input to a compiler: `screen!` becomes SwiftUI and Compose source | a Rust value, live while the app runs |
| iOS | SwiftUI | UIKit, through objc2 |
| Android | Compose, the platform's widgets | Hydrolysis: self-drawn, through HWUI `RenderNode` display lists |
| Elsewhere | nothing | macOS (AppKit); Hydrolysis on macOS, Linux, Windows and web; GTK4, experimental |
| Writing a screen | a checked DSL with one spelling per meaning | ordinary Rust functions and modifiers |
| State | a plain struct behind a lock; the native store re-reads what changed | `Binding` and `Computed`; the views that read a value update |
| Reading the UI | generated source, in Xcode and Android Studio | Rust; `water preview` renders a view to an image |

WaterUI reaches far more platforms, and a screen is plain Rust. ferrotwin gives up both so that every
screen, on Android too, is the platform's current UI framework, in source you can open and debug.

## How it works

```
examples/notes/src/lib.rs ── screen! { struct, impl, view }
        │
        ├─ cargo build ── ferrotwin-macros (proc macro, compile time)
        │      checks names, types, actions and the WGSL shader (naga), then expands to:
        │      • the struct + impl as written
        │      • NotesModel: a UniFFI object that owns the state behind a mutex, with getters,
        │        setters for bound inputs, the actions, and an observer it notifies of
        │        each change (every one: Notes has a canvas)
        │      • NotesCanvas0: a UniFFI object wrapping ferrotwin::canvas::ShaderCanvas (wgpu)
        │
        └─ ferrotwin (the CLI) ── UniFFI's Kotlin (JNI) and Swift bindings for every crate, then
               the same checker, then:
               • NotesScreen.kt: a NotesStore (Compose snapshot state) + @Composable NotesScreen
               • NotesScreen.swift: an @Observable NotesStore + SwiftUI NotesScreen
               • the app around them: entry points, manifest/entitlements, each capability's
                 adapter, and the ferrotwin runtime (TwinCanvas: a TextureView / CAMetalLayer view
                 that hands its native surface to Rust and draws a frame per display refresh)
```

Rust owns the state. The native store mirrors it: an input calls the setter, Rust mutates and
names the shown values that changed, and the store re-reads just those, all synchronously on
the UI thread, so a TextField keeps its IME composition. A change that shows nothing (a timer's
tick, a lifecycle hook) isn't sent at all, unless the screen has a canvas, which redraws on any
change. Because the state lives in Rust and not in an Activity or a View, it survives Android's
Activity recreation (rotation) unchanged.

The parser and checker live in one crate (`ferrotwin-dsl`), used by both the proc macro and
the CLI, so the Rust, Swift and Kotlin always come from the same checked tree.

### The pipeline

```
screen! ─ parse (ast.rs) ─ check (check.rs) ─┬─ rust.rs: the model, at compile time
                                             └─ lower (lower.rs) ─┬─ kotlin.rs: Compose
                                                                  └─ swift.rs: SwiftUI
```

The checker says what was written. `lower` says what it means, once, in a tree with no Kotlin or
Swift in it. The two emitters print that tree, and neither can name the checker's elements, so
Android and iOS agree by structure: what an element takes of its parent (`Fill`), the parent it sits in, the rows
around it and what it reads of them, the color a Text falls back to, what's drawn of an edge,
defaults both platforms share, which Modals go over the screen, what a component's function is, and
what can move into a function of its own. What's left in kotlin.rs and swift.rs is how each
platform spells it.

Two decisions aren't all in the tree. How many lines make a piece big is one rule (`SPLIT_LINES`),
but it counts each emitter's own lines, so a screen is cut in different places on each. What a Text
on a fill gets is worked out by the checker, because a component's use depends on it (its key, and
whether a parameter can choose a fill).

`crates/ferrotwin-dsl/tests/lower.rs` prints every example from one tree and asserts on the tree.

### Compile-time checks

Mistakes are rustc errors at the right span:

```
error: no field `drfat` on the screen's struct (available: draft)
51 |                 TextField(drfat, placeholder: "New note", on_submit: add)
   |                           ^^^^^
error: shaders/orbits.wgsl: error: invalid field accessor `usr`
error: Canvas needs `label: "…"`: it's what VoiceOver and TalkBack read
```

The checker also covers type mismatches, actions that don't take `&mut self`, indexed actions
used outside a List, unknown elements and arguments, and generated-name collisions.

### Elements

Every element, every attribute it takes, `if`, `for`, expressions and components are in
[reference/elements.md](reference/elements.md). It's generated from the checker, so
it's complete and current (the editor shows the same words when hovering a view). The
elements: Column, Row, Box, Flow, Scroll, Card, Modal, Text, TextField, Button, Toggle, Picker,
Segmented, Slider, DatePicker, List, Canvas, Image, Photo, Icon, Progress, Spacer, Divider,
Native, Tabs and Tab.

A screen can declare `component Name(param, …) { … }` pieces between its impl and its view, used
as `Name(param: value, …)`. A component takes children where its body says `children`, and a
parameter written alone in its body is a named slot:

```rust
component Section(heading, open) {
    Card(padding: 0) {
        Text(heading, style: title)
        if open { Column(padding: lg) { children } }
    }
}

Section(heading: t("account:privacy"), open: expanded == "privacy") {
    AccountField(…)    // the screen's own fields, actions and rows
}
```

A use of a component with children becomes a function of its own, a `@Composable` with content
lambdas and a SwiftUI View generic over its content. Components every screen in a crate can use
go in `ferrotwin::components! { … }` in its `src/components.rs`, a module of the crate
(`mod components;`). `screen!` reads that file to check a use, and a proc macro can't point into
a file it read, so `components!` also defines a hidden `macro_rules!` holding its own tokens: a
screen with errors expands once more through it (`__screen_with_components!`), and a mistake in a
component is reported at its line in src/components.rs, with a note naming the screen that uses
it. A screen without errors expands as before.

Words for people can be `t("ns:key")` instead of a literal (Text, Button titles and labels,
TextField placeholders, Toggle titles, Icon and Image labels), from the catalog ferrotwin.toml's
`[i18n]` names, which a crate that says `t()` must have: keys are checked when it compiles.

What only the platform knows is in `ferrotwin::platform`: the app's data directory, the locale and
language, and whether the system is in dark mode (the runtime sets them at launch and when they
change), and `format_date(epoch_ms, "yMdjms")`: a date as the phone writes it, from an ICU
skeleton. ferrotwin.toml's `start = "fn_name"` names a `#[uniffi::export] fn` the app calls once at
launch, before any screen (to open a database, install a translator). With `start-in-background =
true` it runs on a thread of its own while the first frame is prepared, and what touches the app
(the first screen, a link, a tapped notification, what Rust posts to the main thread) waits for it.

An app can have a `theme.toml` of design tokens: `[spacing]`, `[radius]`, a raw `[palette]`,
`[colors]` roles that name it (light and dark, and `on` for the color of content on them),
`[text]` styles, `[defaults.Element]` and `[look.name]`. Lengths take numbers or token names
(`padding: lg`); colors take roles (`color: text_secondary`; a palette name in a view is an
error). ferrotwin knows a core set of roles (`background`, `surface`, `text`, `text_secondary`,
`border`, `primary`, `on_primary`, `error`, `on_error`) and type styles (`display`, `title`,
`headline`, `body`, `label`, `caption`, `small`): its elements read them where a view says
nothing, and they become Material's color scheme and typography and iOS's tint, so the native
controls wear the app's colors. A view names `title`, `headline`, `body` or `caption` with or
without the app's own style of that name; `display`, `label` and `small` once theme.toml's
`[text]` has them. Text styles follow the user's text size on both platforms (to
`max_scale` if a style sets one). Names are checked at compile time, and the CLI generates
`Tokens` for Compose and SwiftUI. The roles and sections are in
[reference/elements.md](reference/elements.md#the-theme).

A view's arguments name actions run as the screen moves through its lifecycle, with the same
meaning on both platforms (the runtime's TwinLifecycle.kt and TwinLifecycle.swift do it):

| Hook | Runs when | Android | iOS |
|---|---|---|---|
| `on_enter` / `on_exit` | the screen comes to / leaves the top of the navigation stack (pushed, uncovered by a pop, the first screen, its tab chosen; popped, covered by a push or another tab) | composed on top of TwinNavHost | on top of the Rust stack |
| `on_start` / `on_stop` | entered and the app in the foreground / covered, popped or the app in the background | ON_START / ON_STOP | scene out of / into `.background` |
| `on_resume` / `on_pause` | started and interactive; the shade, a permission dialog or a link pauses | ON_RESUME / ON_PAUSE | scene `.active` / `.inactive` |
| `every_second` | each second between on_start and on_stop, the first at the start | | |
| `on_back` | back (the button, the gesture) asks the screen instead of leaving | BackHandler | |

They come in order and in pairs (enter, start, resume … pause, stop, exit); rotation calls none.
Load what a screen shows in `on_enter`; use `on_start`/`on_stop` for what must stop while it
isn't seen (a timer's ticks).

Navigation is a stack in Rust (`ferrotwin::navigation`). A screen's `#[param]` fields make a typed
route (`push(NoteRoute { id: 42 })`, checked by rustc, given to the model before `on_enter`),
and a view can be a tab bar, each tab a stack of its own:

```rust
view {
    Tabs {
        Tab(Inbox, title: "Inbox", icon: "envelope", badge: unread)
        Tab(People, title: "People", icon: "person.2.fill")
    }
}
```

A tab switched away from is covered (its top screen exits, and enters when it's chosen again), a
tap on the chosen tab pops it to its root, and Android's back leaves a tab's stack, then goes to
the first tab. With `restore-navigation = true` the navigation comes back after the OS ends the
app ([using-ferrotwin.md](using-ferrotwin.md), "Navigation").

Any element takes `id: "…"`: a Compose testTag (a resource-id for uiautomator and Maestro) and
an iOS accessibilityIdentifier.

A binding is a field, a `&self` method, a List item, or a field of a List item's record
(`note.text`). Text shows String, `Option<String>` (None as nothing), i32 and f64. Records are
structs declared in the `screen!` after the state struct; their fields are String,
`Option<String>`, bool, i32 or f64. Actions are `fn(&mut self)` or `fn(&mut self, index: u32)`.

Every element has one box, in one order from the outside in, whatever order it's written in:
margin, size, shadow, the fill and border on one `radius`, padding, content. A Card is a Column in
the `card` look, which goes on anything, so a tappable pill is the Text, not a wrapper around it:

```rust
Text(item.status, style: small, color: error, radius: radius_sm, background: status_wash, padding_x: sm,
     margin_bottom: xs, action: open(index), id: item.tag)
Row(look: card, gap: sm, action: open_settings) {
    Icon("gearshape", size: 18, decorative: true)
    Text(t("home:settings"), fill: true)        // nothing fills unless it says
    Icon("chevron.right", size: 16, decorative: true)
}
Box(frame: 8, radius: round, background: success)    // a dot (`round`: a [radius] token, 9999)
```

Canvas shaders get a prelude (`crates/ferrotwin-dsl/src/prelude.wgsl`) with
`twin.resolution`, `twin.time` and `twin.user` (the `uniforms` method's `[f32; 4]`, read every
frame), and supply `fs_main`.

## The app holds only Rust

```
examples/notes/
  Cargo.toml     depends on ferrotwin, ferrotwin-links, ferrotwin-notifications
  ferrotwin.toml    id, name, version, root screen, icon background, and settings capabilities ask for
  assets/        icon.png: 1024 px, opaque
  src/lib.rs     screen! { state, logic, view }
  shaders/       the canvas shader
  tests/         the model and its platform calls, against fake adapters
```

```sh
ferrotwin run android --app examples/notes      # build, install and start on a device/emulator
ferrotwin build android | generate android
ferrotwin build android --release               # R8-shrunk APK + AAB; signed with FERROTWIN_KEYSTORE…
ferrotwin run ios --app examples/notes          # build, boot a simulator, install, start, follow its output (a Mac)
ferrotwin build ios --archive                   # .xcarchive + signed .ipa for devices, from ferrotwin.toml [ios]
ferrotwin generate ios                          # anywhere; ferrotwin build ios needs a Mac
ferrotwin doctor [--platform ios]               # this CLI vs the app's ferrotwin, pinned versions, tools per platform
ferrotwin bench --compare kmp=com.example.kmp   # startup and scrolling by the OS's numbers, vs another app
```

Everything native is generated under `target/ferrotwin/<app>/`:

- **Android**: a Gradle project. `:bindings` holds UniFFI's Kotlin. There's one module per
  capability crate, with its adapter and manifest; Android's manifest merger combines their
  permissions, services and receivers. `:app` holds the generated screens, `TwinApplication`
  (loads the library and installs each capability) and `MainActivity`.
- **iOS**: an XcodeGen project with the bindings, the screens, each capability's Swift, a
  generated `App`, the entitlements the capabilities need, and one module map for the C modules.

Unless it uses `Native`: what no element does, the app can write itself, once per platform,
and keep its state in Rust. `Native("Sparkline", values: points, level: bind(level), size: 24)`
calls `Sparkline(values = store.points, level = store.level, onLevelChange = { … }, size = 24.0,
modifier = …)` in Compose and `Sparkline(values: …, level: Binding(…), size: 24)` in SwiftUI
(arguments in the order written: Swift's memberwise init wants the View's properties in that
order). The views go in the app
crate's `android/kotlin/` (package: the app's id) and `ios/`, as a capability's native code
does; one that's missing is a CLI error showing the signature the screen calls.
examples/gallery has two (GalleryBadge, GalleryRowMark).

## Capabilities

A capability is an ordinary crate with a Rust API, a Kotlin and a Swift adapter, and a
`[package.metadata.ferrotwin]` section. Depending on it is all an app does:

```rust
ferrotwin_notifications::schedule(Alert { id: 1, channel: "reminders".into(), title: …, body: …,
                                      at_ms: now_ms() + 10_000, time_sensitive: true });
ferrotwin_links::dial("+1 555 0100", |opened| { … });
```

The adapter implements a UniFFI foreign trait (`NotificationsPlatform`, `LinksPlatform`) and
installs it at startup; the Rust API calls through it. Tests install fakes and assert what the app
asked the phone to do (`examples/notes/tests/model.rs`).

```toml
[package.metadata.ferrotwin]
name = "notifications"                      # its section in the app's ferrotwin.toml
android-namespace = "dev.ferrotwin.notifications"
android-install = "dev.ferrotwin.notifications.TwinNotifications.install"
android-placeholders = { ferrotwinOngoingReason = "ongoing-reason" }   # manifest ← ferrotwin.toml
ios-install = "TwinNotifications.install"
ios-frameworks = ["UserNotifications"]
ios-entitlements = ["com.apple.developer.usernotifications.time-sensitive"]

# What goes into the app only with one of the crate's features on (ferrotwin-http's platform-verifier).
[package.metadata.ferrotwin.android-features.platform-verifier]
dependencies = ["org.rustls:rustls-platform-verifier:0.2.0"]
repositories = ["https://…"]
network-security = true                     # android/network-security.xml, into the config for pins
```

Native sources live in the crate's `android/` (`AndroidManifest.xml`, `kotlin/`, `res/`) and
`ios/` directories. A setting a capability needs that the app didn't give is a build error naming
the key.

| Crate | What |
|---|---|
| `ferrotwin` | `screen!`; the runtime: current activity and intents, theme, GPU canvas (`canvas` feature) |
| `ferrotwin-links` | `open`, `dial`, `sms`: the platform's own apps, with each platform's URL quirks; each answers whether the phone took it |
| `ferrotwin-contacts` | pick a person from the address book with the platform's own picker; `find` people by name with their numbers; answers come back to closures |
| `ferrotwin-photos` | a photo from the library or the camera, cropped square with the platform's own screens; a temporary JPEG's path comes back to a closure |
| `ferrotwin-posthog` | product analytics through PostHog's own Android and iOS SDKs: events, screen views and an identity; nothing is sent until `setup` runs with a project key |
| `ferrotwin-haptics` | `play(Haptic::Warning / Error / Alarm)`: iOS's notification feedback (and the long vibration for an alarm), Android's vibrator and reject haptic |
| `ferrotwin-share` | `share(item, answer)`: Android's chooser (`ACTION_SEND`, files through a FileProvider, the chosen app reported back), iOS's `UIActivityViewController`; files only from the data directory and cache |
| `ferrotwin-secure` | `set`/`get`/`remove`/`clear`, synchronous: iOS Keychain items (`…ThisDeviceOnly`, wiped at the first launch after an install), Android AES-256-GCM files in `noBackupFilesDir` under a Keystore key |
| `ferrotwin-biometrics` | `authenticate(request, answer)`, `availability`, `kind`: iOS's LocalAuthentication (a fresh context each time), Android's androidx.biometric, registered by each activity as it's created, so a prompt answers through a rotation; the generated `ComponentActivity` is enough |
| `ferrotwin-auth` | `discover`, `sign_in(&provider, answer)`, `refresh`: OAuth's authorization code with PKCE, all of it Rust over ferrotwin-http; the adapters only show the page and hand back the redirect: iOS's `ASWebAuthenticationSession`, Android's Auth Tab, or a Custom Tab over an activity of its own whose result is the same |
| `ferrotwin-auth-google` | `sign_in(&request, answer)`, `sign_out`: Android's Credential Manager with Google's button request; on iOS only Rust, Google as one more OpenID Connect server over ferrotwin-auth, or with the `ios-sdk` feature GoogleSignIn. Who it is comes from the ID token's payload on both |
| `ferrotwin-auth-apple` | `sign_in(&request, answer)`, `state(user, answer)`, `on_revoked`: iOS's `ASAuthorizationController` and `getCredentialState`; Android has none (`Unavailable`). `Native("TwinAppleButton", tap: …)`: `ASAuthorizationAppleIDButton`, nothing on Android |
| `ferrotwin-location` | `current(request, answer)` and `watch(request, handler)`: Android's fused location provider (Google Play services), iOS's Core Location; asks "while using the app", and watches pause in the background |
| `ferrotwin-maps` | `Native("TwinMap", map: …)`: SwiftUI's `Map` (MapKit), Google's `GoogleMap` for Compose (maps-compose), driven by name (`set_markers`, `show`, `fit_markers`, `select`, `on_select`, `on_camera_moved`). Rust keeps each map's state and does the camera's maths (metres to a share of the Mercator world); the views read it again when it changes |
| `ferrotwin-web` | `browse(url, answer)`: iOS's `SFSafariViewController` (answers when closed), Android's Custom Tabs over the activity in front (answers as it opens), or the browser where none has them; https and http only. `Native("TwinWebView", web: …)`: a `WKWebView` or Android `WebView` in a screen, driven by name (`configure`, `load`, `post_message`, `on_event`), one view per name kept across configuration changes, the bridge only for listed origins' main frames |
| `ferrotwin-background` | `schedule(job)` and `on_run(name, handler)`: Android's WorkManager, iOS's BGTaskScheduler; the handler runs on its own thread, the app's process started for it if need be; on iOS perhaps never |
| `ferrotwin-push` | `register(answer)`, `on_token`, `on_opened`, `on_message`: APNs on iOS (the device token through `ios-delegate`, taps through TwinNotifications' delegate; with the `ios-fcm` feature the token goes on to Firebase's SDK), Firebase Cloud Messaging on Android, set up from ferrotwin.toml with no google-services.json; a notification that comes with the app in front is shown by the adapter there; data runs Rust on its own thread, the app's process started for it if need be |
| `ferrotwin-http` | `send`/`get` with a callback answer: the platform's client (HttpURLConnection, URLSession) by default, or ureq + rustls (`rust` feature); certificate pins from ferrotwin.toml, held by both clients (`HttpError::Pinning`); see docs/spikes/networking.md |
| `ferrotwin-accessibility` | Android only: an `AccessibilityService` limited to the apps ferrotwin.toml declares; windows, a node tree copy (password text never copied; nodes covered only by the app's own window count as shown), actions, gestures (a drag with a hold), global actions, the accessibility button |
| `ferrotwin-assistant` | Android only: `VoiceInteractionService` + session: a bottom card, not full screen, touches passing to the app under it; the same card as an activity for the accessibility-button route |
| `ferrotwin-notification-listener` | Android only: a `NotificationListenerService`; posts and removals with MessagingStyle messages, Reply through RemoteInput, content intents kept in memory and sent with the app's background-start right |
| `ferrotwin-microphone` | `record`/`record_until`: AudioRecord (`VOICE_RECOGNITION`) frames streamed into Rust from the adapter's thread, a Bluetooth SCO/LE headset as the communication device, a cancel flag, `Silenced` (Android) |
| `ferrotwin-whisper` | `SpeechToText::load`/`transcribe`: whisper.cpp (whisper-rs) compiled into the app's library; no adapter; `android-cxx-shared` ships libc++_shared.so |
| `ferrotwin-speech` | `speak` one utterance per sentence, answered Done/Stopped; `stop`, `synthesize_to_file`, tones, `headset_connected` (Android TextToSpeech) |
| `ferrotwin-installer` | `install(apk, updates)`: PackageInstaller sessions with `USER_ACTION_NOT_REQUIRED`; PendingUserAction starts Android's confirmation (Android) |
| `ferrotwin-apps` | `installed`/`label`/`launcher_apps` (PackageManager, a `<queries>` for launcher apps) and `launch`/`view` in a new task (Android) |
| `ferrotwin-sms` | `send(to, body, updates)`: SmsManager multipart with per-part sent/delivered PendingIntents, aggregated in Rust (Android) |
| `ferrotwin-notifications` | channels; alerts at a time (Android: timer + wake lock + an alarm, exact if the user allows it, persisted and re-armed after restarts; iOS: notification center, time-sensitive); an ongoing countdown (Android foreground service; iOS: none yet); a tapped alert pushed to `on_opened(|id| …)` on the UI thread, in front or from a cold start |

Certificate pins are platform config in ferrotwin.toml. The CLI writes them into Android's network
security config and iOS's Info.plist (`NSPinnedDomains`), and checks them when it generates: base64
SHA-256 keys, at least two (a backup), and a warning for an expiry that's missing or past.

```toml
[[http.pins]]
domain = "api.example.com"
include-subdomains = false
expires = 2027-06-01          # Android stops enforcing them then; iOS builds after it leave them out
ca = ["…", "…"]               # a CA's key in the chain (or leaf = […]): openssl … | openssl dgst -sha256 -binary | base64
```

## Visual diffs

`scripts/ui-diff` captures screenshots, test-ID bounds and the TalkBack tree on the Android
emulator in light, dark and large-text modes, and writes before | after | changed images and a
report to `target/ui-diff/<name>/` (OUT= to put it in docs). It prints only the summary table.

```sh
scripts/ui-diff base main      # examples/gallery at main vs the working tree: a PR's visual diff
scripts/ui-diff base main rows inputs   # …in those states too
```

The reference side is captured once per commit (cached in ~/.cache/ferrotwin-ui-diff). The emulator is
booted if none is running and stopped afterwards; if it goes away mid-run it's booted again and the
run resumes. Options: `AVD=` (the device: ferrotwin-pixel7 by default; ferrotwin-small, ferrotwin-tablet and
ferrotwin-fold are set up too), `EXAMPLE=` (another example, examples/gallery by default), `MODES=`,
`DATASETS=` (for an example with a datasets/ directory: each is put into the app by
scripts/ui-diff-seed, as files/dataset.json, which the app reads at launch),
`GPU=swiftshader_indirect` (the tablet and fold), `OUT=`. States beyond the root screen are test
IDs to tap (the example's ui-states/; the gallery's are inputs, rows, keyed and tabs).

## Layout

| Path | What |
|---|---|
| `crates/ferrotwin-dsl` | parser, checker, lowering, Rust/Swift/Kotlin emitters; golden and error tests |
| `crates/ferrotwin-macros` | the `screen!` proc macro |
| `crates/ferrotwin` | runtime (Rust + `android/` + `ios/`) |
| `crates/ferrotwin-cli` | the `ferrotwin` command: project discovery, bindings, Gradle and XcodeGen projects |
| `crates/ferrotwin-links`, `crates/ferrotwin-notifications`, `crates/ferrotwin-contacts`, `crates/ferrotwin-photos`, `crates/ferrotwin-posthog`, `crates/ferrotwin-haptics`, `crates/ferrotwin-share`, `crates/ferrotwin-secure`, `crates/ferrotwin-biometrics`, `crates/ferrotwin-auth`, `crates/ferrotwin-auth-google`, `crates/ferrotwin-auth-apple`, `crates/ferrotwin-location`, `crates/ferrotwin-maps`, `crates/ferrotwin-web`, `crates/ferrotwin-background`, `crates/ferrotwin-push`, `crates/ferrotwin-http`, `crates/ferrotwin-accessibility`, `crates/ferrotwin-assistant`, `crates/ferrotwin-notification-listener`, `crates/ferrotwin-microphone`, `crates/ferrotwin-whisper`, `crates/ferrotwin-speech`, `crates/ferrotwin-installer`, `crates/ferrotwin-apps`, `crates/ferrotwin-sms` | capabilities |
| `examples/notes` | notes, a reminder and a call: a GPU canvas, notifications and links, with Maestro flows |
| `examples/gallery` | every element, attribute and keyword once (tests/coverage.rs holds it to the checker): building it compiles every construct the emitters write; what `scripts/ui-diff` compares across commits |
| `examples/biglist` | a benchmark: a List of 100 to 10,000 records as it changes (docs/spikes/lists.md) |
| `examples/feed` | the async and networking spikes: slow work off the UI thread, and posts from a public JSON API |
| `examples/navigation` | tabs with a stack each, typed route parameters, links and restored navigation, with Maestro flows |
| `examples/capabilities` | the address book, photos, haptics and analytics, one button each: the capabilities no other example installs, so verify compiles their adapters; flows/ drives the real ones |
| `crates/ferrotwin-dsl/tests/big-app` | a test-only app the size and shape of a real one, never built: what the splitting and component-function tests cut up |

Apps on ferrotwin live in their own repositories, each pinning a ferrotwin commit.
