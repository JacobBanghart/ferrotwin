//! The capabilities screen with fakes standing in for the native adapters: what the app asks the
//! phone to do, and what the screen shows with each answer.

use std::sync::{Arc, Mutex, PoisonError};

use capabilities::{CapabilitiesModel, LockModel, Push, PushModel, ShopModel, SignInModel};
use ferrotwin_auth::{AuthError, AuthPlatform};
use ferrotwin_auth_apple::{AppleCredential, AppleError, ApplePlatform, AppleState};
use ferrotwin_auth_google::{GoogleFailure, GooglePlatform, GoogleRequest};
use ferrotwin_background::{BackgroundError, BackgroundJob, BackgroundOutcome, BackgroundPlatform};
use ferrotwin_biometrics::{BiometricAvailability, BiometricError, BiometricKind, BiometricRequest, BiometricsPlatform};
use ferrotwin_contacts::{ContactsPlatform, Pick};
use ferrotwin_haptics::{Haptic, HapticsPlatform};
use ferrotwin_http::{HttpAnswer, HttpPlatform, Request, Response};
use ferrotwin_location::{LocationFix, LocationPermission, LocationPlatform, LocationRequest, LocationWatch};
use ferrotwin_photos::{Photo, PhotosPlatform, Source};
use ferrotwin_posthog::{Config, PostHogPlatform};
use ferrotwin_push::{PushMessage, PushPlatform, PushService, PushToken};
use ferrotwin_share::{ShareItem, ShareOutcome, SharePlatform};
use ferrotwin_secure::{SecureAccess, SecureError, SecurePlatform, SecureRead};
use ferrotwin_store::{StoreError, StorePlatform, StoreProduct, StoreProductKind, StoreProductQuery, StorePurchase};
use ferrotwin_web::{WebClosed, WebContent, WebEvent, WebPlatform, WebSettings};

/// A phone whose pickers stay up until the test answers, as a person choosing does.
#[derive(Default)]
struct Phone {
    contact_pickers: Mutex<u32>,
    photo_pickers: Mutex<Vec<Source>>,
    photo_options: Mutex<Vec<ferrotwin_photos::PickOptions>>,
    haptics: Mutex<Vec<Haptic>>,
    analytics: Mutex<Vec<String>>,
    /// Each sheet shown: its id and what it shares.
    sheets: Mutex<Vec<(u64, ShareItem)>>,
    /// The phone's secure store.
    secrets: Mutex<std::collections::HashMap<String, Vec<u8>>>,
    /// What the user allowed, the prompts shown, and the location requests and watches.
    location: Mutex<Option<LocationPermission>>,
    location_prompts: Mutex<u32>,
    location_current: Mutex<Vec<u64>>,
    location_watches: Mutex<Vec<u64>>,
    location_stopped: Mutex<Vec<u64>>,
    /// Each in-app browser shown: its id and its URL.
    browsers: Mutex<Vec<(u64, String)>>,
    /// What the web view was told, in order.
    web_views: Mutex<Vec<String>>,
    /// The jobs scheduled, the names cancelled, and each run's end.
    jobs: Mutex<Vec<BackgroundJob>>,
    cancelled: Mutex<Vec<String>>,
    finished: Mutex<Vec<(u64, BackgroundOutcome)>>,
    /// What the store was asked, in order: each question's id, and its words.
    store: Mutex<Vec<(u64, String)>>,
    /// What push was told, in order.
    push: Mutex<Vec<String>>,
    /// Each biometric prompt shown.
    unlocks: Mutex<Vec<(u64, BiometricRequest)>>,
    /// Each sign-in browser shown: its id, its URL, and whether it's without cookies.
    sign_ins: Mutex<Vec<(u64, String, bool)>>,
    /// Each sheet of Google accounts shown.
    google_sheets: Mutex<Vec<u64>>,
    apple_sheets: Mutex<Vec<u64>>,
    apple_states: Mutex<Vec<(u64, String)>>,
    /// Each form the token endpoint got.
    token_requests: Mutex<Vec<String>>,
}

impl AuthPlatform for Phone {
    fn browse(&self, id: u64, url: String, callback_scheme: String, ephemeral: bool) {
        assert_eq!(callback_scheme, "dev.ferrotwin.capabilities");
        self.sign_ins.lock().unwrap().push((id, url, ephemeral));
    }
}

impl ApplePlatform for Phone {
    fn sign_in(&self, id: u64, email: bool, full_name: bool, hashed_nonce: Option<String>) {
        assert!(email && full_name && hashed_nonce.is_none());
        self.apple_sheets.lock().unwrap().push(id);
    }
    fn state(&self, id: u64, user: String) {
        self.apple_states.lock().unwrap().push((id, user));
    }
}

impl GooglePlatform for Phone {
    fn sign_in(&self, id: u64, request: GoogleRequest) {
        assert!(request.server_client_id.ends_with(".apps.googleusercontent.com") && request.nonce.is_none());
        self.google_sheets.lock().unwrap().push(id);
    }
    fn sign_out(&self) {
        self.google_sheets.lock().unwrap().clear();
    }
}

/// The sign-in's server.
impl HttpPlatform for Phone {
    fn send(&self, request: Request, answer: Arc<HttpAnswer>) {
        let issuer = capabilities::ISSUER;
        let body = if request.url == format!("{issuer}/.well-known/openid-configuration") {
            format!(r#"{{"issuer":"{issuer}","authorization_endpoint":"{issuer}/authorize","token_endpoint":"{issuer}/token"}}"#)
        } else {
            assert_eq!(request.url, format!("{issuer}/token"));
            let mut requests = self.token_requests.lock().unwrap();
            requests.push(String::from_utf8(request.body).unwrap());
            format!(r#"{{"access_token":"a","token_type":"Bearer","expires_in":3600,"id_token":"i","refresh_token":"refresh-{}"}}"#, requests.len())
        };
        answer.respond(Response { status: 200, headers: vec![], body: body.into_bytes() });
    }
}

impl BiometricsPlatform for Phone {
    fn availability(&self, allow_device_credential: bool) -> BiometricAvailability {
        if allow_device_credential { BiometricAvailability::Ready } else { BiometricAvailability::NotEnrolled }
    }
    fn kind(&self) -> Option<BiometricKind> {
        Some(BiometricKind::Fingerprint)
    }
    fn authenticate(&self, id: u64, request: BiometricRequest) {
        self.unlocks.lock().unwrap().push((id, request));
    }
}

impl PushPlatform for Phone {
    fn register_device(&self) {
        self.push.lock().unwrap().push("register".into());
    }
    fn unregister_device(&self) {
        self.push.lock().unwrap().push("unregister".into());
    }
    fn finished(&self, wake_id: u64, new_data: bool) {
        self.push.lock().unwrap().push(format!("finished {wake_id} {new_data}"));
    }
}

impl WebPlatform for Phone {
    fn browse(&self, id: u64, url: String) {
        self.browsers.lock().unwrap().push((id, url));
    }
    fn configure(&self, web: String, settings: WebSettings) {
        self.web_views.lock().unwrap().push(format!("{web}: bridge {}", settings.bridge_origins.join(" ")));
    }
    fn load(&self, web: String, content: WebContent) {
        let what = match content {
            WebContent::Url { url } => url,
            WebContent::Html { base_url, .. } => format!("html at {base_url}"),
        };
        self.web_views.lock().unwrap().push(format!("{web}: load {what}"));
    }
    fn reload(&self, web: String) {
        self.web_views.lock().unwrap().push(format!("{web}: reload"));
    }
    fn go_back(&self, _: String) -> bool {
        false
    }
    fn post_message(&self, web: String, message: String) {
        self.web_views.lock().unwrap().push(format!("{web}: post {message}"));
    }
    fn release(&self, web: String) {
        self.web_views.lock().unwrap().push(format!("{web}: release"));
    }
}

impl BackgroundPlatform for Phone {
    fn submit(&self, job: BackgroundJob) -> Option<BackgroundError> {
        self.jobs.lock().unwrap().push(job);
        None
    }
    fn cancel(&self, name: String) {
        self.cancelled.lock().unwrap().push(name);
    }
    fn finished(&self, run_id: u64, outcome: BackgroundOutcome) {
        self.finished.lock().unwrap().push((run_id, outcome));
    }
}

impl ContactsPlatform for Phone {
    fn pick(&self) {
        *self.contact_pickers.lock().unwrap() += 1;
    }
    fn pick_phone(&self) {
        unreachable!("this example picks contacts")
    }
    fn permission(&self) -> ferrotwin_contacts::ContactsPermission {
        ferrotwin_contacts::ContactsPermission::Granted
    }
    fn request_permission(&self) {}
    fn find(&self, id: u64, _name: String) {
        ferrotwin_contacts::contacts_found(id, Vec::new(), None);
    }
}

impl PhotosPlatform for Phone {
    fn pick(&self, source: Source, options: ferrotwin_photos::PickOptions) {
        self.photo_pickers.lock().unwrap().push(source);
        self.photo_options.lock().unwrap().push(options);
    }
}

impl HapticsPlatform for Phone {
    fn play(&self, haptic: Haptic) {
        self.haptics.lock().unwrap().push(haptic);
    }
}

impl PostHogPlatform for Phone {
    fn setup(&self, config: Config) {
        self.analytics.lock().unwrap().push(format!("setup {}", config.key));
    }
    fn capture(&self, event: String, _: String) {
        self.analytics.lock().unwrap().push(event);
    }
    fn screen(&self, name: String, _: String) {
        self.analytics.lock().unwrap().push(name);
    }
    fn identify(&self, id: String) {
        self.analytics.lock().unwrap().push(id);
    }
    fn flush(&self) {
        self.analytics.lock().unwrap().push("flush".into());
    }
    fn reset(&self) {
        self.analytics.lock().unwrap().push("reset".into());
    }
}

impl SharePlatform for Phone {
    fn show_share_sheet(&self, id: u64, item: ShareItem) {
        self.sheets.lock().unwrap().push((id, item));
    }
    fn cache_dir(&self) -> String {
        std::env::temp_dir().join("capabilities-model-cache").to_string_lossy().into_owned()
    }
}

impl SecurePlatform for Phone {
    fn store(&self, key: String, value: Vec<u8>, _: SecureAccess) -> Option<SecureError> {
        self.secrets.lock().unwrap().insert(key, value);
        None
    }
    fn load(&self, key: String) -> SecureRead {
        SecureRead { value: self.secrets.lock().unwrap().get(&key).cloned(), error: None }
    }
    fn delete(&self, key: String) -> Option<SecureError> {
        self.secrets.lock().unwrap().remove(&key);
        None
    }
    fn delete_all(&self) -> Option<SecureError> {
        self.secrets.lock().unwrap().clear();
        None
    }
}

impl LocationPlatform for Phone {
    fn services_enabled(&self) -> bool {
        true
    }
    fn permission(&self) -> LocationPermission {
        self.location.lock().unwrap().unwrap_or(LocationPermission::NotAsked)
    }
    fn request_permission(&self, _precise: bool) {
        *self.location_prompts.lock().unwrap() += 1;
    }
    fn open_settings(&self) -> bool {
        true
    }
    fn current(&self, id: u64, _: LocationRequest) {
        self.location_current.lock().unwrap().push(id);
    }
    fn start_updates(&self, id: u64, _: LocationWatch) {
        self.location_watches.lock().unwrap().push(id);
    }
    fn stop_updates(&self, id: u64) {
        self.location_stopped.lock().unwrap().push(id);
    }
}

impl StorePlatform for Phone {
    fn watch(&self, _: Vec<StoreProductQuery>) {
        self.store.lock().unwrap().push((0, "watch".into()));
    }
    fn products(&self, id: u64, products: Vec<StoreProductQuery>) {
        self.store.lock().unwrap().push((id, format!("products ×{}", products.len())));
    }
    fn purchase(&self, id: u64, product: StoreProductQuery) {
        self.store.lock().unwrap().push((id, format!("buy {}", product.id)));
    }
    fn finish_purchase(&self, id: u64, purchase: StorePurchase) {
        self.store.lock().unwrap().push((id, format!("finish {} {:?}", purchase.product_id, purchase.kind)));
    }
    fn owned(&self, id: u64, sync: bool) {
        self.store.lock().unwrap().push((id, format!("owned, sync {sync}")));
    }
}

/// The installed platforms and the UI thread's queue are the process's: one test at a time.
static SERIAL: Mutex<()> = Mutex::new(());

fn phone() -> Arc<Phone> {
    let phone = Arc::new(Phone::default());
    ferrotwin_auth::install_auth_platform(phone.clone());
    ferrotwin_auth_google::install_google_platform(phone.clone());
    ferrotwin_auth_apple::install_apple_platform(phone.clone());
    ferrotwin_http::install_http_platform(phone.clone());
    ferrotwin_http::set_backend(ferrotwin_http::Backend::Platform);
    ferrotwin_biometrics::install_biometrics_platform(phone.clone());
    ferrotwin_contacts::install_contacts_platform(phone.clone());
    ferrotwin_photos::install_photos_platform(phone.clone());
    ferrotwin_haptics::install_haptics_platform(phone.clone());
    ferrotwin_posthog::install_posthog_platform(phone.clone());
    ferrotwin_share::install_share_platform(phone.clone());
    ferrotwin_secure::install_secure_platform(phone.clone());
    ferrotwin_location::install_location_platform(phone.clone());
    ferrotwin_web::install_web_platform(phone.clone());
    ferrotwin_background::install_background_platform(phone.clone());
    ferrotwin_push::install_push_platform(phone.clone());
    ferrotwin_store::install_store_platform(phone.clone());
    // The data directory: set once, for the process.
    let data = std::env::temp_dir().join(format!("capabilities-model-data-{}", std::process::id()));
    std::fs::create_dir_all(&data).unwrap();
    ferrotwin::platform::platform_started(data.to_string_lossy().into_owned(), "en".into(), false, 0, true);
    phone
}

#[test]
fn a_picked_contact_shows() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let phone = phone();
    let model = CapabilitiesModel::shared();
    model.pick_contact();
    assert_eq!(*phone.contact_pickers.lock().unwrap(), 1);
    // A pick starts from nothing, whatever an earlier test left: the model is the process's.
    assert_eq!(model.contact_answers(), "No contact yet");
    // The adapter answers from wherever the picker told it.
    std::thread::spawn(|| ferrotwin_contacts::contacts_picked(Pick::Picked { name: "Ada Lovelace".into(), phone: "+15550100100".into() }))
        .join()
        .unwrap();
    ferrotwin::task::settle();
    assert_eq!(model.contact_answers(), "Ada Lovelace, +15550100100");
}

/// The "Pick twice" button: one picker, the second pick answered Cancelled at once, the person
/// to the first.
#[test]
fn two_picks_show_one_picker() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let phone = phone();
    let model = CapabilitiesModel::shared();
    model.pick_contact_twice();
    assert_eq!(*phone.contact_pickers.lock().unwrap(), 1);
    ferrotwin::task::settle();
    assert_eq!(model.contact_answers(), "Cancelled");
    ferrotwin_contacts::contacts_picked(Pick::Picked { name: "Ada Lovelace".into(), phone: "+15550100100".into() });
    ferrotwin::task::settle();
    assert_eq!(model.contact_answers(), "Cancelled · Ada Lovelace, +15550100100");
}

#[test]
fn a_picked_photo_shows() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let phone = phone();
    let model = CapabilitiesModel::shared();
    let file = std::env::temp_dir().join("capabilities-model-photo.jpg");
    // The seeded photo the flows pick, 640 x 480: the platform scales; the fake doesn't.
    std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/flows/media/photo.jpg"), &file).unwrap();
    let kb = std::fs::metadata(&file).unwrap().len() / 1024;

    model.take_photo();
    ferrotwin_photos::photos_picked(Photo::Cancelled);
    ferrotwin::task::settle();
    assert_eq!(model.photo_status(), "Cancelled");
    assert!(!model.has_photo());

    model.choose_photo();
    ferrotwin_photos::photos_picked(Photo::Picked { path: file.to_string_lossy().into_owned() });
    ferrotwin::task::settle();
    assert_eq!(*phone.photo_pickers.lock().unwrap(), [Source::Camera, Source::Library]);
    assert_eq!(model.photo_status(), format!("Picked a square photo, 640 x 480 px, {kb} KB"));
    let capped = ferrotwin_photos::PickOptions { max_side: Some(capabilities::PHOTO_MAX_SIDE) };
    assert_eq!(*phone.photo_options.lock().unwrap(), [capped, capped], "both sources capped");
    assert!(model.has_photo());
    assert_eq!(model.photo(), file.to_string_lossy());
    std::fs::remove_file(file).unwrap();
}

/// Haptics reach the phone; analytics without a key reach nothing, not even the SDK's setup.
#[test]
fn a_buzz_plays_and_analytics_without_a_key_sends_nothing() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let phone = phone();
    let model = CapabilitiesModel::shared();
    capabilities::start();
    model.buzz();
    model.track();
    assert_eq!(*phone.haptics.lock().unwrap(), [Haptic::Warning]);
    assert_eq!(model.haptic(), "Played a warning");
    assert!(phone.analytics.lock().unwrap().is_empty(), "{:?}", phone.analytics.lock().unwrap());
    assert_eq!(model.analytics(), "Sent nothing: no PostHog key");
}

/// Text and a file from the data directory reach the sheet; the screen shows how each ended.
#[test]
fn a_share_shows_how_it_ended() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let phone = phone();
    let model = CapabilitiesModel::shared();

    model.share_text();
    let (id, item) = phone.sheets.lock().unwrap()[0].clone();
    assert_eq!(item.text.as_deref(), Some(capabilities::SHARED_TEXT));
    ferrotwin_share::share_failed(id, ferrotwin_share::ShareError::Cancelled);
    ferrotwin::task::settle();
    assert_eq!(model.share(), "Cancelled");

    model.share_file();
    let (id, item) = phone.sheets.lock().unwrap()[1].clone();
    assert_eq!(item.files.len(), 1);
    assert_eq!(std::fs::read_to_string(&item.files[0].path).unwrap(), capabilities::SHARED_TEXT, "written before the sheet");
    assert_eq!(item.files[0].mime_type, "text/plain");
    ferrotwin_share::share_finished(id, ShareOutcome::Shared { target: Some("com.example.files".into()) });
    ferrotwin::task::settle();
    assert_eq!(model.share(), "Shared to com.example.files");

    model.share_files();
    let (id, item) = phone.sheets.lock().unwrap()[2].clone();
    assert_eq!(item.files.len(), 3);
    assert_eq!(item.url.as_deref(), Some(capabilities::SHARED_URL));
    ferrotwin_share::share_finished(id, ShareOutcome::HandedOff);
    ferrotwin::task::settle();
    assert_eq!(model.share(), "HandedOff");
}

/// Save, load and delete a secret; an empty key field means "token".
#[test]
fn a_secret_saves_loads_and_deletes() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let phone = phone();
    let model = CapabilitiesModel::shared();
    model.set_secure_key(String::new());
    model.set_secure_value("abc".into());
    model.save_secret();
    assert_eq!(model.secure_status(), "Saved token");
    assert_eq!(phone.secrets.lock().unwrap()["token"], b"abc");

    model.set_secure_value(String::new());
    model.load_secret();
    assert_eq!(model.secure_status(), "token = abc");
    assert!(model.secure_timing().starts_with("Read in "), "{}", model.secure_timing());

    model.delete_secret();
    assert_eq!(model.secure_status(), "Deleted token");
    model.load_secret();
    assert_eq!(model.secure_status(), "Nothing under token");

    model.set_secure_key("not a key".into());
    model.save_secret();
    assert!(model.secure_status().starts_with("Not saved: "), "{}", model.secure_status());
}

fn here(latitude: f64) -> LocationFix {
    LocationFix { latitude, longitude: -122.0841, accuracy_m: 5.0, altitude_m: None, speed_mps: None, heading_deg: None, at_ms: 1 }
}

/// "Where am I?" asks first; once allowed, one fix reaches the screen.
#[test]
fn where_am_i_asks_then_shows_the_fix() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let phone = phone();
    let model = CapabilitiesModel::shared();
    model.came_back();
    assert_eq!(model.location_permission(), "Location: NotAsked");
    model.where_am_i();
    assert_eq!(*phone.location_prompts.lock().unwrap(), 1);
    let allowed = LocationPermission::WhileUsing { precise: true };
    *phone.location.lock().unwrap() = Some(allowed);
    ferrotwin_location::location_permission_answered(allowed);
    ferrotwin::task::settle();
    let id = phone.location_current.lock().unwrap()[0];
    ferrotwin_location::location_fixed(id, here(37.422));
    ferrotwin::task::settle();
    assert_eq!(model.location_fix(), "37.4220, -122.0841 (±5 m)");
    assert!(model.location_permission().starts_with("Location: WhileUsing"));

    // Refused: the screen says so, and no fix is asked for.
    *phone.location.lock().unwrap() = Some(LocationPermission::Denied);
    model.where_am_i();
    ferrotwin_location::location_permission_answered(LocationPermission::Denied);
    ferrotwin::task::settle();
    assert_eq!(model.location_fix(), "Not allowed: Denied");
    assert_eq!(model.location_permission(), "Location: Denied");
    assert_eq!(phone.location_current.lock().unwrap().len(), 1);
}

/// Follow counts fixes; Stop ends the platform's updates.
#[test]
fn follow_counts_fixes_until_stopped() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let phone = phone();
    *phone.location.lock().unwrap() = Some(LocationPermission::WhileUsing { precise: true });
    let model = CapabilitiesModel::shared();
    model.follow();
    let id = phone.location_watches.lock().unwrap()[0];
    ferrotwin_location::location_fixed(id, here(1.0));
    ferrotwin_location::location_fixed(id, here(2.0));
    ferrotwin::task::settle();
    assert_eq!(model.location_count_line(), "2 fixes");
    model.stop_following();
    assert_eq!(*phone.location_stopped.lock().unwrap(), [id]);
}

#[test]
fn a_page_shows_in_the_in_app_browser_and_a_file_url_does_not() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let phone = phone();
    let model = CapabilitiesModel::shared();

    model.open_page();
    let (id, url) = phone.browsers.lock().unwrap()[0].clone();
    assert_eq!(url, capabilities::WEB_PAGE);
    ferrotwin_web::browse_finished(id, WebClosed::Closed);
    ferrotwin::task::settle();
    assert_eq!(model.web(), "Closed");

    model.open_file_url();
    ferrotwin::task::settle();
    assert_eq!(model.web(), "Not shown: not an https: or http: URL");
    assert_eq!(phone.browsers.lock().unwrap().len(), 1, "no browser for it");
}

/// The web view's page waits for the view; a ping from the page is answered once the page has
/// finished, and the screen shows the messages and the loads.
#[test]
fn the_web_view_loads_its_page_and_answers_a_ping() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let phone = phone();
    capabilities::start();
    assert!(phone.web_views.lock().unwrap().is_empty(), "nothing before the view shows");

    // The adapter made the view (its screen showed).
    ferrotwin_web::web_attached(capabilities::WEB_VIEW.into());
    assert_eq!(*phone.web_views.lock().unwrap(), ["demo: bridge https://example.invalid", "demo: load html at https://example.invalid/"]);
    let page = format!("{}/", capabilities::WEB_ORIGIN);
    ferrotwin_web::web_event("demo".into(), WebEvent::Started { url: page.clone() });
    ferrotwin_web::web_event("demo".into(), WebEvent::Finished { url: page, title: Some("Demo page".into()) });
    ferrotwin_web::web_event("demo".into(), WebEvent::Message { origin: capabilities::WEB_ORIGIN.into(), message: "ping".into() });
    ferrotwin::task::settle();
    assert_eq!(phone.web_views.lock().unwrap().last().map(String::as_str), Some("demo: post pong"));
    let model = CapabilitiesModel::shared();
    assert_eq!(model.web_view_status(), "Showing Demo page");
    assert!(model.web_view_messages_line().ends_with("ping"), "{}", model.web_view_messages_line());
    assert_ne!(model.web_view_loads_line(), "Loaded ×0");

    model.reload_page();
    assert_eq!(phone.web_views.lock().unwrap().last().map(String::as_str), Some("demo: reload"));
    ferrotwin_web::release("demo");
}

/// The buttons schedule and cancel; a run the system starts writes the runs file, which the
/// screen counts, now and when it shows again.
#[test]
fn background_jobs_schedule_run_and_cancel() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let phone = phone();
    let _ = std::fs::remove_file(capabilities::runs_file());
    capabilities::start();
    let model = CapabilitiesModel::shared();
    model.came_back();
    assert_eq!(model.background_runs(), "No background runs yet");

    model.schedule_sync();
    model.schedule_cleanup();
    assert_eq!(model.background_status(), "Scheduled cleanup");
    let jobs = phone.jobs.lock().unwrap().clone();
    assert_eq!((jobs[0].name.as_str(), jobs[0].needs_network, jobs[0].repeat_every_ms), ("sync", true, Some(capabilities::FIFTEEN_MINUTES_MS)));
    assert_eq!((jobs[1].name.as_str(), jobs[1].long, jobs[1].earliest_in_ms, jobs[1].repeat_every_ms), ("cleanup", true, capabilities::HOUR_MS, None));

    // The system runs sync twice and cleanup once; each run ends Done (each on a thread of its
    // own, so the test waits for the three answers).
    for (name, id) in [("sync", 1), ("cleanup", 2), ("sync", 3)] {
        ferrotwin_background::background_started(name.into(), id, name == "cleanup");
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while phone.finished.lock().unwrap().len() < 3 {
        assert!(std::time::Instant::now() < deadline, "{:?}", phone.finished.lock().unwrap());
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(phone.finished.lock().unwrap().iter().all(|(_, outcome)| *outcome == BackgroundOutcome::Done));
    ferrotwin::task::settle();
    model.came_back();
    assert_eq!(model.background_runs(), "cleanup ×1, sync ×2");

    model.cancel_background();
    assert_eq!(*phone.cancelled.lock().unwrap(), ["sync", "cleanup"]);
    assert_eq!(model.background_status(), "Cancelled both");
}

#[test]
fn the_runs_file_reads_as_counts() {
    assert_eq!(capabilities::runs_line(""), "No background runs yet");
    assert_eq!(capabilities::runs_line("sync\ncleanup\nsync\n"), "cleanup ×1, sync ×2");
    assert_eq!(capabilities::scheduled_line("sync", Err(BackgroundError::TooMany)), format!("Not scheduled: {}", BackgroundError::TooMany));
}

/// Register, the token, a message with the app in front, and a tap that opens the Push screen.
#[test]
fn a_push_reaches_the_screen_and_its_tap_opens_it() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let phone = phone();
    capabilities::start();
    let push = PushModel::shared();
    push.register();
    assert_eq!(*phone.push.lock().unwrap(), ["register"]);
    ferrotwin_push::push_registered(PushToken { service: PushService::Apns, token: "0123456789abcdef".into(), sandbox: true });
    ferrotwin::task::settle();
    assert_eq!((push.status(), push.token()), ("Registered with Apns".into(), "Apns sandbox 01234567…".into()));

    let message = PushMessage { title: Some("Shipped".into()), data: [("order".to_owned(), "42".to_owned())].into(), ..PushMessage::default() };
    ferrotwin_push::push_received(message.clone(), 7);
    for _ in 0..200 {
        if phone.push.lock().unwrap().len() == 2 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(phone.push.lock().unwrap()[1], "finished 7 true");
    assert_eq!(push.received_line(), "Received: Shipped, order 42 ×1");

    ferrotwin_push::push_opened(message.clone());
    ferrotwin_push::push_opened(message);
    ferrotwin::task::settle();
    assert_eq!(push.opened(), "Opened: Shipped, order 42");
    assert_eq!(ferrotwin::navigation::stack().iter().filter(|s| *s == Push::ROUTE).count(), 1, "opened once");

    push.unregister();
    assert_eq!(phone.push.lock().unwrap()[2], "unregister");
}

#[test]
fn a_prompt_unlocks_and_a_cancelled_one_stays_locked() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let phone = phone();
    let lock = LockModel::shared();
    lock.look();
    assert_eq!(lock.can(), "Fingerprint: NotEnrolled, or PIN: Ready");

    lock.unlock();
    let (id, request) = phone.unlocks.lock().unwrap()[0].clone();
    assert_eq!((request.allow_device_credential, request.cancel_label.as_deref()), (false, Some("Not now")));
    assert_eq!(lock.status(), "Asking");
    ferrotwin_biometrics::biometrics_finished(id, Some(BiometricError::Cancelled));
    ferrotwin::task::settle();
    assert_eq!(lock.status(), "Still locked: cancelled");

    lock.unlock_or_pin();
    let (id, request) = phone.unlocks.lock().unwrap()[1].clone();
    assert!(request.allow_device_credential);
    ferrotwin_biometrics::biometrics_finished(id, None);
    ferrotwin::task::settle();
    assert_eq!((lock.status(), lock.answers_line()), ("Unlocked".into(), "Asked ×2, answered ×2".into()));
}

#[test]
fn coins_count_once_for_each_purchase_and_a_lost_one_is_handed_over() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let phone = phone();
    let shop = ShopModel::shared();
    let asked = |phone: &Phone| std::mem::take(&mut *phone.store.lock().unwrap());
    capabilities::sell();
    asked(&phone);

    shop.look();
    let looked = asked(&phone);
    assert_eq!(looked.iter().map(|(_, what)| &**what).collect::<Vec<_>>(), ["products ×3", "owned, sync false"]);
    let club = StoreProduct {
        id: "club".into(),
        kind: StoreProductKind::Subscription,
        title: "Club".into(),
        description: String::new(),
        price: "$2.99".into(),
        price_micros: 2_990_000,
        currency: "USD".into(),
        period: Some("P1M".into()),
    };
    let coins = StoreProduct { id: "coins".into(), title: "Coins".into(), price: "$0.99".into(), period: None, ..club.clone() };
    ferrotwin_store::store_products(looked[0].0, vec![club, coins]);
    ferrotwin_store::store_owned(looked[1].0, vec![]);
    ferrotwin::task::settle();
    assert_eq!((shop.shelf(), shop.owned()), ("Coins: $0.99\nClub: $2.99 each P1M".into(), "Owns nothing".into()));

    shop.buy_coins();
    ferrotwin_store::store_failed(asked(&phone)[0].0, StoreError::Cancelled);
    ferrotwin::task::settle();
    assert_eq!(shop.status(), "Not bought: cancelled");

    let bag = |transaction: &str| StorePurchase {
        product_id: "coins".into(),
        kind: StoreProductKind::NonConsumable,
        transaction_id: transaction.into(),
        proof: "signed".into(),
        purchased_at_ms: 0,
        quantity: 1,
    };
    shop.buy_coins();
    let (id, what) = asked(&phone).remove(0);
    assert_eq!(what, "buy coins");
    ferrotwin_store::store_purchased(Some(id), vec![bag("1")]);
    ferrotwin::task::settle();
    assert_eq!((shop.status(), shop.coins_line()), ("Finishing coins".into(), "Coins: 1".into()));
    let (id, what) = asked(&phone).remove(0);
    assert_eq!(what, "finish coins Consumable");
    ferrotwin_store::store_finished(id);
    ferrotwin::task::settle();
    assert_eq!((shop.status(), shop.coins_line()), ("Bought coins".into(), "Coins: 1".into()));

    // Left unfinished, and handed over again as the next purchase finds it there.
    shop.set_keep_open(true);
    ferrotwin_store::store_purchased(None, vec![bag("3")]);
    ferrotwin::task::settle();
    assert_eq!((shop.status(), shop.coins_line()), ("Bought coins, not finished".into(), "Coins: 2".into()));
    shop.set_keep_open(false);
    asked(&phone);
    shop.buy_coins();
    ferrotwin_store::store_failed(asked(&phone)[0].0, StoreError::AlreadyOwned);
    ferrotwin_store::store_purchased(None, vec![bag("3")]);
    ferrotwin::task::settle();
    assert_eq!((shop.status(), shop.coins_line()), ("Finishing coins".into(), "Coins: 2".into()));

    // Paid for before the app was killed.
    asked(&phone);
    ferrotwin_store::store_purchased(None, vec![bag("2")]);
    ferrotwin::task::settle();
    ferrotwin_store::store_finished(asked(&phone)[0].0);
    ferrotwin::task::settle();
    assert_eq!((shop.coins_line(), shop.answers_line()), ("Coins: 3".into(), "Asked ×3, answered ×3, handed over ×3".into()));
}

#[test]
fn a_sign_in_gets_tokens_and_refreshes_them_and_google_and_apple_say_who() {
    let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
    let phone = phone();
    let screen = SignInModel::shared();
    // An answer from the server comes by way of another thread.
    let wait = |what: &str, done: &dyn Fn() -> bool| {
        for _ in 0..500 {
            ferrotwin::task::settle();
            if done() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("still waiting for {what}: {}", screen.status());
    };
    // The browser shown last, once there have been `count`.
    let browser = |count: usize| {
        wait("a browser", &|| phone.sign_ins.lock().unwrap().len() == count);
        phone.sign_ins.lock().unwrap()[count - 1].clone()
    };
    let answered = |count: u32| wait("an answer", &|| screen.answers_line() == format!("Asked ×{count}, answered ×{count}"));

    screen.sign_in();
    assert_eq!(screen.status(), "Asking");
    let (id, url, ephemeral) = browser(1);
    assert!(ephemeral && url.contains("&prompt=login"), "{url}");
    ferrotwin_auth::auth_browse_failed(id, AuthError::Cancelled);
    answered(1);
    assert_eq!(screen.status(), "Not signed in: cancelled");

    screen.refresh();
    answered(2);
    assert_eq!(screen.status(), "Not signed in: signing in failed: no refresh token yet");

    screen.sign_in_shared();
    let (id, url, ephemeral) = browser(2);
    assert!(!ephemeral);
    let state = url.split(['?', '&']).find_map(|pair| pair.strip_prefix("state=")).unwrap();
    ferrotwin_auth::auth_browsed(id, format!("dev.ferrotwin.capabilities:/signed-in?code=c&state={state}"));
    answered(3);
    assert_eq!(screen.status(), "Signed in (ID token: yes, refresh token: yes)");

    // Each refresh with the token the last answer gave.
    screen.refresh();
    answered(4);
    screen.refresh();
    answered(5);
    let requests = phone.token_requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    assert!(requests[1].contains("refresh_token=refresh-1") && requests[2].contains("refresh_token=refresh-2"), "{requests:?}");

    // With Google, in the phone's own sheet.
    let sheet = |count: usize| phone.google_sheets.lock().unwrap()[count - 1];
    screen.sign_in_with_google();
    ferrotwin_auth_google::google_failed(sheet(1), GoogleFailure::NoAccount);
    answered(6);
    assert_eq!(screen.status(), "Not signed in: no account on the phone");
    screen.sign_in_with_google();
    // {"sub":"42","name":"Ada"}, in a token of no worth.
    ferrotwin_auth_google::google_signed_in(sheet(2), "e30.eyJzdWIiOiI0MiIsIm5hbWUiOiJBZGEifQ.c2ln".into());
    answered(7);
    assert_eq!(screen.status(), "Google says Ada");
    screen.sign_out_of_google();
    assert!(phone.google_sheets.lock().unwrap().is_empty());

    // With Apple, which knows nobody at first; then whether they've taken it back.
    let asked = |count: usize| phone.apple_states.lock().unwrap()[count - 1].clone();
    screen.ask_apple();
    assert_eq!(asked(1).1, "000000.nobody.0000");
    ferrotwin_auth_apple::apple_state_is(asked(1).0, AppleState::NotFound);
    answered(8);
    assert_eq!(screen.status(), "With Apple: nobody we know");
    let sheet = |count: usize| phone.apple_sheets.lock().unwrap()[count - 1];
    screen.sign_in_with_apple();
    ferrotwin_auth_apple::apple_failed(sheet(1), AppleError::Cancelled);
    answered(9);
    assert_eq!(screen.status(), "Not signed in: cancelled");
    screen.sign_in_with_apple();
    let ada = AppleCredential {
        user: "001.ada".into(),
        identity_token: "token".into(),
        authorization_code: "code".into(),
        email: None,
        given_name: Some("Ada".into()),
        family_name: None,
        full_name: Some("Ada".into()),
    };
    ferrotwin_auth_apple::apple_signed_in(sheet(2), ada);
    answered(10);
    assert_eq!(screen.status(), "Apple says Ada");
    screen.ask_apple();
    assert_eq!(asked(2).1, "001.ada");
    ferrotwin_auth_apple::apple_state_is(asked(2).0, AppleState::Revoked);
    answered(11);
    assert_eq!(screen.status(), "With Apple: taken back");

    // Told by the phone, it asks again.
    capabilities::start();
    ferrotwin_auth_apple::apple_revoked();
    ferrotwin::task::settle();
    ferrotwin_auth_apple::apple_state_is(asked(3).0, AppleState::Authorized);
    answered(12);
    assert_eq!(screen.status(), "With Apple: still signed in");
}
