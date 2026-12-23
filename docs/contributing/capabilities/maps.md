# Maps: `ferrotwin-maps`

> **Built**, as ferrotwin-maps ([reference](../../reference/ferrotwin-maps.md)). What differs from the
> plan below:
>
> - **The adapter keeps no state.** `MapsPlatform` has one method, `changed(map)`; the views read
>   `maps_state(map)` and `maps_frame(map, width, height)` from Rust, so there's one copy of it, and no
>   order of calls to get wrong.
> - **The camera's maths is Rust's**: metres become a share of the Mercator world, which is one line from
>   Google's zoom (in dp, not pixels) and MapKit's `MKMapRect`. `fit_markers` is worked out there too, the
>   same on both, across the date line as well.
> - **`fit_markers` waits for pins** when there are none, and a map with no camera starts that way.
> - **The dot** asks nothing of ferrotwin-location: Android's view checks the permission itself, and
>   MapKit shows none without it.
> - An empty `android-api-key` is an error, not a warning.
> - **Without a key Android's map draws nothing**, pins included (Play services 23 to 25, on the emulator):
>   the plan below hoped for pins. Nor does it move: a drag or a `show` starts, and Google's camera stays. A map
>   made again opens where it should.
>
> Left: a look at Android's map with a real key, beside MapKit's.

**Size:** L. **Depends on:** G4 (views a capability ships, built);
ferrotwin-location (built) for the user's own dot (its permission). **Route parameters
(`#[param]`, built):** tapping a place usually opens its screen, which needs a route with a parameter.
**URL images (`Image(url:)`, built):** not needed: markers use the platform's own pins.

## Goal

A screen shows an interactive map with the app's places as pins. The user pans and zooms with the
platform's gestures, taps a pin to select it, and optionally sees where they are. The app moves
the camera, sets the pins, and hears which one was selected.

## Which map, and why

| | **MapKit on iOS + Google Maps on Android** (decided) | **MapLibre on both** |
|---|---|---|
| What the user sees | each platform's own map, the one they know | the same map on both |
| SDK | iOS: SwiftUI `Map` (iOS 17 API, matching ferrotwin's target), in the OS. Android: `com.google.maps.android:maps-compose` over `play-services-maps` | MapLibre Native (Android, iOS); Compose and SwiftUI wrappers are community projects |
| Key and account | iOS none. Android: a Google Maps Platform API key, restricted to the app's package and signing certificates (Cloud project with billing enabled; the mobile SDKs' map loads have been free, so check current pricing) | a tile provider: a hosted style (MapTiler, Stadia, OpenFreeMap…) or your own tiles |
| Without Google Play services | no map on Android | works |
| Fits ferrotwin | yes: the platform's own, as its widgets are (docs/how-it-works.md, "How it differs") | a look of its own, as Flutter takes |
| Size | iOS nothing; Android Play services' maps module | MapLibre Native on both, several MB each |

**Decided: MapKit and Google Maps (maps-compose)** (K2 in docs/decisions.md). It's what a hand-written app would use
on each platform, and it's ferrotwin's principle that the platform draws. MapLibre is the choice for
an app that needs identical maps, offline tiles or no Google dependency; the API below doesn't
change with it.

## In a screen

```rust
Native("TwinMap", map: "nearby", height: 320, label: "Map of places near you")
```

The controller pattern ([../capabilities.md](../capabilities.md), "Capabilities that are
views"): the view takes its name and size; pins, camera and selection go through the Rust API
keyed by the name. G5 (C3) would later let pins bind to the screen's records directly. That
doesn't block this.

## Proposed Rust API

```rust
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct MapMarker {
    /// The app's id for it: what on_select reports.
    pub id: String,
    pub latitude: f64,
    pub longitude: f64,
    pub title: String,
    pub subtitle: Option<String>,
}

/// Where the map looks: a centre, and how much ground fits across the view's shorter side, in
/// metres. Google's zoom levels and MapKit's spans are converted from that, so one value means
/// the same on both.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct MapCamera { pub latitude: f64, pub longitude: f64, pub across_m: f64 }

pub fn set_markers(map: &str, markers: Vec<MapMarker>);
/// Moves the camera (animated when the view is showing).
pub fn show(map: &str, camera: MapCamera);
/// The camera that fits every marker, with a margin.
pub fn fit_markers(map: &str);
/// Selects a marker (its callout shows), or none.
pub fn select(map: &str, id: Option<&str>);
/// The user's location dot: shown only where ferrotwin-location's permission allows (nothing asks
/// here).
pub fn show_user_location(map: &str, show: bool);
/// A marker tapped (Some(id)) or the selection cleared (None), on the UI thread.
pub fn on_select(map: &str, handler: impl Fn(Option<String>) + Send + Sync + 'static);
/// The camera after the user stops moving the map, on the UI thread.
pub fn on_camera_moved(map: &str, handler: impl Fn(MapCamera) + Send + Sync + 'static);

#[uniffi::export(with_foreign)]
pub trait MapsPlatform: Send + Sync {
    fn markers_changed(&self, map: String, markers: Vec<MapMarker>);
    fn camera_changed(&self, map: String, camera: MapCamera, fit_markers: bool);
    fn selection_changed(&self, map: String, id: Option<String>);
    fn user_location_changed(&self, map: String, show: bool);
}
// From the views: maps_selected(map, id), maps_camera_moved(map, camera).
```

Rust keeps each map's state (markers, camera, selection, the dot), so a view that appears later,
or again after a rotation, gets the current state from the adapter's per-name store. The handlers
live in Rust too, keyed by name, replaced on the next `on_select` for that name.

## Platform implementations

**iOS: MapKit for SwiftUI** (`TwinMap`, a SwiftUI `View`, `ios-views = ["TwinMap"]` with G4)
- `Map(position: $position, selection: $selection) { ForEach(markers) { Marker(title,
  coordinate:).tag(id) }; if showUser { UserAnnotation() } }` (iOS 17's API).
- `MapCameraPosition.region(MKCoordinateRegion(center:latitudinalMeters:longitudinalMeters:))`
  from `across_m`; `onMapCameraChange(frequency: .onEnd)` → `maps_camera_moved`.
- Selection: `selection` is bound to the store; changes the user makes → `maps_selected`.
- An `@Observable` store per map name, held by the adapter, which the view reads. The view's
  `accessibilityLabel` is the Native's `label`.
- No key and no entitlement. The user's dot needs location permission. The dot shows only if
  ferrotwin-location has it, and MapKit's own permission prompt mustn't trigger, so don't use
  `MapUserLocationButton` without the permission.

**Android: Google Maps for Compose** (`TwinMap`, a `@Composable`, `android-views` with G4;
`android-compose = true`; `com.google.maps.android:maps-compose` and
`com.google.android.gms:play-services-maps`, pinned)
- `GoogleMap(cameraPositionState = …, properties = MapProperties(isMyLocationEnabled = …),
  onMapClick = { select(null) }) { markers.forEach { Marker(state = MarkerState(position),
  title, snippet, onClick = { maps_selected(…); false }) } }`.
- Zoom from `across_m`: `zoom = log2(156543.03392 * cos(lat) * widthPx / across_m)`, the Web
  Mercator metres-per-pixel at zoom 0, with the view's measured size. Test it against MapKit's
  span on the same place: the acceptance criteria compare them.
- `cameraPositionState.isMoving` turning false after a gesture → `maps_camera_moved`.
- The API key: `<meta-data android:name="com.google.android.geo.API_KEY"
  android:value="${ferrotwinMapsKey}" />` in this crate's manifest, from ferrotwin.toml
  `[maps] android-api-key` (`android-placeholders`, required). The CLI should warn when it's empty,
  as `pins.rs` warns about expiry.
- No Play services → the view shows the map's own error UI. `ferrotwin_maps::available()` could
  report it; add it if an app needs it.
- `isMyLocationEnabled` needs the location permission granted (it throws `SecurityException`
  otherwise). The adapter checks first and treats the dot as off without it.

## Permissions, manifest, entitlements, store review

- Android: the API key meta-data; `INTERNET` (Play services' manifest). No location permission
  from this crate. ferrotwin-location brings it, and the dot is only shown with it.
- iOS: none.
- The Google key is in the APK. That's normal: restrict it in the Cloud console to the package
  and SHA-1s (including Play App Signing's), and to the Maps SDK for Android.
- Google Maps Platform's terms (attribution stays visible; no caching tiles). MapKit's attribution
  is drawn by the view.

## Threading and lifecycle

- Rust calls (`set_markers`, `show`…) update the adapter's store on the main thread (post); the
  views recompose or re-render from it.
- Gesture callbacks come on the main thread → Rust → handler through `on_main`.
- Rotation (Android): the composable is recreated; state comes from the store, so the camera stays.
- Process death: the store is gone; the screen's `on_enter` sets markers and camera again, which
  is why the docs say to set them there.
- Memory: a map view is heavy. One per screen is the expected use. Several on one screen work but
  aren't tuned.

## What differs between platforms, and how the API shows it

| | iOS | Android | API |
|---|---|---|---|
| Map data and style | Apple Maps | Google Maps | not hidden: that's the choice above |
| Zoom | span in metres | zoom level | `across_m`, converted |
| Pins | MapKit `Marker` balloons | Google's pins | the platform's look, same data |
| Needs | nothing | API key, Play services | `[maps] android-api-key` required |

## Test plan

- **Unit tests** (fake `MapsPlatform`): per-name state, so two maps don't mix; setting markers
  before any view sends them to the platform once; `on_select` handlers per name, on the UI thread;
  `fit_markers` sends the flag; the `across_m` ↔ zoom conversion as a pure function with known
  values (it lives in Rust, so both adapters can call it).
- **Example screen**: a map with five fixed places, buttons "Fit", "Go to place 3", "Clear
  selection", Toggle "Show me", and a status line with the selected id and the last camera
  (`id: map-status`).
- **Maestro flow** `maps.yaml`: assert the map's label is in the accessibility tree; tap a marker
  by its title (both platforms expose marker titles to accessibility; check that Maestro sees
  Google Maps' markers, which are drawn in a GL surface); assert `map-status` shows its id; tap
  "Go to place 3" and assert the camera line; rotate on Android and assert the selection held.
- **Without a Google key** the Android map draws no tiles, but markers and taps still work as far
  as we know. That's enough for CI-style checks; check it, and use a restricted test key on the
  emulator if not. The emulator needs a Google Play or Google APIs system image.
- **Real device**: not needed.

## Acceptance criteria

- [x] The owner's choice of SDK recorded in docs/decisions.md (K2).
- [x] G4 built (#29), with CLI tests.
- [x] The CLI finds `TwinMap` in the capability, imports it in the
      generated Kotlin, and apps without it are unchanged.
- [ ] Markers, camera moves, fit, selection both ways, and the camera callback work on both.
- [ ] The same `MapCamera` shows about the same area on both: the example's place 3 at
      `across_m: 2000` (compare screenshots; within a zoom step).
- [ ] The user's dot shows only with location permission; no prompt from this crate.
- [ ] A missing `android-api-key` is a build error naming the key.
- [ ] Unit tests, example, flow, reference page (key setup, attribution), CHANGELOG per the
      definition of done.
