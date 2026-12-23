# ferrotwin-maps

A map in a screen, with the app's places on it as pins: Apple's map on iOS (MapKit), Google's on
Android (the Maps SDK, through Google's Compose library). The user pans, zooms and taps pins as on
any map on their phone. The app says what's on it, where it looks, and hears what the user did. The
app has no Kotlin or Swift for it.

Google Maps on Android needs [a key](#a-google-maps-key), which is free to use but wants a Google Cloud
project with billing on. iOS needs nothing. Until you have one the app builds and runs on Android, and
Google's map is blank there: no streets, and no pins either. Everything else can be made and tried on iOS.

## Setting it up

```toml
# Cargo.toml
ferrotwin-maps = "=0.6.0"
```

```toml
# ferrotwin.toml
[maps]
android-api-key = "AIza…" # any word until you have one
```

Leaving the key out is an error when the app is built for Android, and an empty one always.

## The API

The view is placed by name; everything else goes through Rust, keyed by that name:

```rust
use ferrotwin_maps::MapMarker;

ferrotwin::screen! {
    pub struct Nearby {
        selected: Option<String>,
    }

    impl Nearby {
        fn on_enter(&mut self) {
            ferrotwin_maps::on_select("nearby", |id| NearbyModel::shared().update(|s| s.selected = id));
            ferrotwin_maps::set_markers("nearby", vec![MapMarker {
                id: "bridge".into(),
                latitude: 51.5055,
                longitude: -0.0754,
                title: "Tower Bridge".into(),
                subtitle: Some("Since 1894".into()),
            }]);
            ferrotwin_maps::fit_markers("nearby");
        }
    }

    view(on_enter: on_enter) {
        Column {
            Native("TwinMap", map: "nearby", height: 320, label: "Places near you")
        }
    }
}
```

`TwinMap` takes `map:` (the name), `height:` (points; default 320) and `label:` (what a screen reader
calls it), in that order, and fills the width.

| | |
|---|---|
| `set_markers(map, markers)` | the pins, in place of those there. The selected one stays selected if its id is still among them. Left out, and logged: a second pin with the same id, and one that isn't on Earth |
| `show(map, MapCamera { latitude, longitude, across_m })` | moves the map: `across_m` is how many metres fit across the view's shorter side, so it shows about the same area on both platforms (500 a few streets, 5,000 a town, 1,000,000 a country) |
| `fit_markers(map)` | moves the map so that every pin is in it, with a margin; one alone gets about a kilometre. With no pins, it stays where it is and waits for the next `set_markers` that has some, unless the user or the app moves the map first. A phone that's turned fits the same pins again, until the map is moved |
| `select(map, Some(id))`, `select(map, None)` | selects a pin, whose title and subtitle show, or none. The map doesn't move. Set the pins first: an id that isn't among them is logged, and does nothing |
| `show_user_location(map, true)` | the user's own dot, [if the app may know](#the-users-own-dot) |
| `on_select(map, handler)` | the user tapped a pin (`Some(id)`), or away from the selected one (`None`) |
| `on_camera_moved(map, handler)` | where the map looks after the user moved it, once it has stopped |
| `release(map)` | forgets the map: pins, camera, selection and handlers. Only an app that names a map for each of many things (`"place-42"`) needs it |

Handlers run on the UI thread, outside any action, and are for what the *user* did: your own `select` and
`show` don't come back through them. A new handler replaces the one before it for that map.

A map that was given no camera fits its pins.

**Opening a screen for a tapped pin:** call `select(map, None)` as you do. The pin would still be selected
when the user comes back otherwise, and a tap on a selected pin says nothing.

### What survives what

- **Rust has it all.** Pins, camera (the user's own moves too) and selection are kept by name, so you can
  set them before the map shows, and it looks as it did after a rotation, or when the user comes back to
  the screen. To start over each time, call `show` or `fit_markers` in `on_enter`.
- **The process ended:** all of it goes. The screen's `on_enter` sets it again.
- Which way the user turned the map (or tilted it, on Android) isn't kept or reported: a map made again has
  north up.

### What differs

| | iOS | Android |
|---|---|---|
| The map | Apple's | Google's, which needs Google Play services: a phone without them shows Google's own message instead |
| A tapped pin | grows, and shows its subtitle | its title and subtitle over it, and Google's map centres it (`on_camera_moved` hears that) |
| Titles | beside every pin, where there's room | on the selected one |
| Controls | — | Google's: zoom buttons, a button to the user's dot, and by a selected pin one to its directions in Google Maps |

On both, a drag that starts on the map moves the map, not the screen it's in: leave room beside a tall map
to scroll the screen by. The map is light or dark as the app is.

## The user's own dot

`show_user_location(map, true)` never asks for permission. With [ferrotwin-location](ferrotwin-location.md),
ask when the user wants it:

```rust
fn show_me(&mut self) {
    ferrotwin_location::request_permission(LocationAccuracy::Precise, |permission| {
        ferrotwin_maps::show_user_location("nearby", permission.allowed());
    });
}
```

Without the permission there's no dot; it shows when there is one.

## A Google Maps key

In the [Google Cloud console](https://console.cloud.google.com/), once for the app:

1. Make a project, and turn billing on for it. Google asks for a card;
   [the Android SDK's maps are free](https://developers.google.com/maps/documentation/android-sdk/usage-and-billing), however many are shown.
2. Turn on **Maps SDK for Android**.
3. Under **Keys & Credentials**, create an API key.
4. Restrict it: to Android apps, with your app's id and the SHA-1 of each certificate that signs it (your
   debug key, your upload key, and the app signing key from the Play Console), and to Maps SDK for Android.
5. Put it in ferrotwin.toml.

The key is in the app, where anyone can read it: the restrictions are what protect it, not secrecy. A
blank map, and `Authorization failure` in the log, is a key that's wrong, or restricted to another app or
certificate; the log says which app and certificate it wanted.

## Store review

- **Google Play's Data safety form:** Google's map sends Google the phone's IP address, model and Android
  version, crash traces, an identifier of its own, and how the map is used
  ([Google's list](https://developers.google.com/maps/documentation/android-sdk/play-data-disclosure)).
- Both maps draw their owner's name and links on themselves. Don't cover them.
- iOS: no permission, no entitlement, and nothing for the privacy manifest.

## Testing an app that uses it

A host test needs no fake: Rust has the map's state, and a test can say what the view would.

```rust
model.on_enter();
let map = ferrotwin_maps::maps_state("nearby".into());
assert_eq!(map.markers.len(), 1);
// The user taps a pin.
ferrotwin_maps::maps_selected("nearby".into(), Some("bridge".into()));
ferrotwin::task::settle();
assert_eq!(model.selected().as_deref(), Some("bridge"));
```

`maps_frame(map, width, height)` is where it looks, in a view that size, and
`maps_camera_moved(map, frame, move_id)` is the user moving it. The maps are the process's: a test that needs
a fresh one uses a name of its own.

examples/capabilities has a map of five places, and flows/maps.yaml drives it on a phone. Maestro finds a pin
by its title on both.
