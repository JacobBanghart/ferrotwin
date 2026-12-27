# ferrotwin-accessibility

An Android accessibility service from Rust: the windows on screen, a copy of an app's node tree,
actions on its nodes, gestures, global actions and the accessibility button. iOS has no API that
reads or drives another app. The API's doc comments in `crates/ferrotwin-accessibility/src/lib.rs`
are the detail; this page is the overview.

**Android only.** An iOS build that depends on it stops with a compile error. An app for both
platforms takes it under `[target.'cfg(not(target_os = "ios"))'.dependencies]` and calls it under
`#[cfg(not(target_os = "ios"))]` ([using-ferrotwin.md](../using-ferrotwin.md#android-only-capabilities)).

## Setting it up

```toml
# Cargo.toml
ferrotwin-accessibility = "=0.6.1"

# ferrotwin.toml (the first three required)
[accessibility]
packages = "com.example.chat,com.example.mail"   # the only apps it may read
description = "What Settings shows under the switch: why the app reads the screen."
accessibility-tool = false   # Android's isAccessibilityTool; true only for an app built for people with disabilities
dynamic = false   # optional: true lets set_readable choose any apps at run time (below)
screenshots = false   # optional: true lets the service take screenshots of readable windows (below)
```

**Which apps it reads.** Always the app's own windows. Besides those, by default, `packages`:
`set_readable` only narrows that list (an app the user turns off), and a package it doesn't name
is ignored with a warning. With `dynamic = true` the app keeps the list at run time instead, for
an app whose user picks the apps it may read (a settings page listing them):

- `set_readable(list)` makes exactly `list` readable, whatever `packages` names (repeats and blanks
  dropped); an empty list leaves only the app's own;
- `packages` is the readable set until the first `set_readable`, so call it at start and whenever
  the user's list changes (it lives in memory: the process starting again resets it);
- the service's XML has no package filter (`android:packageNames` is `@null`); the adapter sets the
  running service's filter to the readable set plus the app's own when it connects and on every
  `set_readable`, so events come only from readable apps either way.

Android's own switch in Settings › Accessibility is still the user's; `dynamic` only moves the
choice of apps from the build into the app. Put a warning where the user adds apps: whatever is
added can be read and driven.

The crate's manifest adds `dev.ferrotwin.accessibility.TwinAccessibilityService` (protected by
`BIND_ACCESSIBILITY_SERVICE`) to the app; the app adds nothing. The service's XML asks for window
and content events, interactive windows, view ids, gestures and the accessibility button.

**Turning it on** is the user's: `open_settings()` opens Settings › Accessibility, where they turn
the app's service on and Android warns them. A sideloaded app on Android 13+ must first be allowed
"restricted settings" (App info › ⋮). `on_connected(|up| …)` says when it's bound. For tests:

```sh
adb shell settings put secure enabled_accessibility_services <pkg>/dev.ferrotwin.accessibility.TwinAccessibilityService
# the floating button's press goes to this service (not another one's):
adb shell settings put secure accessibility_button_targets <pkg>/dev.ferrotwin.accessibility.TwinAccessibilityService
```

Setting `enabled_accessibility_services` replaces the list: include the services already there.

## The API

| | |
|---|---|
| `enabled()`, `open_settings()`, `on_connected(Fn(bool))` | the service's state |
| `declared_packages()`, `readable_packages()`, `set_readable(Vec<String>)`, `dynamic()` | what may be read; `set_readable` narrows ferrotwin.toml's list, or with `dynamic = true` replaces it |
| `windows() -> Vec<A11yWindow>` | every window, topmost first, with its app, kind, layer, bounds, `own` and `readable` |
| `top_app_window(&windows, skip_own)` | the top activity window, past the app's own (a voice card) |
| `tree(window_id)`, `top_tree() -> Result<A11yTree, A11yError>` | a copy of a readable window's nodes (depth first, `parent` indices; 40 deep, 5,000 nodes at most) |
| `refresh(&tree, index) -> Result<A11yNode, _>` | one node read again |
| `perform(tree.id, index, A11yAction)` | `Click`, `LongClick`, `SetText { text }`, `ScrollForward`, `ScrollBackward`, `Focus`, `ImeEnter` (the keyboard's Enter on a focused box: search, go, send; Android 11+, `Refused` before) |
| `gesture(A11yGesture, answer)`, `gesture_wait(A11yGesture, timeout)` | `Tap { x, y, duration_ms }`, `Drag { …, duration_ms, hold_ms }`; `scroll_drag(list_bounds, toward_start)` makes the drag a chat list scrolls with |
| `global_action(A11yGlobalAction)` | `Back`, `Home`, `Recents`, `Notifications`, `QuickSettings` |
| `device_state() -> A11yDeviceState` | `screen_on`, `locked` (no service needed) |
| `change_count()` | counts content, scroll and window events from readable apps: note it, act, wait for it to move |
| `on_button(Fn())` | the accessibility button's presses |
| `screenshot(window_id, max_long_edge, A11yImageFormat, timeout) -> Result<A11yScreenshot, _>` | one readable window's pixels, scaled and encoded (`Jpeg { quality }` or `Png`); needs `screenshots = true` (below) |
| `tap_gesture(x, y)` | the `Tap` gesture of a plain tap at a point (`TAP_MILLIS`) |
| `edge_glow(Option<u32>)` | a glow breathing around the screen's edge in a color (`0xAARRGGBB`) while the app is at work, or None to hide it (below) |

## The edge glow

`edge_glow(Some(color))` shows that the app is at work, whatever app is on screen: rings in
`color` fading inward from the screen's edge, following its rounded corners, slowly breathing.
`edge_glow(None)` hides it. It's an accessibility overlay (`TYPE_ACCESSIBILITY_OVERLAY`), so it
needs no permission beyond the service, and:

- touches pass through it and it never takes focus;
- Android leaves it out of every service's windows, so `windows()`, trees and TalkBack never
  see it;
- window screenshots never include it: on Android 14+ they're of the window alone, and on 11 to
  13, where they're cut from the display, it's hidden for the few frames the screenshot takes
  (so it blinks off for each one, and screenshots taken back to back make it flicker);
- it shows only while the service is on, and comes back when the service reconnects.

## Screenshots

`screenshots = true` in `[accessibility]` sets the service's `canTakeScreenshot` (Android 11+).
Enabling the service is all the consent Android asks for, so it's off unless the app needs pixels.
`screenshot(window_id, …)` then answers one window's image, never the whole screen:

- **One window, a readable app's.** The adapter checks the window's app the way `tree` does (a
  readable app or the app's own) and answers `NotReadable` otherwise. On Android 14+ it captures
  that window alone (`takeScreenshotOfWindow`): nothing above it (the notification shade, a
  bubble, another app, this app's own card) is in the picture. On 11 to 13 only the display can be
  captured, so the adapter cuts out the window's rectangle and paints every window above it black
  (`from_display` is true). The image covers `bounds` exactly, scaled so the longer side is at most
  `max_long_edge`.
- **Secure windows.** A window with FLAG_SECURE (banking, passwords, DRM video) answers
  `A11yError::SecureWindow`: report it as unavailable. Android lets only preinstalled tools capture
  secure content. On 11 to 13 Android paints it black instead; an all-black cut answers
  `SecureWindow` too.
- **Rate limit.** Android refuses screenshots closer than 333 ms apart
  (`ERROR_TAKE_SCREENSHOT_INTERVAL_TIME_SHORT`, per window). `screenshot` waits out
  `SCREENSHOT_INTERVAL` (350 ms) since the last one, whichever window it was, and if Android still
  says it's too soon, waits once more and retries once.
- **Threads.** It blocks until the image comes back (`timeout`), so call it from a worker thread.
  Android hands over a `HardwareBuffer`; the adapter copies, scales and encodes it on a thread of
  its own.
- Without `screenshots = true` Android answers `ERROR_TAKE_SCREENSHOT_NO_ACCESSIBILITY_ACCESS`,
  which is `Refused`. Below Android 11, and with no platform, it's `Unavailable`.

What each node carries: `source`, which names the platform node and stays the same in every read while it lives (Android's window id and source node id, as `hashCode` builds them), so a node can be found again in a newer tree; text (never a password field's), hint, description, view id, class,
bounds, and `clickable`, `long_clickable`, `editable`, `password`, `scrollable`, `enabled`,
`focused`, `selected`, `checked`, `showing_hint`, `visible` (Android's) and `shown`: visible, or
covered only by this app's own windows. A voice card over the bottom of a chat covers the message
box, which Android then reports as not visible; `shown` counts it.

## What the service does on purpose

- `clearCache()` before every read and refresh on Android 14+, and window, content and scroll
  events subscribed: without both, a read after a scroll returns the old tree.
- The node handles of the last four trees stay live; an older one's actions answer `Gone`.
- A drag's hold is a second stroke continuing the first (`continueStroke`), so the list doesn't
  fling past what was read.
- The button flag is always on. Android decides from the running service's flag what a press of
  the shortcut does; without it a press turns the service off (seen on API 36).

## Threads and lifecycle

Reads are a binder call per batch of nodes, tens of ms for a chat: call them from a worker thread.
`gesture_wait` blocks for Android's answer, so never on the UI thread; `gesture`'s answer and every
pushed event come on the UI thread, outside any action. The system binds the service while it's
on, starting the app's process at boot; trees die with the process.

## Testing

`cargo test -p ferrotwin-accessibility` runs the crate with a fake platform (the `Fake` in
`src/tests.rs` is the template for an app's). `examples/driver` drives Fixture Chat, a stand-in chat
app that isn't in this repository (set `[accessibility] packages` and `CHAT` to another app's id
to drive that one), on the emulator: `adb shell am start -a android.intent.action.VIEW -d 'driver://a11y?delay=4000&text=…'`,
then bring Fixture Chat to front; logcat's `driver:` lines say what it read, typed and pressed.
`driver://screenshot` takes a screenshot of the top readable window, saves it in the app's files
(`run-as dev.ferrotwin.driver cat files/screenshot.jpg`) and logs its size; with Fixture Chat's
secure screen in front it logs `SecureWindow`, and with an app that isn't readable, `NotReadable`.
UI-automation tools (uiautomator, Maestro, agent-device's snapshot) suspend accessibility services
while attached: use screenshots and the service's own tree.

## Privacy

It reads only the declared apps, keeps nothing on disk and sends nothing anywhere. What the app
does with the text is the app's to declare (Play's accessibility declaration and Data safety form).
