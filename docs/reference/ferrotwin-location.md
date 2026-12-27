# ferrotwin-location

Where the phone is, from Rust: one fix, or fixes as it moves while the app is in front. Android's
fused location provider (Google Play services); iOS's Core Location. The user is asked "while
using the app", and may answer "approximate". Background location isn't here yet (phase 2 of
docs/contributing/capabilities/location.md).

## Setting it up

```toml
# Cargo.toml
ferrotwin-location = "=0.6.1"
```

```toml
# ferrotwin.toml: what iOS shows when it asks. Say what the app does with it.
[location]
when-in-use-reason = "Shows the shelters near you."
```

The crate's Android manifest adds `ACCESS_COARSE_LOCATION` and `ACCESS_FINE_LOCATION`, and its
Gradle dependencies add `play-services-location`. iOS gets `NSLocationWhenInUseUsageDescription`
from `when-in-use-reason` and links CoreLocation.

## The API

```rust
use ferrotwin_location::{current, request_permission, LocationAccuracy, LocationRequest};

fn where_am_i(&mut self) {
    request_permission(LocationAccuracy::Precise, |permission| {
        if !permission.allowed() {
            return MapModel::shared().update(|s| s.status = "Location is off for this app".into());
        }
        current(LocationRequest::default(), |fix| {
            MapModel::shared().update(|s| s.here = fix.ok());
        });
    });
}
```

| | |
|---|---|
| `permission()` | `NotAsked`, `Denied`, `WhileUsing { precise }` or `Always { precise }`, read now; `.allowed()` for either of the last two |
| `request_permission(accuracy, answer)` | asks "while using the app": `Precise` asks for both, so the user can pick approximate (Android 12+, iOS 14+); `Approximate` asks for coarse only (Android; iOS has one prompt). `answer` gets the permission after the prompt, or now when the OS shows nothing |
| `current(request, answer)` | one fix: `Result<LocationFix, LocationError>`. `LocationRequest { accuracy, max_age_ms, timeout_ms }`, by default precise, a fix up to a minute old, 30 s |
| `watch(request, handler)` | fixes as the phone moves, until the returned `LocationUpdates` is dropped (or `.stop()`). `LocationWatch { accuracy, min_distance_m, interval_ms }`, by default precise, 10 m, 5 s; iOS has no interval and ignores it |
| `open_settings()` | this app's page in the system's settings, where a user who denied location can allow it; false if nothing opened |

`LocationFix` has `latitude`, `longitude`, `accuracy_m` (a radius in metres: "about"),
`altitude_m`, `speed_mps` and `heading_deg` where the platform has them, and `at_ms`, when the fix
was taken.

Every answer and fix comes on the UI thread, outside any action, never before the call returns.
`current` and `watch` never prompt: without the permission they answer `Err(Denied)` from Rust,
without asking the platform. Ask first with `request_permission`, when the user taps something that
needs it.

Errors: `Denied` (not allowed, or taken away), `ServicesOff` (location is off for the whole phone:
the app's settings page can't turn it on, the phone's Settings › Location can),
`Timeout` (no fix in time), `Unavailable` (no Google Play services on this Android, or no platform
installed), `Failed { message }`. A watch ends at `Denied`, `ServicesOff` or `Unavailable`, which is
its handler's last call; `Timeout` and `Failed` leave it running.

## The permission

- `NotAsked` until the app asks. Android has no such state, so the adapter remembers that it asked.
- `Denied`: refused, or restricted (parental controls, MDM). On Android that's after the first
  refusal, though Android still shows its dialog once more. After that, and on iOS after one,
  `request_permission` answers `Denied` without a prompt: offer `open_settings()`, and read
  `permission()` again when the screen starts (`on_start`).
- `WhileUsing { precise: false }`: the user picked approximate (Android's coarse, iOS's reduced
  accuracy): fixes are within a kilometre or so.
- iOS reads `Denied` while location is off for the whole phone, whatever the app was allowed:
  `current` and `watch` answer `ServicesOff` then, not `Denied`.
- A `Precise` `current` waits for a fix within 100 m on iOS (the first is often coarser), and at
  its timeout answers with the best it had, if any.
- `Always` is what Android or iOS says when the app has background location from elsewhere; this
  crate doesn't ask for it.

A screen that shows the permission keeps it in a field and reads it in `on_start` and in
`request_permission`'s answer. A computed value would show it stale: the screen re-reads one only
when a field changes.

## Fixes while a screen shows them

```rust
fn started(&mut self) {
    // FOLLOWING: a static Mutex<Option<LocationUpdates>> (a screen's fields cross to the platform).
    let updates = watch(LocationWatch::default(), |fix| {
        MapModel::shared().update(|s| s.here = fix.ok());
    });
    *FOLLOWING.lock().unwrap() = Some(updates);
}

fn stopped(&mut self) {
    FOLLOWING.lock().unwrap().take();
}
```

Watches pause while the app is in the background (Android: no activity started; iOS: the
background notification) and resume when it comes back, so "while using the app" means the same on
both. Each watch gets its own distance: Android asks the fused provider once per watch; iOS runs
one stream of updates for every watch and `current`, and filters each watch's distance itself.

## What survives what

- The prompt: the screen pauses and resumes (`on_pause`, `on_resume`) around it. On Android a
  rotation or the process ending while it's up still answers, through `TwinResult`, but a process
  that ended loses the Rust `answer`: read `permission()` in `on_start`.
- Process death: watches and a `current` in flight die with it. A screen that wants updates starts
  them in `on_start`.
- The user turning location off for the app in settings: Android restarts the app; iOS answers
  `Denied` to every watch and `current` in flight.

## Store review and privacy

Both stores reject vague reasons: `when-in-use-reason` says what the app does with the location.
If the app sends the location anywhere (a server, analytics), Play's Data safety form and Apple's
privacy labels must list it. The crate itself sends nothing.

## Testing an app that uses it

Install a fake platform in the model tests. It answers the prompt with
`location_permission_answered(permission)` and fixes with `location_fixed(id, fix)` or
`location_failed(id, error)`.

```rust
struct Phone { allowed: Mutex<LocationPermission>, current: Mutex<Vec<u64>> }

impl ferrotwin_location::LocationPlatform for Phone {
    fn permission(&self) -> LocationPermission { *self.allowed.lock().unwrap() }
    fn services_enabled(&self) -> bool { true }
    fn request_permission(&self, _precise: bool) {}
    fn open_settings(&self) -> bool { true }
    fn current(&self, id: u64, _: LocationRequest) { self.current.lock().unwrap().push(id); }
    fn start_updates(&self, _id: u64, _: LocationWatch) {}
    fn stop_updates(&self, _id: u64) {}
}
```

examples/capabilities has "Where am I?", Follow and Stop (`tests/model.rs`), and Maestro flows:
flows/location.yaml allows the prompt and moves the emulator with `setLocation`, and
flows/location-denied.yaml refuses it. Maestro grants every permission at launch unless the flow
says otherwise: both set `permissions: { all: unset }`.
