//! A map in a screen: `Native("TwinMap", map: "nearby", height: 320, label: "Places near you")`,
//! MapKit on iOS and Google Maps on Android. The app sets its places as pins, moves the camera and
//! hears which pin was tapped, through these functions, keyed by the map's name.
//!
//! ```ignore
//! fn on_enter(&mut self) {
//!     ferrotwin_maps::on_select("nearby", |id| {
//!         NearbyModel::shared().update(|s| s.selected = id);
//!     });
//!     ferrotwin_maps::set_markers("nearby", self.places.iter().map(Place::marker).collect());
//!     ferrotwin_maps::fit_markers("nearby");
//! }
//! ```
//!
//! Each map's pins, camera and selection are kept here, by name, so any of these may be called
//! before the view shows (or while it doesn't), and a view that's made again, for a rotation or
//! a screen gone back to, looks as it did. A process death ends all of it: the screen sets it again.
//!
//! A map that was never given a camera fits its pins, once there are any.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};

mod world;

uniffi::setup_scaffolding!();

/// A place on the map, as the platform's own pin.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct MapMarker {
    /// The app's id for it: what [`on_select`] and [`select`] name. One pin for an id.
    pub id: String,
    pub latitude: f64,
    pub longitude: f64,
    /// Beside the pin, or over it once it's selected; and what a screen reader says.
    pub title: String,
    /// A second line, shown when it's selected.
    pub subtitle: Option<String>,
}

/// Where the map looks: its centre, and how much ground fits across the view's shorter side, in
/// metres. One value shows about the same area on both platforms (a street 500, a town 5,000, a
/// country 1,000,000). North is up; which way the user turns the map isn't reported or kept.
#[derive(uniffi::Record, Clone, Copy, Debug, PartialEq)]
pub struct MapCamera {
    pub latitude: f64,
    pub longitude: f64,
    pub across_m: f64,
}

type OnSelect = Arc<dyn Fn(Option<String>) + Send + Sync>;
type OnCameraMoved = Arc<dyn Fn(MapCamera) + Send + Sync>;

/// What the camera shows.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    /// The pins there were, in a view of any size: a phone that's turned fits them again.
    Fitted(world::Bounds),
    Camera(MapCamera),
}

struct Map {
    markers: Vec<MapMarker>,
    selected: Option<String>,
    user_location: bool,
    target: Option<Target>,
    /// For pins, to fit them. A map nobody has moved starts that way.
    waiting: bool,
    /// The app's last move ([`next_move`]): a view that has shown this one has nothing to do.
    move_id: u64,
    on_select: Option<OnSelect>,
    on_camera_moved: Option<OnCameraMoved>,
}

impl Default for Map {
    fn default() -> Self {
        Map { markers: Vec::new(), selected: None, user_location: false, target: None, waiting: true, move_id: 0, on_select: None, on_camera_moved: None }
    }
}

impl Map {
    /// Moves to the pins, or waits for some; whether there are any.
    fn fit(&mut self) -> bool {
        let bounds = world::bounds(self.markers.iter().map(|marker| (marker.latitude, marker.longitude)));
        self.waiting = bounds.is_none();
        if let Some(bounds) = bounds {
            self.target = Some(Target::Fitted(bounds));
            self.move_id = next_move();
        }
        bounds.is_some()
    }

    fn look(&mut self, camera: MapCamera) {
        self.target = Some(Target::Camera(camera));
        self.waiting = false;
    }
}

static MAPS: Mutex<Option<HashMap<String, Map>>> = Mutex::new(None);
static MOVES: AtomicU64 = AtomicU64::new(1);
static PLATFORM: RwLock<Option<Arc<dyn MapsPlatform>>> = RwLock::new(None);

fn with<R>(map: &str, f: impl FnOnce(&mut Map) -> R) -> R {
    let mut maps = MAPS.lock().unwrap_or_else(PoisonError::into_inner);
    f(maps.get_or_insert_default().entry(map.to_owned()).or_default())
}

/// A number no move of any map has had, one that was released included.
fn next_move() -> u64 {
    MOVES.fetch_add(1, Ordering::Relaxed)
}

/// Tells the views of `map`, if it changed.
fn changed(map: &str, changed: bool) {
    let platform = PLATFORM.read().unwrap_or_else(PoisonError::into_inner).clone();
    if changed && let Some(platform) = platform {
        platform.changed(map.to_owned());
    }
}

/// The map's pins, in place of those it had. A selected pin stays selected if its id is among them;
/// if not, nothing is selected (which [`on_select`] isn't told: the app did it). The camera stays,
/// unless it's waiting for pins to fit ([`fit_markers`]).
///
/// Left out, and logged: a pin with an id an earlier one has, and one that isn't on Earth
/// (a latitude beyond ±90, a longitude beyond ±180, or not a number).
pub fn set_markers(map: &str, markers: Vec<MapMarker>) {
    let mut ids = HashSet::new();
    let mut kept = Vec::with_capacity(markers.len());
    for marker in markers {
        if !world::on_earth(marker.latitude, marker.longitude) {
            log::warn!("ferrotwin-maps: {map}: {:?} is at {}, {}, which isn't a place: left out", marker.id, marker.latitude, marker.longitude);
        } else if !ids.insert(marker.id.clone()) {
            log::warn!("ferrotwin-maps: {map}: a second marker with the id {:?}: left out", marker.id);
        } else {
            kept.push(marker);
        }
    }
    let new = with(map, |m| {
        if m.markers == kept {
            return false;
        }
        m.markers = kept;
        if m.selected.as_ref().is_some_and(|id| !ids.contains(id)) {
            m.selected = None;
        }
        // Pins to fit at last.
        if m.waiting {
            m.fit();
        }
        true
    });
    changed(map, new);
}

/// Moves the map to `camera`: animated on screen, or where the map opens if it isn't yet.
/// Nothing, and logged, for a place that isn't on Earth or an `across_m` that isn't above 0.
/// [`on_camera_moved`] isn't told: it's for the user's moves.
pub fn show(map: &str, camera: MapCamera) {
    if !world::on_earth(camera.latitude, camera.longitude) || !camera.across_m.is_finite() || camera.across_m <= 0.0 {
        return log::warn!("ferrotwin-maps: {map}: can't show {camera:?}");
    }
    with(map, |m| {
        m.look(camera);
        m.move_id = next_move();
    });
    changed(map, true);
}

/// Moves the map so every pin is in it, with a margin; one pin alone gets about a kilometre
/// around it. With no pins it stays where it is and waits for the next [`set_markers`] that has some, unless the user
/// moves the map or the app calls [`show`] first. A view of another size (the phone turned) fits the
/// same pins, until the map is moved.
pub fn fit_markers(map: &str) {
    let ready = with(map, Map::fit);
    changed(map, ready);
}

/// Selects the pin with this id, which shows its title and subtitle, or none. The camera stays.
/// Nothing, and logged, for an id that isn't among the map's pins: set them first. [`on_select`]
/// isn't told: it's for the user's taps.
pub fn select(map: &str, id: Option<&str>) {
    let new = with(map, |m| {
        if id.is_some_and(|id| !m.markers.iter().any(|marker| marker.id == id)) {
            return None;
        }
        let new = m.selected.as_deref() != id;
        m.selected = id.map(str::to_owned);
        Some(new)
    });
    match new {
        Some(new) => changed(map, new),
        None => log::warn!("ferrotwin-maps: {map}: no marker {id:?} to select"),
    }
}

/// Shows where the user is, as the platform's dot, from now on or not. Nothing asks for the
/// permission here: without it there's no dot, and there is one once the app has it
/// (`ferrotwin_location::request_permission`).
pub fn show_user_location(map: &str, show: bool) {
    let new = with(map, |m| std::mem::replace(&mut m.user_location, show) != show);
    changed(map, new);
}

/// The user tapped a pin (its id), or tapped away from the selected one (None), on the UI thread,
/// outside any action. A tap on the pin that's selected already says nothing: an app that opens a
/// screen for it calls [`select`]`(map, None)` then. Replaces an earlier handler for this map.
pub fn on_select(map: &str, handler: impl Fn(Option<String>) + Send + Sync + 'static) {
    // The old one is dropped here, not in there: what it owns may call back.
    let old = with(map, |m| m.on_select.replace(Arc::new(handler)));
    drop(old);
}

/// Where the map looks after the user moved it, once it has come to rest, on the UI thread, outside
/// any action. Android's own moves for a tap count (it centres a tapped pin). Replaces an earlier
/// handler for this map.
pub fn on_camera_moved(map: &str, handler: impl Fn(MapCamera) + Send + Sync + 'static) {
    // The old one is dropped here, not in there: what it owns may call back.
    let old = with(map, |m| m.on_camera_moved.replace(Arc::new(handler)));
    drop(old);
}

/// Forgets this map: its pins, camera, selection and handlers. For an app that has a map for each of
/// many things, by a name of its own (`"place-42"`), when it's done with one; the few names of an
/// ordinary app can stay.
pub fn release(map: &str) {
    let old = MAPS.lock().unwrap_or_else(PoisonError::into_inner).as_mut().and_then(|maps| maps.remove(map));
    changed(map, old.is_some());
}

/// The native side: ferrotwin-maps' Kotlin and Swift implement it, and install it at startup.
#[uniffi::export(with_foreign)]
pub trait MapsPlatform: Send + Sync {
    /// What `map` shows has changed: its views read [`maps_state`] again, on the main thread.
    fn changed(&self, map: String);
}

/// Called by the native adapter at startup, and by tests with a fake.
#[uniffi::export]
pub fn install_maps_platform(platform: Arc<dyn MapsPlatform>) {
    *PLATFORM.write().unwrap_or_else(PoisonError::into_inner) = Some(platform);
}

/// What a view of a map shows, for the native adapter, and for an app's tests.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct MapsState {
    pub markers: Vec<MapMarker>,
    pub selected: Option<String>,
    pub user_location: bool,
    /// Another one than the view showed: it moves to [`maps_frame`].
    pub move_id: u64,
}

#[uniffi::export]
pub fn maps_state(map: String) -> MapsState {
    with(&map, |m| MapsState { markers: m.markers.clone(), selected: m.selected.clone(), user_location: m.user_location, move_id: m.move_id })
}

/// A camera as the platforms' maps take one. Both draw the world as a square (Web Mercator).
#[derive(uniffi::Record, Clone, Copy, Debug, PartialEq)]
pub struct MapsFrame {
    pub latitude: f64,
    pub longitude: f64,
    /// How much of the world's width the view's shorter side shows: 1 is all of it.
    pub world: f64,
}

/// The camera for a view this size (in points or dp, or any unit), or None while there's nothing
/// to show: no camera yet, and no pins to fit.
#[uniffi::export]
pub fn maps_frame(map: String, width: f64, height: f64) -> Option<MapsFrame> {
    if !(width > 0.0 && height > 0.0 && width.is_finite() && height.is_finite()) {
        return None;
    }
    let camera = match with(&map, |m| m.target)? {
        Target::Fitted(bounds) => world::fit(bounds, width, height),
        Target::Camera(camera) => camera,
    };
    Some(world::frame(camera))
}

/// The native adapter, when the user selected a pin, or none.
#[uniffi::export]
pub fn maps_selected(map: String, id: Option<String>) {
    let handler = with(&map, |m| {
        let known = id.as_ref().is_none_or(|id| m.markers.iter().any(|marker| marker.id == *id));
        if !known || m.selected == id {
            return None;
        }
        m.selected.clone_from(&id);
        m.on_select.clone()
    });
    if let Some(handler) = handler {
        ferrotwin::task::on_main(move || handler(id));
    }
}

/// The native adapter, when the user moved the map and it came to rest. `move_id` is the app's
/// last move the view had shown: if there has been another, the map is on its way there, and this
/// is no longer where it looks.
#[uniffi::export]
pub fn maps_camera_moved(map: String, frame: MapsFrame, move_id: u64) {
    let Some(camera) = world::camera(frame) else {
        return log::warn!("ferrotwin-maps: {map}: moved to {frame:?}, which isn't a place");
    };
    let handler = with(&map, |m| {
        if m.move_id != move_id {
            return None;
        }
        m.look(camera);
        m.on_camera_moved.clone()
    });
    if let Some(handler) = handler {
        ferrotwin::task::on_main(move || handler(camera));
    }
}

#[cfg(test)]
mod tests;
