use super::*;

/// The platform and the maps are global: one test at a time.
static SERIAL: Mutex<()> = Mutex::new(());

/// The maps that changed, in order.
#[derive(Default)]
struct Phone(Mutex<Vec<String>>);

impl MapsPlatform for Phone {
    fn changed(&self, map: String) {
        // As the adapters do when they're on the main thread already: no lock is held here.
        maps_state(map.clone());
        self.0.lock().unwrap().push(map);
    }
}

impl Phone {
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

fn phone() -> Arc<Phone> {
    MAPS.lock().unwrap_or_else(PoisonError::into_inner).take();
    let phone = Arc::new(Phone::default());
    install_maps_platform(phone.clone());
    phone
}

fn marker(id: &str, latitude: f64, longitude: f64) -> MapMarker {
    MapMarker { id: id.into(), latitude, longitude, title: format!("Place {id}"), subtitle: None }
}

fn state(map: &str) -> MapsState {
    maps_state(map.into())
}

fn frame(map: &str) -> Option<MapsFrame> {
    maps_frame(map.into(), 360.0, 320.0)
}

fn heard<T: Send + 'static>() -> (Arc<Mutex<Vec<T>>>, impl Fn(T) + Send + Sync + 'static) {
    let heard: Arc<Mutex<Vec<T>>> = Arc::new(Mutex::new(Vec::new()));
    let hear = heard.clone();
    (heard, move |t| hear.lock().unwrap().push(t))
}

const LONDON: MapCamera = MapCamera { latitude: 51.5, longitude: -0.12, across_m: 2_000.0 };

#[test]
fn each_map_has_its_own() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let phone = phone();
    set_markers("a", vec![marker("1", 1.0, 1.0)]);
    set_markers("b", vec![marker("2", 2.0, 2.0)]);
    select("b", Some("2"));
    show_user_location("b", true);
    show("a", LONDON);
    assert_eq!(phone.take(), ["a", "b", "b", "b", "a"]);
    assert_eq!((state("a").markers, state("a").selected, state("a").user_location), (vec![marker("1", 1.0, 1.0)], None, false));
    assert_eq!((state("b").markers, state("b").selected, state("b").user_location), (vec![marker("2", 2.0, 2.0)], Some("2".into()), true));
    // What's so already isn't news.
    set_markers("b", vec![marker("2", 2.0, 2.0)]);
    select("b", Some("2"));
    show_user_location("b", true);
    assert!(phone.take().is_empty());
}

#[test]
fn a_marker_twice_or_off_the_earth_is_left_out() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    phone();
    set_markers("m", vec![marker("1", 1.0, 1.0), marker("1", 2.0, 2.0), marker("2", 91.0, 0.0), marker("3", 0.0, f64::NAN), marker("4", -90.0, 180.0)]);
    assert_eq!(state("m").markers, [marker("1", 1.0, 1.0), marker("4", -90.0, 180.0)]);
    // The id of one left out can't be selected.
    select("m", Some("2"));
    assert_eq!(state("m").selected, None);
}

#[test]
fn the_selection_goes_with_its_marker() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    phone();
    let (heard, hear) = heard();
    on_select("m", hear);
    set_markers("m", vec![marker("1", 1.0, 1.0), marker("2", 2.0, 2.0)]);
    select("m", Some("1"));
    set_markers("m", vec![marker("1", 1.5, 1.0)]);
    assert_eq!(state("m").selected.as_deref(), Some("1"), "moved, still selected");
    set_markers("m", vec![marker("2", 2.0, 2.0)]);
    assert_eq!(state("m").selected, None);
    ferrotwin::task::settle();
    assert!(heard.lock().unwrap().is_empty(), "the app did all that itself");
}

#[test]
fn a_tap_is_heard_on_the_ui_thread_by_the_last_handler() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    phone();
    let (before, hear) = heard();
    on_select("m", hear);
    let (heard, hear) = heard();
    on_select("m", hear);
    set_markers("m", vec![marker("1", 1.0, 1.0)]);
    maps_selected("m".into(), Some("1".into()));
    assert!(heard.lock().unwrap().is_empty(), "it waits for the UI thread");
    // Again, a pin that has gone, and a map nobody listens to: nothing to say.
    maps_selected("m".into(), Some("1".into()));
    maps_selected("m".into(), Some("gone".into()));
    maps_selected("other".into(), None);
    ferrotwin::task::settle();
    assert_eq!(*heard.lock().unwrap(), [Some("1".to_owned())]);
    assert_eq!(state("m").selected.as_deref(), Some("1"));
    maps_selected("m".into(), None);
    ferrotwin::task::settle();
    assert_eq!(*heard.lock().unwrap(), [Some("1".to_owned()), None]);
    assert!(before.lock().unwrap().is_empty());
}

#[test]
fn a_map_opens_on_its_markers() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let phone = phone();
    assert_eq!(frame("m"), None, "nothing to show yet");
    let before = state("m").move_id;
    set_markers("m", vec![]);
    assert!(phone.take().is_empty());
    set_markers("m", vec![marker("1", 10.0, 20.0)]);
    assert_ne!(state("m").move_id, before);
    let fitted = frame("m").unwrap();
    assert!((fitted.latitude - 10.0).abs() < 1e-9 && (fitted.longitude - 20.0).abs() < 1e-9, "{fitted:?}");

    // Fitted once: more pins don't move it.
    let shown = state("m").move_id;
    set_markers("m", vec![marker("1", 10.0, 20.0), marker("2", -40.0, 100.0)]);
    assert_eq!((state("m").move_id, frame("m")), (shown, Some(fitted)));
    // Until the app asks.
    fit_markers("m");
    assert_ne!(state("m").move_id, shown);
    assert_ne!(frame("m"), Some(fitted));
}

#[test]
fn a_fit_waits_for_markers_unless_something_else_moves_the_map() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let phone = phone();
    show("m", LONDON);
    let london = frame("m").unwrap();
    phone.take();
    fit_markers("m");
    assert!(phone.take().is_empty(), "no pins: nothing to do yet");
    assert_eq!(frame("m"), Some(london), "where it was, for a view made again too");
    set_markers("m", vec![marker("1", 10.0, 20.0)]);
    assert!((frame("m").unwrap().latitude - 10.0).abs() < 1e-9);

    for user in [false, true] {
        set_markers("m", vec![]);
        fit_markers("m");
        if user { maps_camera_moved("m".into(), london, state("m").move_id) } else { show("m", LONDON) }
        let moves = state("m").move_id;
        set_markers("m", vec![marker("1", 10.0, 20.0)]);
        assert_eq!(state("m").move_id, moves, "by the user: {user}");
        assert!((frame("m").unwrap().latitude - 51.5).abs() < 1e-9);
    }
    fit_markers("m");
    for (width, height) in [(0.0, 320.0), (f64::INFINITY, 320.0), (320.0, f64::NAN)] {
        assert_eq!(maps_frame("m".into(), width, height), None, "{width} by {height} is no size");
    }
    assert!((frame("m").unwrap().latitude - 10.0).abs() < 1e-9);
}

#[test]
fn a_users_move_is_kept_and_heard_unless_the_app_moved_it_since() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let phone = phone();
    let (heard, hear) = heard();
    on_camera_moved("m", hear);
    show("m", LONDON);
    let shown = state("m").move_id;
    phone.take();

    let paris = MapsFrame { latitude: 48.85, longitude: 2.35, world: 0.001 };
    maps_camera_moved("m".into(), paris, shown);
    assert!(heard.lock().unwrap().is_empty(), "it waits for the UI thread");
    ferrotwin::task::settle();
    let cameras = std::mem::take(&mut *heard.lock().unwrap());
    assert_eq!(cameras.len(), 1);
    assert_eq!((cameras[0].latitude, cameras[0].longitude), (48.85, 2.35));
    assert!((cameras[0].across_m - 26_370.0).abs() < 10.0, "{cameras:?}");
    // A view made again opens there; the one showing has nothing to do.
    let kept = frame("m").unwrap();
    assert!((kept.world - paris.world).abs() < 1e-12 && kept.latitude == paris.latitude, "{kept:?}");
    assert_eq!(state("m").move_id, shown);
    assert!(phone.take().is_empty());

    // The app moves it before the view says where the user left it.
    show("m", LONDON);
    maps_camera_moved("m".into(), paris, shown);
    maps_camera_moved("m".into(), MapsFrame { world: f64::NAN, ..paris }, state("m").move_id);
    ferrotwin::task::settle();
    assert!(heard.lock().unwrap().is_empty());
    assert_eq!(frame("m").unwrap().latitude, 51.5);
}

#[test]
fn a_camera_that_is_no_place_changes_nothing() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let phone = phone();
    for bad in [
        MapCamera { latitude: 91.0, ..LONDON },
        MapCamera { longitude: f64::NAN, ..LONDON },
        MapCamera { across_m: 0.0, ..LONDON },
        MapCamera { across_m: -5.0, ..LONDON },
        MapCamera { across_m: f64::INFINITY, ..LONDON },
    ] {
        show("m", bad);
    }
    assert!(phone.take().is_empty());
    assert_eq!(frame("m"), None);
}

/// A host test without a fake: the maps keep what they're told, and nothing breaks.
#[test]
fn no_platform_is_no_view() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    phone();
    PLATFORM.write().unwrap_or_else(PoisonError::into_inner).take();
    set_markers("m", vec![marker("1", 1.0, 1.0)]);
    select("m", Some("1"));
    show("m", LONDON);
    assert_eq!(state("m").selected.as_deref(), Some("1"));
}

/// Pins side by side fill a wide view; the phone turned, they fit again, until somebody moves the map.
#[test]
fn a_turned_phone_fits_the_same_markers() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    phone();
    set_markers("m", vec![marker("1", 0.0, 0.0), marker("2", 0.0, 7.0)]);
    let (wide, tall) = (|| maps_frame("m".into(), 800.0, 320.0).unwrap(), || maps_frame("m".into(), 360.0, 320.0).unwrap());
    // The width in degrees, from the share its shorter side (the height) shows.
    assert!((wide().world * 800.0 / 320.0 * 360.0 - 10.0).abs() < 1e-6, "{:?}", wide());
    assert!((tall().world * 360.0 / 320.0 * 360.0 - 10.0).abs() < 1e-6, "{:?}", tall());
    maps_camera_moved("m".into(), MapsFrame { latitude: 5.0, ..wide() }, state("m").move_id);
    assert_eq!(wide(), tall());
}

#[test]
fn a_released_map_starts_again() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let phone = phone();
    let (heard, hear) = heard();
    on_select("m", hear);
    set_markers("m", vec![marker("1", 10.0, 20.0)]);
    let shown = state("m").move_id;
    phone.take();
    release("m");
    assert_eq!(phone.take(), ["m"]);
    assert_eq!((state("m").markers, frame("m")), (vec![], None));
    // A view that's still there knows the next move is another one.
    set_markers("m", vec![marker("1", 10.0, 20.0)]);
    assert_ne!(state("m").move_id, shown);
    maps_selected("m".into(), Some("1".into()));
    ferrotwin::task::settle();
    assert!(heard.lock().unwrap().is_empty());
}

/// What a replaced handler owned is dropped with no lock held: it may call back.
#[test]
fn a_replaced_handler_may_call_as_it_goes() {
    struct Goes;
    impl Drop for Goes {
        fn drop(&mut self) {
            show_user_location("m", true);
        }
    }
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    phone();
    let goes = Goes;
    on_select("m", move |_| {
        let _ = &goes;
    });
    on_select("m", |_| {});
    assert!(state("m").user_location);
}
