//! The capabilities example: the phone's address book, photo library and camera, haptics,
//! analytics, the share sheet, secure storage, location, the in-app browser, background work,
//! push notifications, biometrics, signing in, a shop and a web view in the screen, from Rust, one button
//! each, with what each answered. It's here so that `scripts/verify` compiles every capability's
//! adapters (one no example installs is compiled by nothing), and so flows/ can drive the real ones
//! on a phone.

use ferrotwin_auth::{AuthError, AuthTokens};
use ferrotwin_auth_apple::{AppleCredential, AppleError, AppleRequest, AppleState};
use ferrotwin_auth_google::{GoogleCredential, GoogleRequest};
use ferrotwin_background::{BackgroundError, BackgroundJob, BackgroundOutcome, BackgroundRun};
use ferrotwin_biometrics::{BiometricError, BiometricRequest};
use ferrotwin_contacts::Pick;
use ferrotwin_location::{LocationAccuracy, LocationError, LocationFix, LocationRequest, LocationUpdates, LocationWatch};
use ferrotwin::navigation;
use ferrotwin_notifications::{Channel, Importance};
use ferrotwin_photos::{Photo, PickOptions, Source};
use ferrotwin_push::{PushError, PushMessage, PushToken, PushWake};
use ferrotwin_share::{ShareError, ShareItem, ShareOutcome, SharedFile};
use ferrotwin_secure::SecureAccess;
use ferrotwin_store::{StoreError, StoreProduct, StoreProductKind, StoreProductQuery, StorePurchase};
use ferrotwin_web::{WebClosed, WebContent, WebError, WebEvent, WebSettings};
use std::sync::Mutex;

/// The running location watch, while "Follow" is on: dropping it stops the updates.
static FOLLOWING: Mutex<Option<LocationUpdates>> = Mutex::new(None);

/// Whether an app is installed, from ferrotwin-apps, which is Android only: so only off iOS, as its
/// dependency (Cargo.toml).
#[cfg(not(target_os = "ios"))]
pub fn has_app(package: &str) -> bool {
    ferrotwin_apps::installed(package).is_some()
}

/// A fix as the screen shows it.
pub fn fix_line(fix: &LocationFix) -> String {
    format!("{:.4}, {:.4} (±{:.0} m)", fix.latitude, fix.longitude, fix.accuracy_m)
}

/// The longest side of a picked photo: the seeded 640 x 480 photo's square crop is 480 px, so the
/// flow sees the cap at work.
pub const PHOTO_MAX_SIDE: u32 = 256;

/// A JPEG's width and height, from its first frame header.
pub fn jpeg_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2;
    while at + 9 <= bytes.len() {
        let (marker, length) = (bytes[at + 1], u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]) as usize);
        if matches!(marker, 0xC0..=0xC3) {
            let height = u16::from_be_bytes([bytes[at + 5], bytes[at + 6]]);
            let width = u16::from_be_bytes([bytes[at + 7], bytes[at + 8]]);
            return Some((width.into(), height.into()));
        }
        at += 2 + length;
    }
    None
}

/// What "Share text" and "Share a file" share.
pub const SHARED_TEXT: &str = "Shared from the ferrotwin capabilities example";
/// The link "Three files" shares with them.
pub const SHARED_URL: &str = "https://github.com/JacobBanghart/ferrotwin";

/// How a share ended, on the screen.
pub fn share_answer(result: Result<ShareOutcome, ShareError>) -> String {
    match result {
        Ok(ShareOutcome::Shared { target }) => format!("Shared to {}", target.as_deref().unwrap_or("an app")),
        Ok(ShareOutcome::HandedOff) => "HandedOff".into(),
        Err(ShareError::Cancelled) => "Cancelled".into(),
        Err(e) => format!("Not shared: {e}"),
    }
}

/// The page "Open a page" shows in the in-app browser.
pub const WEB_PAGE: &str = SHARED_URL;

/// How the in-app browser ended, on the screen.
pub fn web_answer(result: Result<WebClosed, WebError>) -> String {
    match result {
        Ok(WebClosed::Closed) => "Closed".into(),
        Ok(WebClosed::HandedOff) => "HandedOff".into(),
        Err(e) => format!("Not shown: {e}"),
    }
}

/// The embedded web view's name, and the origin its page runs as: the bridge is for it alone.
pub const WEB_VIEW: &str = "demo";
pub const WEB_ORIGIN: &str = "https://example.invalid";

/// The page in the web view, from the app (nothing is fetched): a Ping the app answers, what it
/// shows when the app asks (`ask`), a link out, and two frames that try the bridge. The sandboxed one (an origin of its own) says whether
/// it has `window.ferrotwin`; the other is the page's origin but not its main frame, so its
/// message must never arrive, sent through the shim or straight to the platform's handler.
pub const WEB_HTML: &str = r#"<!doctype html>
<html><head><meta name="viewport" content="width=device-width, initial-scale=1"><title>Demo page</title></head>
<body style="font-family: sans-serif">
<button onclick="window.ferrotwin.postMessage('ping')" style="font-size: 18px">Ping the app</button>
<p id="reply">No reply yet</p>
<p><a href="https://github.com/">An outside link</a></p>
<iframe sandbox="allow-scripts" height="1" width="1" srcdoc="<script>parent.postMessage(typeof window.ferrotwin, '*')</script>"></iframe>
<iframe height="1" width="1" srcdoc="<script>
  var m = 'from a frame';
  if (window.ferrotwin) window.ferrotwin.postMessage(m);
  if (window.ferrotwinBridge) window.ferrotwinBridge.postMessage(m);
  if (window.webkit && window.webkit.messageHandlers.ferrotwinBridge) window.webkit.messageHandlers.ferrotwinBridge.postMessage(m);
</script>"></iframe>
<script>
window.ferrotwin.onmessage = function (m) {
  var reply = document.getElementById('reply');
  if (m === 'ask') { window.ferrotwin.postMessage('page: ' + reply.textContent); return; }
  reply.textContent = 'The app said ' + m;
  window.ferrotwin.postMessage('got ' + m);
};
window.addEventListener('message', function (e) { window.ferrotwin.postMessage('sandboxed frame: ' + e.data); });
</script>
</body></html>"#;

/// The page's events, on the screen: messages in arrival order, and a ping answered.
fn web_view_event(event: WebEvent) {
    if matches!(&event, WebEvent::Message { message, .. } if message == "ping") {
        ferrotwin_web::post_message(WEB_VIEW, "pong");
    }
    CapabilitiesModel::shared().update(|s| match event {
        WebEvent::Started { .. } => s.web_view_status = "Loading".into(),
        WebEvent::Finished { title, .. } => {
            s.web_view_loads += 1;
            s.web_view_status = format!("Showing {}", title.unwrap_or_default());
        }
        WebEvent::Failed { message, .. } => s.web_view_status = format!("Failed: {message}"),
        WebEvent::Message { message, .. } => s.web_view_messages.push(message),
        WebEvent::LeftForBrowser { url } => s.web_view_status = format!("Left for {url}"),
    });
}

/// The background jobs, as ferrotwin.toml declares them: "sync" repeats with a network, "cleanup"
/// runs once, long.
pub const SYNC: &str = "sync";
pub const CLEANUP: &str = "cleanup";
/// Android's shortest repeat.
pub const FIFTEEN_MINUTES_MS: u64 = 15 * 60_000;
pub const HOUR_MS: u64 = 60 * 60_000;

/// Where each background run leaves its job's name, a line each: the app may not be open when
/// it runs, and the screen reads the file when it shows.
pub fn runs_file() -> std::path::PathBuf {
    ferrotwin::platform::data_dir().join("background-runs.txt")
}

/// What the runs file says, on the screen, by name: "cleanup ×1, sync ×2".
pub fn runs_line(file: &str) -> String {
    let mut counts = std::collections::BTreeMap::<&str, u32>::new();
    for name in file.lines().filter(|l| !l.is_empty()) {
        *counts.entry(name).or_default() += 1;
    }
    if counts.is_empty() { "No background runs yet".into() } else { counts.iter().map(|(n, c)| format!("{n} ×{c}")).collect::<Vec<_>>().join(", ") }
}

/// How scheduling went, on the screen.
pub fn scheduled_line(name: &str, result: Result<(), BackgroundError>) -> String {
    match result {
        Ok(()) => format!("Scheduled {name}"),
        Err(e) => format!("Not scheduled: {e}"),
    }
}

/// A background run: its name into the runs file, and the screen if one is up.
fn background_ran(run: BackgroundRun) {
    use std::io::Write;
    // The line in one write: runs may append at once.
    let line = format!("{}\n", run.name());
    let written = std::fs::OpenOptions::new().create(true).append(true).open(runs_file()).and_then(|mut f| f.write_all(line.as_bytes()));
    let outcome = match written {
        Ok(()) => BackgroundOutcome::Done,
        Err(e) => {
            log::warn!("capabilities: the runs file: {e}");
            BackgroundOutcome::Retry
        }
    };
    run.finish(outcome);
    CapabilitiesModel::shared().update(|s| s.background_runs = runs_line(&std::fs::read_to_string(runs_file()).unwrap_or_default()));
}

uniffi::setup_scaffolding!();

/// At launch (ferrotwin.toml `start`): PostHog without a project key, as a build without one is. It
/// stays off, and every event is dropped in Rust before it reaches the SDK.
#[uniffi::export]
pub fn start() {
    ferrotwin_posthog::setup(ferrotwin_posthog::Config::default());
    // A pick answered after Android ended the app while the picker or the cropper was up.
    ferrotwin_photos::on_pick_after_restart(photo_answered);
    // Here, so they're set when the system starts the app for a run.
    ferrotwin_background::on_run(SYNC, background_ran);
    ferrotwin_background::on_run(CLEANUP, background_ran);
    // Before any screen, so the tap that launched the app is heard.
    ferrotwin_notifications::channel(Channel::new(PUSH_CHANNEL, "News", Importance::High));
    ferrotwin_push::on_token(|token| PushModel::shared().update(|s| s.token = token_line(&token)));
    ferrotwin_push::on_opened(push_opened);
    ferrotwin_push::on_message(push_received);
    // Someone took it back, it doesn't say who.
    ferrotwin_auth_apple::on_revoked(|| SignInModel::shared().update(|s| s.ask_apple()));
    // Here, so a purchase paid for just before the app was killed is delivered.
    sell();
    // The web view's page, which waits for the view to show.
    ferrotwin_web::configure(WEB_VIEW, WebSettings { bridge_origins: vec![WEB_ORIGIN.into()], ..WebSettings::default() });
    ferrotwin_web::on_event(WEB_VIEW, web_view_event);
    let page = WebContent::Html { html: WEB_HTML.into(), base_url: format!("{WEB_ORIGIN}/") };
    if let Err(e) = ferrotwin_web::load(WEB_VIEW, page) {
        log::warn!("capabilities: the web view's page: {e}");
    }
}

/// ferrotwin.toml's [push] android-channel.
pub const PUSH_CHANNEL: &str = "news";

/// The token on the screen: its service and its start (a token is long, and the server's to keep).
pub fn token_line(token: &PushToken) -> String {
    let start: String = token.token.chars().take(8).collect();
    format!("{:?}{} {start}…", token.service, if token.sandbox { " sandbox" } else { "" })
}

/// A push on the screen: its title, and the `order` its data names.
pub fn push_line(message: &PushMessage) -> String {
    let title = message.title.as_deref().unwrap_or("No title");
    let order = message.data.get("order").map_or("no order".to_owned(), |id| format!("order {id}"));
    format!("{title}, {order}")
}

/// A tapped push opens the Push screen, wherever the app was.
fn push_opened(message: PushMessage) {
    PushModel::shared().update(|s| s.opened = format!("Opened: {}", push_line(&message)));
    if navigation::current().is_none_or(|top| top != Push::ROUTE) {
        navigation::push(Push::ROUTE);
    }
}

/// On a thread of its own, perhaps with no screen.
fn push_received(message: PushMessage, wake: PushWake) {
    PushModel::shared().update(|s| {
        s.received_count += 1;
        s.received = format!("Received: {}", push_line(&message));
    });
    wake.finish(true);
}

/// How a photo pick ended, on the screen: its own pick's answer, or one after a restart.
fn photo_answered(photo: Photo) {
    CapabilitiesModel::shared().update(|s| match photo {
        Photo::Picked { path } => {
            let bytes = std::fs::read(&path).unwrap_or_default();
            let (width, height) = jpeg_size(&bytes).unwrap_or((0, 0));
            s.photo_status = format!("Picked a square photo, {width} x {height} px, {} KB", bytes.len() / 1024);
            s.photo = path;
        }
        Photo::Cancelled => s.photo_status = "Cancelled".into(),
        Photo::Failed => s.photo_status = "The picker failed".into(),
    });
}

ferrotwin::screen! {
    /// One row per capability: a button, and what it last answered.
    pub struct Capabilities {
        /// Each answer to the last contact button, in the order they came.
        contact: Vec<String>,
        /// The picked photo's file.
        photo: String,
        /// How the last photo pick ended.
        photo_status: String,
        haptic: String,
        analytics: String,
        /// How the last share ended.
        share: String,
        /// Where flows/share.yaml pastes what the share sheet's Copy put on the clipboard.
        pasted: String,
        /// The secure storage row: a key (empty: "token"), a value, what the last call did, and
        /// how long the last read took.
        secure_key: String,
        secure_value: String,
        secure_status: String,
        secure_timing: String,
        /// The last fix, or why there's none.
        location_fix: String,
        /// Fixes the watch delivered since "Follow".
        location_count: u32,
        /// What the user allowed: read when the screen starts (back from settings, too) and
        /// when the prompt answers. A field, not a computed value: the screen re-reads a
        /// computed value only when a field changes, and the OS's permission isn't one.
        location_permission: String,
        /// How the in-app browser ended.
        web: String,
        /// How the last schedule or cancel went.
        background_status: String,
        /// The web view: its last event, the messages its page sent, and how many times a page
        /// finished loading (once, unless something reloads it).
        web_view_status: String,
        web_view_messages: Vec<String>,
        web_view_loads: u32,
        /// The runs file, counted.
        background_runs: String,
    }

    impl Capabilities {
        fn pick_contact(&mut self) {
            self.contact.clear();
            ferrotwin_contacts::pick(|pick| {
                let answer = match pick {
                    Pick::Picked { name, phone } => format!("{name}, {phone}"),
                    Pick::Denied => "Not allowed to read contacts".into(),
                    Pick::Cancelled => "Cancelled".into(),
                    Pick::Failed => "Couldn't read the contact".into(),
                };
                CapabilitiesModel::shared().update(|s| s.contact.push(answer));
            });
        }

        /// Two picks in one action, as a double tap makes: one picker shows, the second pick is
        /// answered Cancelled at once, and the first gets the person (ferrotwin-contacts' rule).
        fn pick_contact_twice(&mut self) {
            self.pick_contact();
            self.pick_contact();
        }

        fn contact_answers(&self) -> String {
            if self.contact.is_empty() { "No contact yet".into() } else { self.contact.join(" · ") }
        }

        fn choose_photo(&mut self) {
            Self::pick_photo(Source::Library);
        }

        fn take_photo(&mut self) {
            Self::pick_photo(Source::Camera);
        }

        fn pick_photo(source: Source) {
            ferrotwin_photos::pick_with(source, PickOptions { max_side: Some(PHOTO_MAX_SIDE) }, photo_answered);
        }

        /// What the OS says is installed: ferrotwin.toml's version and build, as built.
        fn version_line(&self) -> String {
            format!("Version {} ({})", ferrotwin::platform::app_version(), ferrotwin::platform::app_build())
        }

        fn has_photo(&self) -> bool {
            !self.photo.is_empty()
        }

        fn open_push(&mut self) {
            navigation::push(Push::ROUTE);
        }

        fn open_sign_in(&mut self) {
            navigation::push(SignIn::ROUTE);
        }

        fn open_lock(&mut self) {
            navigation::push(Lock::ROUTE);
        }

        fn open_shop(&mut self) {
            navigation::push(Shop::ROUTE);
        }

        fn buzz(&mut self) {
            ferrotwin_haptics::play(ferrotwin_haptics::Haptic::Warning);
            self.haptic = "Played a warning".into();
        }

        fn share_text(&mut self) {
            Self::share(ShareItem { subject: Some("From the example".into()), ..ShareItem::text(SHARED_TEXT) });
        }

        /// A file the app wrote to its data directory, shared where it is.
        fn share_file(&mut self) {
            let path = ferrotwin::platform::data_dir().join("share-test.txt");
            if let Err(e) = std::fs::write(&path, SHARED_TEXT) {
                self.share = format!("Couldn't write the file: {e}");
                return;
            }
            Self::share(ShareItem::file(path.to_string_lossy(), "text/plain"));
        }

        /// Three files and a link, with a subject: ACTION_SEND_MULTIPLE on Android.
        fn share_files(&mut self) {
            let mut files = Vec::new();
            for n in 1..=3 {
                let path = ferrotwin::platform::data_dir().join(format!("share-{n}.txt"));
                if let Err(e) = std::fs::write(&path, format!("{SHARED_TEXT}, file {n}")) {
                    self.share = format!("Couldn't write the files: {e}");
                    return;
                }
                files.push(SharedFile { path: path.to_string_lossy().into_owned(), mime_type: "text/plain".into() });
            }
            Self::share(ShareItem { url: Some(SHARED_URL.into()), files, subject: Some("From the example".into()), text: None });
        }

        fn share(item: ShareItem) {
            ferrotwin_share::share(item, |result| {
                CapabilitiesModel::shared().update(|s| s.share = share_answer(result));
            });
        }

        fn secret_key(&self) -> String {
            if self.secure_key.is_empty() { "token".into() } else { self.secure_key.clone() }
        }

        fn save_secret(&mut self) {
            let key = self.secret_key();
            self.secure_status = match ferrotwin_secure::set_string(&key, &self.secure_value, SecureAccess::AfterFirstUnlock) {
                Ok(()) => format!("Saved {key}"),
                Err(e) => format!("Not saved: {e}"),
            };
        }

        /// Reads it back, timed: a read is synchronous, so it has to be quick.
        fn load_secret(&mut self) {
            let key = self.secret_key();
            let started = std::time::Instant::now();
            let read = ferrotwin_secure::get_string(&key);
            self.secure_timing = format!("Read in {} µs", started.elapsed().as_micros());
            self.secure_status = match read {
                Ok(Some(value)) => format!("{key} = {value}"),
                Ok(None) => format!("Nothing under {key}"),
                Err(e) => format!("Not read: {e}"),
            };
        }

        fn delete_secret(&mut self) {
            let key = self.secret_key();
            self.secure_status = match ferrotwin_secure::remove(&key) {
                Ok(()) => format!("Deleted {key}"),
                Err(e) => format!("Not deleted: {e}"),
            };
        }

        /// At launch and each time the app comes back (from settings, or after a background
        /// run): what the OS allows, and the runs so far.
        fn came_back(&mut self) {
            self.location_permission = format!("Location: {:?}", ferrotwin_location::permission());
            self.background_runs = runs_line(&std::fs::read_to_string(runs_file()).unwrap_or_default());
        }

        /// Every 15 minutes, with a network, the first as soon as allowed: on Android that's at
        /// once, the app still open (WorkManager starts it in this process).
        fn schedule_sync(&mut self) {
            let job = BackgroundJob { needs_network: true, repeat_every_ms: Some(FIFTEEN_MINUTES_MS), ..BackgroundJob::new(SYNC) };
            self.background_status = scheduled_line(SYNC, ferrotwin_background::schedule(job));
        }

        /// Once, in an hour at the earliest, with the few minutes a long job gets. (Without the
        /// hour, Android runs it at once, the app still open.)
        fn schedule_cleanup(&mut self) {
            let job = BackgroundJob { long: true, earliest_in_ms: HOUR_MS, ..BackgroundJob::new(CLEANUP) };
            self.background_status = scheduled_line(CLEANUP, ferrotwin_background::schedule(job));
        }

        fn cancel_background(&mut self) {
            ferrotwin_background::cancel(SYNC);
            ferrotwin_background::cancel(CLEANUP);
            self.background_status = "Cancelled both".into();
        }

        /// Asks first (the system prompts until the user has answered, and on Android again for
        /// precise after approximate), then one fix.
        fn where_am_i(&mut self) {
            ferrotwin_location::request_permission(LocationAccuracy::Precise, |permission| {
                CapabilitiesModel::shared().update(|s| s.location_permission = format!("Location: {permission:?}"));
                if !permission.allowed() {
                    return CapabilitiesModel::shared().update(|s| s.location_fix = format!("Not allowed: {permission:?}"));
                }
                ferrotwin_location::current(LocationRequest { max_age_ms: 0, ..LocationRequest::default() }, |fix| {
                    CapabilitiesModel::shared().update(|s| {
                        s.location_fix = match fix {
                            Ok(fix) => fix_line(&fix),
                            Err(e) => format!("No fix: {e}"),
                        }
                    });
                });
            });
        }

        fn follow(&mut self) {
            self.location_count = 0;
            let updates = ferrotwin_location::watch(LocationWatch { min_distance_m: 0.0, interval_ms: 1_000, ..LocationWatch::default() }, |fix| {
                CapabilitiesModel::shared().update(|s| match fix {
                    Ok(fix) => {
                        s.location_count += 1;
                        s.location_fix = fix_line(&fix);
                    }
                    // Denied, location off or no provider end the watch; the rest don't.
                    Err(e @ (LocationError::Denied | LocationError::ServicesOff | LocationError::Unavailable)) => {
                        s.location_fix = format!("Stopped: {e}")
                    }
                    Err(e) => s.location_fix = format!("No fix: {e}"),
                });
            });
            *FOLLOWING.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(updates);
        }

        fn stop_following(&mut self) {
            FOLLOWING.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
        }

        fn location_count_line(&self) -> String {
            format!("{} fixes", self.location_count)
        }

        fn open_page(&mut self) {
            Self::browse(WEB_PAGE);
        }

        /// A URL the in-app browser can't show: refused in Rust, with no browser.
        fn open_file_url(&mut self) {
            Self::browse("file:///etc/hosts");
        }

        fn browse(url: &str) {
            ferrotwin_web::browse(url, |result| {
                CapabilitiesModel::shared().update(|s| s.web = web_answer(result));
            });
        }

        fn web_view_messages_line(&self) -> String {
            if self.web_view_messages.is_empty() { "No messages yet".into() } else { self.web_view_messages.join(" · ") }
        }

        fn web_view_loads_line(&self) -> String {
            format!("Loaded ×{}", self.web_view_loads)
        }

        /// The page answers with what it shows: the bridge works, and the page is the one it was.
        fn ask_page(&mut self) {
            ferrotwin_web::post_message(WEB_VIEW, "ask");
        }

        fn reload_page(&mut self) {
            ferrotwin_web::reload(WEB_VIEW);
        }

        /// With no key (`start`), this sends nothing.
        fn track(&mut self) {
            ferrotwin_posthog::capture("example_tapped", &serde_json::Map::new());
            self.analytics = "Sent nothing: no PostHog key".into();
        }
    }

    view(on_start: came_back) {
        Scroll {
        Column(gap: 12, padding: 16) {
            Text("Capabilities", style: title)
            Row(gap: 8) {
                Button("Pick a contact", action: pick_contact, id: "caps-pick-contact")
                Button("Pick twice", action: pick_contact_twice, style: plain, id: "caps-pick-twice")
            }
            Text(contact_answers, id: "caps-contact")
            Row(gap: 8) {
                Button("Choose a photo", action: choose_photo, id: "caps-choose-photo")
                Button("Take a photo", action: take_photo, style: plain, id: "caps-take-photo")
            }
            Text(photo_status, id: "caps-photo-status")
            if has_photo {
                Photo(photo, label: "The picked photo", size: 96, shape: rounded, id: "caps-photo")
            }
            Row(gap: 8) {
                Button("Buzz", action: buzz, id: "caps-buzz")
                Button("Push notifications", action: open_push, style: plain, id: "caps-push")
                Button("Biometrics", action: open_lock, style: plain, id: "caps-lock")
            }
            Text(haptic, id: "caps-haptic")
            Row(gap: 8) {
                Button("Send an event", action: track, id: "caps-track")
                Button("Sign in", action: open_sign_in, style: plain, id: "caps-sign-in")
                Button("Shop", action: open_shop, style: plain, id: "caps-shop")
            }
            Text(analytics, id: "caps-analytics")
            Row(gap: 8) {
                Button("Share text", action: share_text, id: "caps-share-text")
                Button("Share a file", action: share_file, style: plain, id: "caps-share-file")
                Button("Three files", action: share_files, style: plain, id: "caps-share-files")
            }
            Text(share, id: "share-status")
            TextField(pasted, placeholder: "Paste here", id: "caps-paste")
            TextField(secure_key, placeholder: "Key (token)", id: "secure-key")
            TextField(secure_value, placeholder: "Secret value", id: "secure-value")
            Row(gap: 8) {
                Button("Save", action: save_secret, id: "secure-save")
                Button("Load", action: load_secret, style: plain, id: "secure-load")
                Button("Delete", action: delete_secret, style: plain, id: "secure-delete")
            }
            Text(secure_status, id: "secure-status")
            Text(secure_timing, style: caption, id: "secure-timing")
            Text(location_permission, id: "location-permission")
            Row(gap: 8) {
                Button("Where am I?", action: where_am_i, id: "location-current")
                Button("Follow", action: follow, style: plain, id: "location-follow")
                Button("Stop", action: stop_following, style: plain, id: "location-stop")
            }
            Text(location_fix, id: "location-fix")
            Row(gap: 8) {
                Button("Open a page", action: open_page, id: "web-browse")
                Button("Open a file", action: open_file_url, style: plain, id: "web-not-web")
            }
            Text(web, id: "web-status")
            Text(location_count_line, id: "location-count")
            Row(gap: 8) {
                Button("Sync every 15 min", action: schedule_sync, id: "bg-sync")
                Button("Long job in 1 h", action: schedule_cleanup, style: plain, id: "bg-long")
                Button("Cancel", action: cancel_background, style: plain, id: "bg-cancel")
            }
            Text(background_status, id: "bg-status")
            Text(background_runs, id: "bg-runs")
            Text(version_line, style: caption, id: "caps-version")
            Native("TwinWebView", web: "demo", height: 220)
            Text(web_view_status, id: "webview-status")
            Text(web_view_messages_line, id: "webview-messages")
            Row(gap: 8) {
                Text(web_view_loads_line, id: "webview-loads")
                Button("Ask the page", action: ask_page, style: plain, id: "webview-ask")
                Button("Reload", action: reload_page, style: plain, id: "webview-reload")
            }
        }
        }
    }
}

ferrotwin::screen! {
    /// Push notifications: allow them, register, and what the server's messages did.
    pub struct Push {
        allowed: String,
        /// How the last register ended.
        status: String,
        /// The token on_token last gave.
        token: String,
        /// The last message on_message had, and how many.
        received: String,
        received_count: u32,
        /// The last message whose notification was tapped.
        opened: String,
    }

    impl Push {
        fn allow(&mut self) {
            ferrotwin_notifications::request_permission(|allowed| {
                PushModel::shared().update(|s| s.allowed = if allowed { "Notifications allowed" } else { "Notifications refused" }.into());
            });
        }

        fn register(&mut self) {
            self.status = "Registering".into();
            ferrotwin_push::register(|result| {
                let status = match result {
                    Ok(token) => format!("Registered with {:?}", token.service),
                    Err(PushError::Unavailable) => "Not on this phone".into(),
                    Err(PushError::NotConfigured { .. }) => "Not set up".into(),
                    Err(PushError::Failed { .. }) => "Registering failed".into(),
                };
                PushModel::shared().update(|s| s.status = status);
            });
        }

        fn unregister(&mut self) {
            ferrotwin_push::unregister();
            self.status = "Unregistered".into();
            self.token.clear();
        }

        fn received_line(&self) -> String {
            format!("{} ×{}", if self.received.is_empty() { "Nothing received" } else { &self.received }, self.received_count)
        }

        fn back(&mut self) {
            navigation::back();
        }
    }

    view {
        Column(gap: 12, padding: 16) {
            Button("‹ Back", action: back, style: plain, id: "push-back")
            Text("Push notifications", style: title)
            Row(gap: 8) {
                Button("Allow", action: allow, id: "push-allow")
                Button("Register", action: register, id: "push-register")
                Button("Unregister", action: unregister, style: plain, id: "push-unregister")
            }
            Text(allowed, id: "push-allowed")
            Text(status, id: "push-status")
            Text(token, id: "push-token")
            Text(received_line, id: "push-received")
            Text(opened, id: "push-opened")
        }
    }
}

/// How a prompt ended, on the screen.
pub fn unlock_line(result: &Result<(), BiometricError>) -> String {
    match result {
        Ok(()) => "Unlocked".into(),
        Err(e) => format!("Still locked: {e}"),
    }
}

ferrotwin::screen! {
    /// Biometrics: what the phone has, and how each prompt ended.
    pub struct Lock {
        /// What the phone can do now: read when the screen starts, back from Settings too.
        can: String,
        status: String,
        asked: u32,
        /// One for each time it asked.
        answers: u32,
    }

    impl Lock {
        fn look(&mut self) {
            let kind = ferrotwin_biometrics::kind().map_or("Biometrics".to_owned(), |kind| format!("{kind:?}"));
            self.can = format!("{kind}: {:?}, or PIN: {:?}", ferrotwin_biometrics::availability(false), ferrotwin_biometrics::availability(true));
        }

        fn unlock(&mut self) {
            self.ask(BiometricRequest { cancel_label: Some("Not now".into()), ..BiometricRequest::new("Show what's locked") });
        }

        fn unlock_or_pin(&mut self) {
            self.ask(BiometricRequest { allow_device_credential: true, ..BiometricRequest::new("Show what's locked") });
        }

        fn ask(&mut self, request: BiometricRequest) {
            self.status = "Asking".into();
            self.asked += 1;
            ferrotwin_biometrics::authenticate(request, |result| {
                LockModel::shared().update(|s| {
                    s.status = unlock_line(&result);
                    s.answers += 1;
                    // A refused Face ID, or too many tries, changes it.
                    s.look();
                });
            });
        }

        fn answers_line(&self) -> String {
            format!("Asked ×{}, answered ×{}", self.asked, self.answers)
        }

        fn back(&mut self) {
            navigation::back();
        }
    }

    view(on_start: look) {
        Column(gap: 12, padding: 16) {
            Button("‹ Back", action: back, style: plain, id: "bio-back")
            Text("Biometrics", style: title)
            Text(can, id: "bio-can")
            Row(gap: 8) {
                Button("Unlock", action: unlock, id: "bio-unlock")
                Button("Unlock or PIN", action: unlock_or_pin, style: plain, id: "bio-unlock-pin")
            }
            Text(status, id: "bio-status")
            Text(answers_line, id: "bio-answers")
        }
    }
}

/// Opens the shop: what it sells, and a purchase that came to no button.
pub fn sell() {
    ferrotwin_store::start(sold(), |purchase| ShopModel::shared().update(|s| s.handed_over(purchase)));
}

/// What the shop sells: the products of store/Products.storekit, which Xcode's StoreKit Testing
/// sells on a simulator with no App Store account.
fn sold() -> Vec<StoreProductQuery> {
    vec![StoreProductQuery::consumable("coins"), StoreProductQuery::non_consumable("pro"), StoreProductQuery::subscription("club")]
}

/// A product on the screen: "Coins: $0.99", "Club: $2.99 each P1M".
pub fn product_line(product: &StoreProduct) -> String {
    let period = product.period.as_ref().map(|p| format!(" each {p}")).unwrap_or_default();
    format!("{}: {}{period}", product.title, product.price)
}

ferrotwin::screen! {
    /// In-app purchases: what the store sells, how each purchase ended, and what's owned.
    pub struct Shop {
        shelf: String,
        status: String,
        /// Delivered, and used up by nobody: this example keeps them only while it runs.
        coins: u32,
        /// The purchases those came with: the store may hand one over again.
        delivered: Vec<String>,
        owned: String,
        /// Purchases that came to `start`'s handler, not to the button.
        handed: u32,
        /// Buy without finishing: the next launch hands the purchase over again.
        keep_open: bool,
        asked: u32,
        /// One for each time it asked to buy.
        answers: u32,
    }

    impl Shop {
        fn look(&mut self) {
            ferrotwin_store::products(|result| {
                ShopModel::shared().update(|s| {
                    s.shelf = match result {
                        Ok(products) if products.is_empty() => "The store has none of them".into(),
                        Ok(products) => products.iter().map(product_line).collect::<Vec<_>>().join("\n"),
                        Err(e) => format!("No products: {e}"),
                    }
                });
            });
            ferrotwin_store::entitlements(|result| ShopModel::shared().update(|s| s.owns(result)));
        }

        fn owns(&mut self, result: Result<Vec<StorePurchase>, StoreError>) {
            self.owned = match result {
                Ok(owned) if owned.is_empty() => "Owns nothing".into(),
                Ok(owned) => {
                    let mut ids: Vec<_> = owned.into_iter().map(|p| p.product_id).collect();
                    ids.sort();
                    format!("Owns {}", ids.join(", "))
                }
                Err(e) => format!("Can't tell: {e}"),
            };
        }

        fn buy_coins(&mut self) {
            self.buy("coins");
        }

        fn buy_pro(&mut self) {
            self.buy("pro");
        }

        fn buy_club(&mut self) {
            self.buy("club");
        }

        fn buy(&mut self, id: &str) {
            self.status = format!("Buying {id}");
            self.asked += 1;
            ferrotwin_store::purchase(id, |result| {
                ShopModel::shared().update(|s| {
                    s.answers += 1;
                    match result {
                        Ok(purchase) => s.deliver(purchase),
                        Err(e) => s.status = format!("Not bought: {e}"),
                    }
                });
            });
        }

        /// First the goods, once for each purchase, then `finish`: killed between the two, the app is
        /// handed it again. This example has no server. A real app sends `purchase.proof` to its own,
        /// which checks it with the store and does both.
        fn deliver(&mut self, purchase: StorePurchase) {
            let id = if purchase.transaction_id.is_empty() { &purchase.proof } else { &purchase.transaction_id };
            if purchase.kind == StoreProductKind::Consumable && !self.delivered.contains(id) {
                self.delivered.push(id.clone());
                self.coins += purchase.quantity;
            }
            if self.keep_open {
                self.status = format!("Bought {}, not finished", purchase.product_id);
                return;
            }
            self.status = format!("Finishing {}", purchase.product_id);
            let id = purchase.product_id.clone();
            ferrotwin_store::finish(&purchase, move |result| {
                ShopModel::shared().update(|s| {
                    s.status = match result {
                        Ok(()) => format!("Bought {id}"),
                        Err(e) => format!("Not finished: {e}"),
                    };
                });
                ferrotwin_store::entitlements(|result| ShopModel::shared().update(|s| s.owns(result)));
            });
        }

        fn handed_over(&mut self, purchase: StorePurchase) {
            self.handed += 1;
            self.deliver(purchase);
        }

        fn restore(&mut self) {
            self.owned = "Restoring".into();
            ferrotwin_store::restore(|result| ShopModel::shared().update(|s| s.owns(result)));
        }

        fn answers_line(&self) -> String {
            format!("Asked ×{}, answered ×{}, handed over ×{}", self.asked, self.answers, self.handed)
        }

        fn coins_line(&self) -> String {
            format!("Coins: {}", self.coins)
        }

        fn back(&mut self) {
            navigation::back();
        }
    }

    view(on_start: look) {
        Column(gap: 12, padding: 16) {
            Button("‹ Back", action: back, style: plain, id: "shop-back")
            Text("Shop", style: title)
            Text(shelf, id: "shop-shelf")
            Row(gap: 8) {
                Button("Coins", action: buy_coins, id: "shop-coins")
                Button("Pro", action: buy_pro, id: "shop-pro")
                Button("Club", action: buy_club, id: "shop-club")
            }
            Toggle("Don't finish", bind: keep_open, id: "shop-keep-open")
            Text(status, id: "shop-status")
            Text(answers_line, id: "shop-answers")
            Text(coins_line, id: "shop-coins-count")
            Text(owned, id: "shop-owned")
            Button("Restore purchases", action: restore, style: plain, id: "shop-restore")
        }
    }
}

/// A public OpenID Connect server for trying sign-ins out, and its client for apps: any redirect
/// URI, and refresh tokens that work once. Its sign-in page says who can sign in.
pub const ISSUER: &str = "https://demo.duendesoftware.com";
const CLIENT: &str = "interactive.public";
/// The scheme is ferrotwin.toml's `[auth] redirect-scheme`.
const SIGNED_IN: &str = "dev.ferrotwin.capabilities:/signed-in";

/// Clients of a Google Cloud project of your own, to sign in with Google. These are made up: Google
/// says so on its page, and Android's sheet ends without an account.
const GOOGLE_SERVER: &str = "000000000000-server.apps.googleusercontent.com";
const GOOGLE_IOS: &str = "000000000000-ios.apps.googleusercontent.com";

/// How signing in with Google ended, on the screen.
pub fn google_line(result: &Result<GoogleCredential, AuthError>) -> String {
    match result {
        Ok(who) => format!("Google says {}", who.name.as_ref().or(who.email.as_ref()).unwrap_or(&who.user)),
        Err(e) => format!("Not signed in: {e}"),
    }
}

/// How signing in with Apple ended, on the screen. The name comes only the first time.
pub fn apple_line(result: &Result<AppleCredential, AppleError>) -> String {
    match result {
        Ok(who) => format!("Apple says {}", who.full_name.as_ref().or(who.email.as_ref()).unwrap_or(&who.user)),
        Err(e) => format!("Not signed in: {e}"),
    }
}

/// How a sign-in or a refresh ended, on the screen.
pub fn sign_in_line(result: &Result<AuthTokens, AuthError>) -> String {
    match result {
        Ok(tokens) => {
            let has = |there: bool| if there { "yes" } else { "no" };
            format!("Signed in (ID token: {}, refresh token: {})", has(tokens.id_token.is_some()), has(tokens.refresh_token.is_some()))
        }
        Err(e) => format!("Not signed in: {e}"),
    }
}

ferrotwin::screen! {
    /// Signing in on a server's own page, and a new access token without it; with Google; and with Apple.
    pub struct SignIn {
        status: String,
        asked: u32,
        /// One for each time it asked.
        answers: u32,
        /// For Refresh. An app keeps it in ferrotwin-secure; this one forgets it.
        refresh_token: Option<String>,
        /// Whom Apple said it was, to ask about later. An app keeps it in ferrotwin-secure.
        apple_user: Option<String>,
    }

    impl SignIn {
        /// The page asks who it is each time: no cookies, and `prompt=login` for an Android browser
        /// that can't be without them.
        fn sign_in(&mut self) {
            self.start(true, vec![("prompt".into(), "login".into())]);
        }

        /// With the browser's own cookies: someone signed in there already may only see it pass by.
        fn sign_in_shared(&mut self) {
            self.start(false, vec![]);
        }

        fn start(&mut self, ephemeral: bool, extra: Vec<(String, String)>) {
            self.asking();
            ferrotwin_auth::discover(ISSUER, CLIENT, SIGNED_IN, &["openid", "profile", "offline_access"], move |found| match found {
                Ok(provider) => ferrotwin_auth::sign_in(&ferrotwin_auth::OidcProvider { ephemeral, extra, ..provider }, answered),
                Err(e) => answered(Err(e)),
            });
        }

        fn sign_in_with_google(&mut self) {
            self.asking();
            ferrotwin_auth_google::sign_in(&GoogleRequest::new(GOOGLE_SERVER, GOOGLE_IOS), |result| {
                SignInModel::shared().update(|s| {
                    s.status = google_line(&result);
                    s.answers += 1;
                });
            });
        }

        fn sign_out_of_google(&mut self) {
            ferrotwin_auth_google::sign_out();
            self.status = "Signed out of Google".into();
        }

        fn sign_in_with_apple(&mut self) {
            self.asking();
            ferrotwin_auth_apple::sign_in(&AppleRequest::default(), |result| {
                SignInModel::shared().update(|s| {
                    s.status = apple_line(&result);
                    s.answers += 1;
                    if let Ok(who) = result {
                        s.apple_user = Some(who.user);
                    }
                });
            });
        }

        /// As an app would when it starts. Before anyone has signed in, it's about someone made up.
        fn ask_apple(&mut self) {
            self.asking();
            let user = self.apple_user.clone().unwrap_or_else(|| "000000.nobody.0000".into());
            ferrotwin_auth_apple::state(&user, |state| {
                SignInModel::shared().update(|s| {
                    s.status = format!("With Apple: {}", match state {
                        AppleState::Authorized => "still signed in",
                        AppleState::Revoked => "taken back",
                        AppleState::NotFound => "nobody we know",
                        AppleState::Transferred => "the app has moved",
                        AppleState::Unavailable => "can't tell",
                    });
                    s.answers += 1;
                });
            });
        }

        fn refresh(&mut self) {
            self.asking();
            let token = self.refresh_token.clone();
            ferrotwin_auth::discover(ISSUER, CLIENT, SIGNED_IN, &[], move |found| match (found, token) {
                (Ok(provider), Some(token)) => ferrotwin_auth::refresh(&provider, &token, answered),
                (Err(e), _) => answered(Err(e)),
                (_, None) => answered(Err(AuthError::Failed { message: "no refresh token yet".into() })),
            });
        }

        fn asking(&mut self) {
            self.status = "Asking".into();
            self.asked += 1;
        }

        fn answers_line(&self) -> String {
            format!("Asked ×{}, answered ×{}", self.asked, self.answers)
        }

        fn back(&mut self) {
            navigation::back();
        }
    }

    view {
        Column(gap: 12, padding: 16) {
            Button("‹ Back", action: back, style: plain, id: "auth-back")
            Text("Sign in", style: title)
            Row(gap: 8) {
                Button("Sign in", action: sign_in, id: "auth-sign-in")
                Button("With cookies", action: sign_in_shared, style: plain, id: "auth-sign-in-shared")
                Button("Refresh", action: refresh, style: plain, id: "auth-refresh")
            }
            Row(gap: 8) {
                Button("Sign in with Google", action: sign_in_with_google, style: plain, id: "auth-google")
                Button("Sign out of Google", action: sign_out_of_google, style: plain, id: "auth-google-out")
            }
            // Apple's own button; nothing on Android.
            Native("TwinAppleButton", tap: sign_in_with_apple, words: "continue", height: 48, radius: 24, color: "auto", id: "auth-apple")
            Button("Still signed in with Apple?", action: ask_apple, style: plain, id: "auth-apple-state")
            Text(status, id: "auth-status")
            Text(answers_line, id: "auth-answers")
        }
    }
}

fn answered(result: Result<AuthTokens, AuthError>) {
    SignInModel::shared().update(|s| {
        s.status = sign_in_line(&result);
        s.answers += 1;
        if let Ok(tokens) = result {
            s.refresh_token = tokens.refresh_token;
        }
    });
}
