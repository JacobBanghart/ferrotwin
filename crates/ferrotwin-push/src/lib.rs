//! Push notifications from the app's server, to one phone: a notification the user sees, whose tap
//! opens the app where the message says, or data for the app's Rust. Apple's push service (APNs)
//! on iOS, Firebase Cloud Messaging (FCM) on Android; with the `ios-fcm` feature, FCM on both.
//!
//! ```ignore
//! // In ferrotwin.toml's `start`, before any screen, so a tap that launched the app lands too:
//! ferrotwin_push::on_token(|token| send_to_my_server(token));
//! ferrotwin_push::on_opened(|message| {
//!     if let Some(order) = message.data.get("order") { navigation::push(OrderRoute { id: order.clone() }) }
//! });
//! ferrotwin_push::on_message(|message, wake| {
//!     let fetched = refresh(&message);
//!     wake.finish(fetched);
//! });
//! // From a screen, once the user wants them:
//! ferrotwin_notifications::request_permission(|_allowed| {
//!     ferrotwin_push::register(|result| log::info!("{result:?}"));
//! });
//! ```
//!
//! **Nothing registers until the app calls [`register`]**; from then on each launch registers
//! again by itself, and [`on_token`] hears the token if it's new, until [`unregister`].
//!
//! **This never asks for permission**: visible notifications need
//! `ferrotwin_notifications::request_permission`; data doesn't.
//!
//! The server needs both services' APIs (only FCM's with `ios-fcm`); [`PushToken::service`] says which
//! one a token is for.
//! docs/reference/ferrotwin-push.md has the setup and the same message in both forms.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError, RwLock};

// In the app with this crate: its Swift is what TwinPush.swift hears taps from (Cargo.toml).
use ferrotwin_notifications as _;

uniffi::setup_scaffolding!();

/// The service that delivers to a phone, whose API the server calls.
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum PushService {
    /// Apple's push notification service (iOS).
    Apns,
    /// Firebase Cloud Messaging (Android, and iOS with the `ios-fcm` feature).
    Fcm,
}

/// Where the server sends to reach this phone.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct PushToken {
    pub service: PushService,
    /// APNs' device token, in hexadecimal; FCM's registration, the Firebase installation ID (a
    /// message's `fid`).
    pub token: String,
    /// The token is for APNs' sandbox (`api.sandbox.push.apple.com`): a development build's, or
    /// the simulator's. Always false for FCM.
    pub sandbox: bool,
}

/// A message from the server.
#[derive(uniffi::Record, Clone, Debug, Default, PartialEq, Eq)]
pub struct PushMessage {
    /// FCM's message id. None from APNs, whose own iOS doesn't pass on: put one in `data`.
    pub id: Option<String>,
    /// The app's own keys: FCM's `data`; on iOS what's beside `aps`, a value that isn't text
    /// written as JSON.
    pub data: HashMap<String, String>,
    /// The notification's title and text, where there's one and the platform says. Android doesn't
    /// for a tap on a notification it showed itself (the app wasn't in front): put what the app
    /// needs in `data`.
    pub title: Option<String>,
    pub body: Option<String>,
}

/// Why there's no token.
#[derive(uniffi::Enum, Clone, Debug, PartialEq, Eq)]
pub enum PushError {
    /// This phone can't: no Google Play services (Android), a simulator that can't register (iOS),
    /// or no platform installed.
    Unavailable,
    /// The build isn't set up for push: iOS signed without the Push Notifications entitlement,
    /// Android without a Firebase project's settings (iOS's, with `ios-fcm`, are checked when the app is
    /// built).
    NotConfigured { message: String },
    /// Anything else (no network, with FCM). The message is for the log.
    Failed { message: String },
}

impl fmt::Display for PushError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PushError::Unavailable => f.write_str("no push notifications here"),
            PushError::NotConfigured { message } => write!(f, "push isn't set up: {message}"),
            PushError::Failed { message } => write!(f, "registering for push failed: {message}"),
        }
    }
}

impl std::error::Error for PushError {}

/// The time the system gives a message, handed to [`on_message`]'s handler. Finish it when the work
/// is done, within about 10 seconds; dropping it finishes it, with no new data.
pub struct PushWake {
    id: u64,
    finished: bool,
}

impl PushWake {
    /// `new_data`: the message brought something new, which iOS counts in deciding how often to
    /// wake the app.
    pub fn finish(mut self, new_data: bool) {
        self.finished = true;
        finish(self.id, new_data);
    }
}

impl Drop for PushWake {
    fn drop(&mut self) {
        if !self.finished {
            finish(self.id, false);
        }
    }
}

impl fmt::Debug for PushWake {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PushWake").field("id", &self.id).finish()
    }
}

/// The native side: ferrotwin-push's Kotlin and Swift implement it, and install it at startup.
#[uniffi::export(with_foreign)]
pub trait PushPlatform: Send + Sync {
    /// Registers, now and at each launch from here on; the answer comes through
    /// [`push_registered`] or [`push_failed`]. (Not `register`: UniFFI's C header names the
    /// method, and that's a C keyword.)
    fn register_device(&self);
    /// Stops: no more pushes, and no registering at launch.
    fn unregister_device(&self);
    /// The app is done with the message `wake_id` came with (exactly once for each).
    fn finished(&self, wake_id: u64, new_data: bool);
}

type Answer = Box<dyn FnOnce(Result<PushToken, PushError>) + Send>;
type OnToken = Arc<dyn Fn(PushToken) + Send + Sync>;
type OnOpened = Arc<dyn Fn(PushMessage) + Send + Sync>;
type OnMessage = Arc<dyn Fn(PushMessage, PushWake) + Send + Sync>;

struct Tokens {
    handle: Option<OnToken>,
    /// The last one reported in this process, and whether the handler has had it.
    last: Option<(PushToken, bool)>,
    /// The calls to [`register`] not answered yet.
    asking: Vec<Answer>,
    /// [`unregister`] was the last thing asked: a token still on its way is too late.
    unregistered: bool,
}

struct Opened {
    handle: Option<OnOpened>,
    /// Taps that came before the handler (a cold start).
    waiting: Vec<PushMessage>,
}

static PLATFORM: RwLock<Option<Arc<dyn PushPlatform>>> = RwLock::new(None);
static TOKENS: Mutex<Tokens> = Mutex::new(Tokens { handle: None, last: None, asking: Vec::new(), unregistered: false });
static OPENED: Mutex<Opened> = Mutex::new(Opened { handle: None, waiting: Vec::new() });
static MESSAGES: Mutex<Option<OnMessage>> = Mutex::new(None);

/// Called by the native adapter at startup, and by tests with a fake.
#[uniffi::export]
pub fn install_push_platform(platform: Arc<dyn PushPlatform>) {
    *PLATFORM.write().unwrap_or_else(PoisonError::into_inner) = Some(platform);
}

fn platform() -> Option<Arc<dyn PushPlatform>> {
    PLATFORM.read().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Registers this phone for the app's pushes and answers with its token, on the UI thread, never
/// before this returns. The app registers again by itself at each launch from here on, after a
/// `Failed` too, and [`on_token`] hears what comes of it. Asks the
/// user nothing: a notification shows only once they've allowed them
/// (`ferrotwin_notifications::request_permission`).
///
/// With no network, Android answers `Failed`, and iOS answers once there is one (with `ios-fcm` it may
/// be `Failed` too).
pub fn register(answer: impl FnOnce(Result<PushToken, PushError>) + Send + 'static) {
    let Some(platform) = platform() else {
        log::warn!("ferrotwin-push: no platform installed");
        ferrotwin::task::on_main(move || answer(Err(PushError::Unavailable)));
        return;
    };
    {
        let mut tokens = TOKENS.lock().unwrap_or_else(PoisonError::into_inner);
        tokens.asking.push(Box::new(answer));
        tokens.unregistered = false;
    }
    platform.register_device();
}

/// This phone's token, each time it's new to this process: after [`register`] and at each launch
/// that follows, and when the service replaces it (a restored phone, cleared data, FCM's own
/// changes). Send it to the server every time, in place of the last. On the UI thread; one that
/// came first waits for the handler. Set it in ferrotwin.toml's `start`; a second call replaces it.
pub fn on_token(handle: impl Fn(PushToken) + Send + Sync + 'static) {
    let handle: OnToken = Arc::new(handle);
    let mut tokens = TOKENS.lock().unwrap_or_else(PoisonError::into_inner);
    tokens.handle = Some(handle.clone());
    if let Some((token, told @ false)) = &mut tokens.last {
        *told = true;
        let token = token.clone();
        ferrotwin::task::on_main(move || handle(token));
    }
}

/// The user tapped a notification the server sent: with the app in front, in the background, or
/// not running. On the UI thread, after the app's start; a tap that came first waits for the
/// handler. Set it in ferrotwin.toml's `start`; a second call replaces it.
pub fn on_opened(handle: impl Fn(PushMessage) + Send + Sync + 'static) {
    let handle: OnOpened = Arc::new(handle);
    let mut opened = OPENED.lock().unwrap_or_else(PoisonError::into_inner);
    opened.handle = Some(handle.clone());
    for message in std::mem::take(&mut opened.waiting) {
        let handle = handle.clone();
        ferrotwin::task::on_main(move || handle(message));
    }
}

/// A message reached the app's code: any message with the app in front, and with it in the
/// background (or not running) one that's data: FCM's without a `notification`, APNs' with
/// `content-available`. Best effort, by the platform's rules: iOS holds these back, and neither
/// platform delivers them to an app the user has stopped.
///
/// **On a thread of its own, not the UI thread**: there may be no screen. It may update a
/// screen's model if one exists (`…Model::shared().update(…)`). Set it in ferrotwin.toml's
/// `start`; a message with no handler set is dropped. A second call replaces it.
pub fn on_message(handle: impl Fn(PushMessage, PushWake) + Send + Sync + 'static) {
    *MESSAGES.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(handle));
}

/// Stops the app's pushes to this phone, and registering at launch (a user who signs out). Tell
/// the server too: its token no longer works. With no network Android tells Firebase at a later
/// launch, and until then the server's messages still arrive. A [`register`] still waiting is answered `Failed`.
pub fn unregister() {
    let asking = {
        let mut tokens = TOKENS.lock().unwrap_or_else(PoisonError::into_inner);
        // The next one is new, even if the service gives the same.
        tokens.last = None;
        tokens.unregistered = true;
        std::mem::take(&mut tokens.asking)
    };
    answer_all(asking, &Err(PushError::Failed { message: "unregistered".into() }));
    if let Some(platform) = platform() {
        platform.unregister_device();
    }
}

/// The native adapter, with the token: an answer to [`PushPlatform::register_device`], a launch's, or a
/// replacement.
#[uniffi::export]
pub fn push_registered(token: PushToken) {
    let mut tokens = TOKENS.lock().unwrap_or_else(PoisonError::into_inner);
    if tokens.unregistered {
        return;
    }
    let asking = std::mem::take(&mut tokens.asking);
    // A platform reports one token more than once (each launch, each register): only a new one is news.
    if tokens.last.as_ref().is_none_or(|(last, _)| *last != token) {
        let handle = tokens.handle.clone();
        tokens.last = Some((token.clone(), handle.is_some()));
        if let Some(handle) = handle {
            let token = token.clone();
            ferrotwin::task::on_main(move || handle(token));
        }
    }
    drop(tokens);
    answer_all(asking, &Ok(token));
}

/// The native adapter, when registering failed: at the app's [`register`], or at a launch, which
/// only the log hears.
#[uniffi::export]
pub fn push_failed(error: PushError) {
    log::warn!("ferrotwin-push: {error}");
    let asking = std::mem::take(&mut TOKENS.lock().unwrap_or_else(PoisonError::into_inner).asking);
    answer_all(asking, &Err(error));
}

fn answer_all(asking: Vec<Answer>, result: &Result<PushToken, PushError>) {
    for answer in asking {
        let result = result.clone();
        ferrotwin::task::on_main(move || answer(result));
    }
}

/// The native adapter, when the user taps a remote notification.
#[uniffi::export]
pub fn push_opened(message: PushMessage) {
    let mut opened = OPENED.lock().unwrap_or_else(PoisonError::into_inner);
    match opened.handle.clone() {
        Some(handle) => ferrotwin::task::on_main(move || handle(message)),
        None => opened.waiting.push(message),
    }
}

/// The native adapter, with a message for the app's code, after the app's start; it hears
/// [`PushPlatform::finished`] with `wake_id` when the app is done.
#[uniffi::export]
pub fn push_received(message: PushMessage, wake_id: u64) {
    let handle = MESSAGES.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let Some(handle) = handle else {
        log::debug!("ferrotwin-push: a message, and no on_message to hear it");
        return finish(wake_id, false);
    };
    // The wake is made on its thread: if there's no thread, there's none to drop.
    let spawned = std::thread::Builder::new()
        .name("ferrotwin-push message".into())
        .spawn(move || handle(message, PushWake { id: wake_id, finished: false }));
    if let Err(e) = spawned {
        log::error!("ferrotwin-push: no thread for a message: {e}");
        finish(wake_id, false);
    }
}

fn finish(wake_id: u64, new_data: bool) {
    if let Some(platform) = platform() {
        platform.finished(wake_id, new_data);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    /// The platform, the handlers and the UI thread's queue are global: one test at a time.
    static SERIAL: Mutex<()> = Mutex::new(());

    /// A phone that registers when the test says.
    #[derive(Default)]
    struct Phone {
        calls: Mutex<Vec<&'static str>>,
        finished: Mutex<Vec<(u64, bool)>>,
    }

    impl PushPlatform for Phone {
        fn register_device(&self) {
            self.calls.lock().unwrap().push("register");
        }
        fn unregister_device(&self) {
            self.calls.lock().unwrap().push("unregister");
        }
        fn finished(&self, wake_id: u64, new_data: bool) {
            self.finished.lock().unwrap().push((wake_id, new_data));
        }
    }

    fn phone() -> Arc<Phone> {
        let phone = Arc::new(Phone::default());
        install_push_platform(phone.clone());
        *TOKENS.lock().unwrap_or_else(PoisonError::into_inner) = Tokens { handle: None, last: None, asking: Vec::new(), unregistered: false };
        *OPENED.lock().unwrap_or_else(PoisonError::into_inner) = Opened { handle: None, waiting: Vec::new() };
        *MESSAGES.lock().unwrap_or_else(PoisonError::into_inner) = None;
        ferrotwin::task::settle();
        phone
    }

    fn token(text: &str) -> PushToken {
        PushToken { service: PushService::Fcm, token: text.into(), sandbox: false }
    }

    fn message(order: &str) -> PushMessage {
        PushMessage { data: HashMap::from([("order".to_owned(), order.to_owned())]), ..PushMessage::default() }
    }

    fn finished(phone: &Phone, count: usize) -> Vec<(u64, bool)> {
        for _ in 0..200 {
            let finished = phone.finished.lock().unwrap().clone();
            if finished.len() >= count {
                return finished;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("{count} messages never finished: {:?}", phone.finished.lock().unwrap());
    }

    type Seen<T> = Arc<Mutex<Vec<T>>>;

    #[test]
    fn every_register_is_answered_once_on_the_ui_thread() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let phone = phone();
        let seen: Seen<(u8, Result<PushToken, PushError>, std::thread::ThreadId)> = Seen::default();
        for n in [1, 2] {
            let seen = seen.clone();
            register(move |result| seen.lock().unwrap().push((n, result, std::thread::current().id())));
        }
        assert_eq!(*phone.calls.lock().unwrap(), ["register", "register"]);
        // FCM's service tells on a thread of its own, once for both calls.
        std::thread::spawn(|| push_registered(token("a"))).join().unwrap();
        assert!(seen.lock().unwrap().is_empty(), "on the UI thread's turn");
        ferrotwin::task::settle();
        let main = std::thread::current().id();
        assert_eq!(*seen.lock().unwrap(), [(1, Ok(token("a")), main), (2, Ok(token("a")), main)]);
        // Told again, there's no one left to answer.
        push_registered(token("a"));
        ferrotwin::task::settle();
        assert_eq!(seen.lock().unwrap().len(), 2);
    }

    #[test]
    fn a_register_that_cannot_work_says_why() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        phone();
        let seen: Seen<PushError> = Seen::default();
        let ask = || {
            let seen = seen.clone();
            register(move |result| seen.lock().unwrap().push(result.unwrap_err()));
        };
        let error = PushError::NotConfigured { message: "no entitlement".into() };
        ask();
        push_failed(error.clone());
        ask();
        unregister();
        PLATFORM.write().unwrap_or_else(PoisonError::into_inner).take();
        ask();
        assert!(seen.lock().unwrap().is_empty(), "never before register returns");
        ferrotwin::task::settle();
        assert_eq!(*seen.lock().unwrap(), [error, PushError::Failed { message: "unregistered".into() }, PushError::Unavailable]);
        // A launch's failure: nobody asked, nobody's told.
        push_failed(PushError::Unavailable);
        ferrotwin::task::settle();
        assert_eq!(seen.lock().unwrap().len(), 3);
    }

    #[test]
    fn on_token_hears_each_new_token_once() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        phone();
        let seen: Seen<String> = Seen::default();
        // A launch's token, before the app's start has set the handler.
        push_registered(token("a"));
        let tokens = seen.clone();
        on_token(move |token| tokens.lock().unwrap().push(token.token));
        assert!(seen.lock().unwrap().is_empty(), "never before on_token returns");
        ferrotwin::task::settle();
        assert_eq!(*seen.lock().unwrap(), ["a"]);
        push_registered(token("a"));
        push_registered(token("b"));
        ferrotwin::task::settle();
        assert_eq!(*seen.lock().unwrap(), ["a", "b"], "the same again isn't news");
        // Signed out: one still on its way is too late.
        unregister();
        push_registered(token("c"));
        ferrotwin::task::settle();
        assert_eq!(*seen.lock().unwrap(), ["a", "b"], "nothing after unregister");
        // And in again: the server has forgotten it, so the same one is news.
        register(|_| {});
        push_registered(token("b"));
        ferrotwin::task::settle();
        assert_eq!(*seen.lock().unwrap(), ["a", "b", "b"]);
    }

    #[test]
    fn a_tap_waits_for_its_handler() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        phone();
        let seen: Seen<PushMessage> = Seen::default();
        push_opened(message("1"));
        let taps = seen.clone();
        on_opened(move |message| taps.lock().unwrap().push(message));
        std::thread::spawn(|| push_opened(message("2"))).join().unwrap();
        assert!(seen.lock().unwrap().is_empty());
        ferrotwin::task::settle();
        assert_eq!(*seen.lock().unwrap(), [message("1"), message("2")]);
    }

    #[test]
    fn a_message_runs_on_a_thread_of_its_own_and_always_finishes() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let phone = phone();
        // No handler: done at once.
        push_received(message("0"), 1);
        assert_eq!(finished(&phone, 1), [(1, false)]);

        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        on_message(move |message, wake| {
            let thread = std::thread::current().name().map(str::to_owned);
            tx.lock().unwrap().send((message.clone(), thread)).unwrap();
            // The second is dropped unfinished.
            if message.data["order"] == "1" {
                wake.finish(true);
            }
        });
        push_received(message("1"), 2);
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), (message("1"), Some("ferrotwin-push message".into())));
        assert_eq!(finished(&phone, 2)[1], (2, true));
        push_received(message("2"), 3);
        assert_eq!(finished(&phone, 3)[2], (3, false));

        // A handler that panics still gives the platform its answer.
        on_message(|_, _wake| panic!("the app's bug"));
        push_received(message("3"), 4);
        assert_eq!(finished(&phone, 4)[3], (4, false));
    }
}
