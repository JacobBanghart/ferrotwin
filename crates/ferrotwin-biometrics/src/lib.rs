//! Ask that the phone's owner is there, before something sensitive: Face ID, Touch ID, a
//! fingerprint or face unlock, and the phone's PIN or passcode if the app allows it. The system
//! shows its own prompt; the app learns how it ended, never anything about the face or finger.
//!
//! ```ignore
//! let request = BiometricRequest { allow_device_credential: true, ..BiometricRequest::new("Show your card") };
//! ferrotwin_biometrics::authenticate(request, |result| match result {
//!     Ok(()) => …,                              // the owner
//!     Err(BiometricError::Cancelled) => {}      // stay locked; they can tap again
//!     Err(e) => …,
//! });
//! ```
//!
//! **This is a presence check, not encryption.** A pass says that someone who can unlock this phone
//! is holding it. What must be unreadable to anyone else has to be encrypted too.
//!
//! The answer comes on the UI thread and outside any action, never before [`authenticate`] returns.
//! One prompt at a time: a second call while one shows is [`BiometricError::Busy`]. Every prompt is
//! answered once.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};

uniffi::setup_scaffolding!();

/// What a phone recognizes its owner by.
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum BiometricKind {
    /// Face ID, or a face unlock.
    Face,
    /// Touch ID, or a fingerprint.
    Fingerprint,
    Iris,
    /// Optic ID.
    Optic,
}

/// What [`authenticate`] could do now.
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum BiometricAvailability {
    Ready,
    /// The phone can, but no face or finger is set up (and, with the device credential allowed, no
    /// PIN or passcode either).
    NotEnrolled,
    /// iOS: too many tries that didn't match, so the phone wants its passcode first. Android says
    /// `Ready`, and [`authenticate`] answers [`BiometricError::LockedOut`].
    LockedOut,
    /// iOS: the person refused this app Face ID, at its first prompt or in Settings.
    Denied,
    /// No sensor, or none that works now.
    Unavailable,
}

/// What the prompt says and accepts. [`BiometricRequest::new`] has the usual answers.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct BiometricRequest {
    /// Why, in the app's words ("Show your card"): the prompt's text on iOS (Touch ID and the
    /// passcode show it, Face ID only once a try didn't match), its subtitle on Android. Never
    /// blank.
    pub reason: String,
    /// Android's title. `None`, or blank: the app's name. iOS writes its own.
    pub title: Option<String>,
    /// The button that gives up. `None`, or blank: the system's "Cancel", in the phone's language.
    /// Android has no such button when the device credential is allowed.
    pub cancel_label: Option<String>,
    /// The phone's PIN, pattern or passcode passes too.
    pub allow_device_credential: bool,
}

impl BiometricRequest {
    /// Biometrics only, with the system's own words around `reason`.
    pub fn new(reason: impl Into<String>) -> Self {
        BiometricRequest { reason: reason.into(), title: None, cancel_label: None, allow_device_credential: false }
    }
}

/// Why the prompt didn't pass.
#[derive(uniffi::Enum, Clone, Debug, PartialEq, Eq)]
pub enum BiometricError {
    /// The person gave up, or the system did: the app left the screen, a call came in.
    Cancelled,
    /// iOS: it stopped offering tries without a match. Android keeps its prompt up until
    /// [`BiometricError::LockedOut`].
    NotRecognized,
    /// As [`BiometricAvailability::NotEnrolled`].
    NotEnrolled,
    /// Too many tries that didn't match: biometrics are off for a while, or until the phone is
    /// unlocked with its PIN or passcode.
    LockedOut,
    /// iOS: the person refused this app Face ID.
    Denied,
    /// As [`BiometricAvailability::Unavailable`], or no platform installed (a host test).
    Unavailable,
    /// A prompt is showing already.
    Busy,
    /// Something else, in the platform's words for the log.
    Failed { message: String },
}

impl std::fmt::Display for BiometricError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BiometricError::Cancelled => f.write_str("cancelled"),
            BiometricError::NotRecognized => f.write_str("not recognized"),
            BiometricError::NotEnrolled => f.write_str("no biometrics are set up on this phone"),
            BiometricError::LockedOut => f.write_str("locked after too many tries"),
            BiometricError::Denied => f.write_str("the app may not use Face ID"),
            BiometricError::Unavailable => f.write_str("this phone has no biometrics"),
            BiometricError::Busy => f.write_str("a prompt is showing already"),
            BiometricError::Failed { message } => write!(f, "the prompt failed: {message}"),
        }
    }
}

impl std::error::Error for BiometricError {}

/// The native side: ferrotwin-biometrics' Kotlin and Swift implement it, and install it at startup.
#[uniffi::export(with_foreign)]
pub trait BiometricsPlatform: Send + Sync {
    fn availability(&self, allow_device_credential: bool) -> BiometricAvailability;
    fn kind(&self) -> Option<BiometricKind>;
    /// Shows the prompt; how it ended comes back through [`biometrics_finished`] with `id`, once.
    fn authenticate(&self, id: u64, request: BiometricRequest);
}

type Answer = Box<dyn FnOnce(Result<(), BiometricError>) + Send>;

static PLATFORM: RwLock<Option<Arc<dyn BiometricsPlatform>>> = RwLock::new(None);
/// The prompt that's showing, and what waits for it.
static ASKING: Mutex<Option<(u64, Answer)>> = Mutex::new(None);
static NEXT: AtomicU64 = AtomicU64::new(1);

/// Called by the native adapter at startup, and by tests with a fake.
#[uniffi::export]
pub fn install_biometrics_platform(platform: Arc<dyn BiometricsPlatform>) {
    *PLATFORM.write().unwrap_or_else(PoisonError::into_inner) = Some(platform);
}

fn platform() -> Option<Arc<dyn BiometricsPlatform>> {
    PLATFORM.read().unwrap_or_else(PoisonError::into_inner).clone()
}

/// What [`authenticate`] could do now, with the same `allow_device_credential`. Never prompts, and
/// quick enough for the UI thread. It changes behind the app's back (in Settings): ask again when
/// the app comes back.
pub fn availability(allow_device_credential: bool) -> BiometricAvailability {
    platform().map_or(BiometricAvailability::Unavailable, |p| p.availability(allow_device_credential))
}

/// What the phone recognizes its owner by, for a button's label ("Use Face ID"). `None`: it has
/// none, or it's an Android phone with several, which doesn't say which one it'll use; say
/// "biometrics". What the phone has, whether or not it's set up: [`availability`] says that.
pub fn kind() -> Option<BiometricKind> {
    platform().and_then(|p| p.kind())
}

/// Shows the system's prompt; `answer` gets how it ended, on the UI thread and outside any action,
/// never before this returns. Ask from the app's action, with the app on screen: the system cancels
/// the prompt when the app leaves it (before Android 11, the PIN screen waits for them instead). On
/// Android it stays up while the activity is made again (a rotation, dark mode). If the system ends
/// the app under it, nothing answers. Don't ask again from [`BiometricError::Cancelled`] itself:
/// the person just said no, and the last prompt may not be quite gone.
pub fn authenticate(request: BiometricRequest, answer: impl FnOnce(Result<(), BiometricError>) + Send + 'static) {
    let refuse = |error, answer: Answer| ferrotwin::task::on_main(move || answer(Err(error)));
    let answer: Answer = Box::new(answer);
    if request.reason.trim().is_empty() {
        // iOS ends an app that gives none.
        return refuse(BiometricError::Failed { message: "the request has no reason".into() }, answer);
    }
    let Some(platform) = platform() else {
        log::warn!("ferrotwin-biometrics: no platform installed");
        return refuse(BiometricError::Unavailable, answer);
    };
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    {
        let mut asking = ASKING.lock().unwrap_or_else(PoisonError::into_inner);
        if asking.is_some() {
            drop(asking);
            return refuse(BiometricError::Busy, answer);
        }
        *asking = Some((id, answer));
    }
    let said = |text: &Option<String>| text.clone().filter(|t| !t.trim().is_empty());
    platform.authenticate(id, BiometricRequest { title: said(&request.title), cancel_label: said(&request.cancel_label), ..request });
}

/// The native adapter, when the prompt `id` is gone: no error is a pass. A second answer to the
/// same prompt is dropped.
#[uniffi::export]
pub fn biometrics_finished(id: u64, error: Option<BiometricError>) {
    let answer = {
        let mut asking = ASKING.lock().unwrap_or_else(PoisonError::into_inner);
        asking.take_if(|(asked, _)| *asked == id)
    };
    if let Some((_, answer)) = answer {
        ferrotwin::task::on_main(move || answer(error.map_or(Ok(()), Err)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The platform is global: one test at a time.
    static SERIAL: Mutex<()> = Mutex::new(());

    /// A phone whose prompts stay up until the test answers them.
    #[derive(Default)]
    struct Phone(Mutex<Vec<(u64, BiometricRequest)>>);
    impl BiometricsPlatform for Phone {
        fn availability(&self, allow_device_credential: bool) -> BiometricAvailability {
            if allow_device_credential { BiometricAvailability::Ready } else { BiometricAvailability::NotEnrolled }
        }
        fn kind(&self) -> Option<BiometricKind> {
            Some(BiometricKind::Fingerprint)
        }
        fn authenticate(&self, id: u64, request: BiometricRequest) {
            self.0.lock().unwrap().push((id, request));
        }
    }

    impl Phone {
        fn installed() -> Arc<Phone> {
            let phone = Arc::new(Phone::default());
            install_biometrics_platform(phone.clone());
            phone
        }
        fn shown(&self) -> Vec<(u64, BiometricRequest)> {
            self.0.lock().unwrap().clone()
        }
    }

    type Seen = Arc<Mutex<Vec<Result<(), BiometricError>>>>;

    fn ask(request: BiometricRequest, seen: &Seen) {
        let seen = seen.clone();
        authenticate(request, move |result| seen.lock().unwrap().push(result));
    }

    /// What was answered so far, after the UI thread's queue ran.
    fn answered(seen: &Seen) -> Vec<Result<(), BiometricError>> {
        ferrotwin::task::settle();
        std::mem::take(&mut *seen.lock().unwrap())
    }

    #[test]
    fn a_prompt_is_answered_once_after_the_action() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let (phone, seen) = (Phone::installed(), Seen::default());
        ask(BiometricRequest::new("Show your card"), &seen);
        let (id, request) = phone.shown().remove(0);
        assert_eq!(request, BiometricRequest { reason: "Show your card".into(), title: None, cancel_label: None, allow_device_credential: false });

        biometrics_finished(id, None);
        assert!(seen.lock().unwrap().is_empty(), "the answer waits for the action to end");
        assert_eq!(answered(&seen), [Ok(())]);
        biometrics_finished(id, Some(BiometricError::Cancelled));
        assert_eq!(answered(&seen), [], "a second answer to the same prompt");

        ask(BiometricRequest::new("Again"), &seen);
        let (next, _) = phone.shown().remove(1);
        biometrics_finished(id, None);
        assert_eq!(answered(&seen), [], "an old prompt's answer never passes a new one");
        // From a thread of the platform's, as iOS answers.
        std::thread::spawn(move || biometrics_finished(next, Some(BiometricError::Cancelled))).join().unwrap();
        assert_eq!(answered(&seen), [Err(BiometricError::Cancelled)]);
    }

    #[test]
    fn a_second_prompt_while_one_shows_is_busy() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let (phone, seen) = (Phone::installed(), Seen::default());
        ask(BiometricRequest::new("One"), &seen);
        ask(BiometricRequest::new("Two"), &seen);
        assert_eq!(answered(&seen), [Err(BiometricError::Busy)]);
        assert_eq!(phone.shown().len(), 1, "one prompt");
        biometrics_finished(phone.shown()[0].0, None);
        assert_eq!(answered(&seen), [Ok(())], "the first keeps its answer");
    }

    /// A platform that answers inside the call, and an answer that asks again.
    #[test]
    fn an_answer_may_ask_again() {
        struct Quick;
        impl BiometricsPlatform for Quick {
            fn availability(&self, _: bool) -> BiometricAvailability {
                BiometricAvailability::Ready
            }
            fn kind(&self) -> Option<BiometricKind> {
                None
            }
            fn authenticate(&self, id: u64, request: BiometricRequest) {
                biometrics_finished(id, (!request.allow_device_credential).then_some(BiometricError::LockedOut));
            }
        }
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        install_biometrics_platform(Arc::new(Quick));
        let seen = Seen::default();
        let again = seen.clone();
        authenticate(BiometricRequest::new("Unlock"), move |result| {
            again.lock().unwrap().push(result);
            ask(BiometricRequest { allow_device_credential: true, ..BiometricRequest::new("Unlock") }, &again);
        });
        assert_eq!(answered(&seen), [Err(BiometricError::LockedOut), Ok(())]);
    }

    #[test]
    fn a_blank_reason_never_reaches_the_phone_and_blank_labels_are_the_systems() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let (phone, seen) = (Phone::installed(), Seen::default());
        ask(BiometricRequest::new(" "), &seen);
        assert!(matches!(&answered(&seen)[..], [Err(BiometricError::Failed { .. })]));
        assert!(phone.shown().is_empty());

        let blank = BiometricRequest { title: Some(" ".into()), cancel_label: Some(String::new()), ..BiometricRequest::new("Unlock") };
        ask(blank, &seen);
        let (id, request) = phone.shown().remove(0);
        assert_eq!(request, BiometricRequest::new("Unlock"));
        biometrics_finished(id, None);
        assert_eq!(answered(&seen), [Ok(())]);
    }

    #[test]
    fn what_the_phone_has_and_none_without_a_platform() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let _phone = Phone::installed();
        assert_eq!((availability(false), availability(true)), (BiometricAvailability::NotEnrolled, BiometricAvailability::Ready));
        assert_eq!(kind(), Some(BiometricKind::Fingerprint));

        *PLATFORM.write().unwrap() = None;
        let seen = Seen::default();
        ask(BiometricRequest::new("Unlock"), &seen);
        assert_eq!(answered(&seen), [Err(BiometricError::Unavailable)]);
        assert_eq!((availability(true), kind()), (BiometricAvailability::Unavailable, None));
    }
}
