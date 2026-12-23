//! Sign in with Apple, on iOS: the system's own sheet, for the Apple Account on the phone. The app
//! gets an identity token, which its server verifies. There's Apple's button for a screen too,
//! `Native("TwinAppleButton", tap: sign_in_with_apple)`.
//!
//! ```ignore
//! ferrotwin_auth_apple::sign_in(&AppleRequest::default(), |result| {
//!     AccountModel::shared().update(|s| match result {
//!         // The name comes this once: it goes to the server with the token.
//!         Ok(who) => s.send_to_our_server(who),
//!         Err(AppleError::Cancelled) => {}
//!         Err(e) => s.problem = e.to_string(),
//!     });
//! });
//! ```
//!
//! Apple has no sign-in for Android apps: there every sign-in is [`AppleError::Unavailable`], and the
//! button shows nothing.
//!
//! Nothing here outlives the process, and nothing is checked: whoever trusts the token verifies it.

use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use sha2::{Digest, Sha256};

uniffi::setup_scaffolding!();

/// What to ask Apple for. By default the email address and the name, without a nonce.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppleRequest {
    /// Their email address, or one of Apple's that forwards to it: they choose.
    pub email: bool,
    /// Their name, which they can change first.
    pub full_name: bool,
    /// A value from the app's server, as it is: this crate hashes it. Apple gets its SHA-256 in
    /// lowercase hex, and that's what comes back in the identity token (`nonce`).
    /// (ferrotwin-auth-google's goes to Google unhashed.)
    pub nonce: Option<String>,
}

impl Default for AppleRequest {
    fn default() -> Self {
        AppleRequest { email: true, full_name: true, nonce: None }
    }
}

/// Who signed in. Printing one with `{:?}` doesn't show the token or the code.
#[derive(uniffi::Record, Clone, PartialEq, Eq)]
pub struct AppleCredential {
    /// The account, the same on every phone, for every app of the developer team. To keep, for
    /// [`state`].
    pub user: String,
    /// A JWT for the app's server to verify: signed by Apple, for the app's bundle ID, and not over.
    pub identity_token: String,
    /// For the app's server to get a refresh token from Apple with, once, within five minutes: what
    /// it revokes when they delete their account.
    pub authorization_code: String,
    /// To show. Here only the first time they sign in to the app, if asked for; the server takes it
    /// from the token, where it is every time.
    pub email: Option<String>,
    /// The names come only the first time they sign in to the app, ever, if asked for: the app that
    /// loses them can't ask again.
    pub given_name: Option<String>,
    pub family_name: Option<String>,
    /// The whole name, in the order the phone's language has it.
    pub full_name: Option<String>,
}

impl fmt::Debug for AppleCredential {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppleCredential")
            .field("user", &self.user)
            .field("identity_token", &"…")
            .field("authorization_code", &"…")
            .field("email", &self.email)
            .field("given_name", &self.given_name)
            .field("family_name", &self.family_name)
            .field("full_name", &self.full_name)
            .finish()
    }
}

/// Why nobody signed in.
#[derive(uniffi::Enum, Clone, Debug, PartialEq, Eq)]
pub enum AppleError {
    /// The person closed the sheet.
    Cancelled,
    /// A sign-in is under way; that one keeps its answer.
    Busy,
    /// Android, no screen in front to show the sheet from, or no platform installed (a host test
    /// without a fake).
    Unavailable,
    /// Anything else. iOS says little: no Apple Account on the phone (it has told the person so
    /// itself), no connection, and an app signed without the entitlement read alike. The message is
    /// for the log.
    Failed { message: String },
}

impl fmt::Display for AppleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AppleError::Cancelled => f.write_str("cancelled"),
            AppleError::Busy => f.write_str("a sign-in is under way already"),
            AppleError::Unavailable => f.write_str("no Sign in with Apple here"),
            AppleError::Failed { message } => write!(f, "signing in failed: {message}"),
        }
    }
}

impl std::error::Error for AppleError {}

/// What the phone knows of an account that signed in to the app with Apple.
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppleState {
    /// Still signed in.
    Authorized,
    /// They stopped using Apple with this app, in the phone's settings: sign them out.
    Revoked,
    /// Not someone who signed in to the app with the Apple Account that's on this phone: sign them
    /// out.
    NotFound,
    /// The app moved to another developer team, where the account has another `user`: the server
    /// asks Apple which.
    Transferred,
    /// Can't tell: Android, no Apple Account on the phone, no platform installed, an empty `user`, or
    /// the phone didn't say. Not a reason to sign anyone out.
    Unavailable,
}

/// The native side, on iOS alone: ferrotwin-auth-apple's Swift implements it, and installs it at startup.
#[uniffi::export(with_foreign)]
pub trait ApplePlatform: Send + Sync {
    /// Shows the system's sheet. Answers through [`apple_signed_in`] or [`apple_failed`] with `id`,
    /// exactly once.
    fn sign_in(&self, id: u64, email: bool, full_name: bool, hashed_nonce: Option<String>);
    /// Answers through [`apple_state_is`] with `id`, exactly once.
    fn state(&self, id: u64, user: String);
}

type Answer = Box<dyn FnOnce(Result<AppleCredential, AppleError>) + Send>;
type StateAnswer = Box<dyn FnOnce(AppleState) + Send>;

struct Revoked {
    handler: Option<Arc<dyn Fn() + Send + Sync>>,
    /// The system said so before there was a handler: it hears when it's set.
    waiting: bool,
}

static PLATFORM: RwLock<Option<Arc<dyn ApplePlatform>>> = RwLock::new(None);
/// The sheet that's up, and who asked.
static ASKING: Mutex<Option<(u64, Answer)>> = Mutex::new(None);
static STATES: Mutex<Option<HashMap<u64, StateAnswer>>> = Mutex::new(None);
static REVOKED: Mutex<Revoked> = Mutex::new(Revoked { handler: None, waiting: false });
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// Called by the native adapter at startup, and by tests with a fake.
#[uniffi::export]
pub fn install_apple_platform(platform: Arc<dyn ApplePlatform>) {
    *PLATFORM.write().unwrap_or_else(PoisonError::into_inner) = Some(platform);
}

fn platform() -> Option<Arc<dyn ApplePlatform>> {
    PLATFORM.read().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Has the person sign in with the Apple Account on the phone, in the system's sheet: Face ID, Touch
/// ID or the account's password. `answer` gets who it is on the UI thread, outside any action, never
/// before this returns.
///
/// One at a time: a second is [`AppleError::Busy`] until the first has its answer. If the system ends
/// the app meanwhile, the sign-in is over and nothing answers; the person taps again.
pub fn sign_in(request: &AppleRequest, answer: impl FnOnce(Result<AppleCredential, AppleError>) + Send + 'static) {
    let refuse = |error: AppleError, answer: Answer| {
        log::warn!("ferrotwin-auth-apple: {error}");
        ferrotwin::task::on_main(move || answer(Err(error)));
    };
    let answer: Answer = Box::new(answer);
    // A server that sent nothing would find the hash of nothing, and take it for its own.
    if request.nonce.as_deref() == Some("") {
        return refuse(AppleError::Failed { message: "the nonce is empty".into() }, answer);
    }
    let Some(platform) = platform() else {
        return refuse(AppleError::Unavailable, answer);
    };
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    {
        let mut asking = ASKING.lock().unwrap_or_else(PoisonError::into_inner);
        if asking.is_some() {
            drop(asking);
            return refuse(AppleError::Busy, answer);
        }
        *asking = Some((id, answer));
    }
    platform.sign_in(id, request.email, request.full_name, request.nonce.as_deref().map(hashed));
}

/// Whether `user` (an [`AppleCredential`]'s) is still signed in to the app with Apple, as this phone
/// knows it: to ask when the app starts, and quick, without the network. `answer` gets it on the UI
/// thread, outside any action, never before this returns.
pub fn state(user: &str, answer: impl FnOnce(AppleState) + Send + 'static) {
    let known = match platform() {
        None => AppleState::Unavailable,
        // Nobody was asked about: an app that lost whom it was doesn't sign them out for that.
        Some(_) if user.is_empty() => AppleState::Unavailable,
        Some(platform) => {
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            STATES.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default().insert(id, Box::new(answer));
            return platform.state(id, user.to_owned());
        }
    };
    ferrotwin::task::on_main(move || answer(known));
}

/// Has `handler` run, on the UI thread, when the person stops using Apple with this app while it's
/// running: ask [`state`] then, and sign them out. Set in the app's `start`; the last one set is the
/// one that runs. When the app wasn't running, [`state`] at its next start says so.
pub fn on_revoked(handler: impl Fn() + Send + Sync + 'static) {
    let mut revoked = REVOKED.lock().unwrap_or_else(PoisonError::into_inner);
    revoked.handler = Some(Arc::new(handler));
    if std::mem::take(&mut revoked.waiting) {
        drop(revoked);
        apple_revoked();
    }
}

/// The native adapter, with who signed in.
#[uniffi::export]
pub fn apple_signed_in(id: u64, credential: AppleCredential) {
    if [&credential.user, &credential.identity_token, &credential.authorization_code].iter().any(|text| text.is_empty()) {
        return finish(id, Err(AppleError::Failed { message: "Apple's answer has no account, no identity token or no authorization code".into() }));
    }
    let said = |text: Option<String>| text.filter(|text| !text.trim().is_empty());
    finish(
        id,
        Ok(AppleCredential {
            email: said(credential.email),
            given_name: said(credential.given_name),
            family_name: said(credential.family_name),
            full_name: said(credential.full_name),
            ..credential
        }),
    );
}

/// The native adapter, when the sheet closed without anyone, or couldn't show.
#[uniffi::export]
pub fn apple_failed(id: u64, error: AppleError) {
    finish(id, Err(error));
}

fn finish(id: u64, result: Result<AppleCredential, AppleError>) {
    let asking = ASKING.lock().unwrap_or_else(PoisonError::into_inner).take_if(|(asked, _)| *asked == id);
    match asking {
        Some((_, answer)) => ferrotwin::task::on_main(move || answer(result)),
        None => log::warn!("ferrotwin-auth-apple: an answer for sign-in {id}, which isn't waiting for one"),
    }
}

/// The native adapter, with what the phone knows.
#[uniffi::export]
pub fn apple_state_is(id: u64, state: AppleState) {
    let asked = STATES.lock().unwrap_or_else(PoisonError::into_inner).as_mut().and_then(|asked| asked.remove(&id));
    match asked {
        Some(answer) => ferrotwin::task::on_main(move || answer(state)),
        None => log::warn!("ferrotwin-auth-apple: a state for question {id}, which isn't waiting for one"),
    }
}

/// The native adapter, when the system says that someone stopped using Apple with the app.
#[uniffi::export]
pub fn apple_revoked() {
    let mut revoked = REVOKED.lock().unwrap_or_else(PoisonError::into_inner);
    match revoked.handler.clone() {
        Some(handler) => ferrotwin::task::on_main(move || handler()),
        None => revoked.waiting = true,
    }
}

fn hashed(nonce: &str) -> String {
    Sha256::digest(nonce.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The platform is the process's: one test at a time.
    static SERIAL: Mutex<()> = Mutex::new(());

    /// A phone whose sheet stays up until the test answers.
    #[derive(Default)]
    struct Phone {
        sheets: Mutex<Vec<(u64, bool, bool, Option<String>)>>,
        states: Mutex<Vec<(u64, String)>>,
    }

    impl ApplePlatform for Phone {
        fn sign_in(&self, id: u64, email: bool, full_name: bool, hashed_nonce: Option<String>) {
            self.sheets.lock().unwrap().push((id, email, full_name, hashed_nonce));
        }
        fn state(&self, id: u64, user: String) {
            self.states.lock().unwrap().push((id, user));
        }
    }

    fn phone() -> Arc<Phone> {
        let phone = Arc::new(Phone::default());
        install_apple_platform(phone.clone());
        ASKING.lock().unwrap_or_else(PoisonError::into_inner).take();
        phone
    }

    fn ada() -> AppleCredential {
        AppleCredential {
            user: "001.ada".into(),
            identity_token: "token".into(),
            authorization_code: "code".into(),
            email: Some("ada@privaterelay.appleid.com".into()),
            given_name: Some("Ada".into()),
            family_name: Some("Lovelace".into()),
            full_name: Some("Ada Lovelace".into()),
        }
    }

    type Got<T> = Arc<Mutex<Vec<T>>>;

    fn asking(request: &AppleRequest) -> Got<Result<AppleCredential, AppleError>> {
        let got = Got::default();
        let seen = got.clone();
        sign_in(request, move |result| seen.lock().unwrap().push(result));
        assert!(got.lock().unwrap().is_empty(), "never before it returns");
        got
    }

    fn asking_state(user: &str) -> Got<AppleState> {
        let got = Got::default();
        let seen = got.clone();
        state(user, move |state| seen.lock().unwrap().push(state));
        assert!(got.lock().unwrap().is_empty(), "never before it returns");
        got
    }

    /// The one answer there is.
    fn one<T: Clone>(got: &Got<T>) -> T {
        ferrotwin::task::settle();
        let got = got.lock().unwrap();
        assert_eq!(got.len(), 1);
        got[0].clone()
    }

    #[test]
    fn someone_signs_in() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let phone = phone();
        let got = asking(&AppleRequest::default());
        let (id, email, full_name, nonce) = phone.sheets.lock().unwrap()[0].clone();
        assert_eq!((email, full_name, nonce), (true, true, None));
        apple_signed_in(id, ada());
        assert!(got.lock().unwrap().is_empty(), "on the UI thread, later");
        assert_eq!(one(&got), Ok(ada()));

        // Every time but the first, Apple's names are there and empty.
        let got = asking(&AppleRequest { email: false, full_name: false, nonce: None });
        let (id, email, full_name, _) = phone.sheets.lock().unwrap()[1].clone();
        assert!(!email && !full_name);
        apple_signed_in(id, AppleCredential { email: None, given_name: Some(String::new()), family_name: None, full_name: Some(" ".into()), ..ada() });
        assert_eq!(one(&got), Ok(AppleCredential { email: None, given_name: None, family_name: None, full_name: None, ..ada() }));
    }

    #[test]
    fn an_answer_with_nobody_or_no_token_in_it_isnt_one() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let phone = phone();
        let none = String::new;
        for (count, empty) in [
            AppleCredential { user: none(), ..ada() },
            AppleCredential { identity_token: none(), ..ada() },
            AppleCredential { authorization_code: none(), ..ada() },
        ]
        .into_iter()
        .enumerate()
        {
            let got = asking(&AppleRequest::default());
            apple_signed_in(phone.sheets.lock().unwrap()[count].0, empty);
            assert!(matches!(one(&got), Err(AppleError::Failed { .. })));
        }
    }

    /// iOS answers about an account, and says that one was taken back, on a queue of its own.
    #[test]
    fn answers_from_another_thread_reach_the_ui_thread() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let phone = phone();
        let (who, known) = (asking(&AppleRequest::default()), asking_state("001.ada"));
        let heard = Arc::new(Mutex::new(false));
        let hears = heard.clone();
        on_revoked(move || *hears.lock().unwrap() = true);
        let (sheet, question) = (phone.sheets.lock().unwrap()[0].0, phone.states.lock().unwrap()[0].0);
        std::thread::spawn(move || {
            apple_signed_in(sheet, ada());
            apple_state_is(question, AppleState::Transferred);
            apple_revoked();
        })
        .join()
        .unwrap();
        assert!(who.lock().unwrap().is_empty() && known.lock().unwrap().is_empty() && !*heard.lock().unwrap());
        assert_eq!((one(&who), one(&known)), (Ok(ada()), AppleState::Transferred));
        assert!(*heard.lock().unwrap());
    }

    #[test]
    fn apple_gets_the_nonces_hash() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let phone = phone();
        asking(&AppleRequest { nonce: Some("abc".into()), ..Default::default() });
        // FIPS 180-2's own example.
        let hash = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(phone.sheets.lock().unwrap()[0].3.as_deref(), Some(hash));

        ASKING.lock().unwrap().take();
        let refused = one(&asking(&AppleRequest { nonce: Some(String::new()), ..Default::default() }));
        assert_eq!(refused, Err(AppleError::Failed { message: "the nonce is empty".into() }));
        assert_eq!(phone.sheets.lock().unwrap().len(), 1);
    }

    #[test]
    fn it_can_end_without_anyone() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let phone = phone();
        for (count, error) in [AppleError::Cancelled, AppleError::Unavailable, AppleError::Failed { message: "1000".into() }].into_iter().enumerate() {
            let got = asking(&AppleRequest::default());
            apple_failed(phone.sheets.lock().unwrap()[count].0, error.clone());
            assert_eq!(one(&got), Err(error));
        }
    }

    #[test]
    fn one_at_a_time_and_each_answered_once() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let phone = phone();
        let first = asking(&AppleRequest::default());
        assert_eq!(one(&asking(&AppleRequest::default())), Err(AppleError::Busy));
        let id = phone.sheets.lock().unwrap()[0].0;
        apple_failed(id + 100, AppleError::Cancelled);
        assert_eq!(one(&asking(&AppleRequest::default())), Err(AppleError::Busy), "another's end isn't this one's");
        apple_signed_in(id, ada());
        apple_failed(id, AppleError::Cancelled);
        assert_eq!(one(&first), Ok(ada()));
        asking(&AppleRequest::default());
        assert_eq!(phone.sheets.lock().unwrap().len(), 2, "free again");
    }

    #[test]
    fn states_are_each_ones_own() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let phone = phone();
        let (ada, bob) = (asking_state("001.ada"), asking_state("002.bob"));
        let asked = phone.states.lock().unwrap().clone();
        assert_eq!((asked[0].1.as_str(), asked[1].1.as_str()), ("001.ada", "002.bob"));
        apple_state_is(asked[1].0, AppleState::Revoked);
        apple_state_is(asked[0].0, AppleState::Authorized);
        apple_state_is(asked[0].0, AppleState::Revoked);
        assert_eq!((one(&ada), one(&bob)), (AppleState::Authorized, AppleState::Revoked));

        assert_eq!(one(&asking_state("")), AppleState::Unavailable);
        assert_eq!(phone.states.lock().unwrap().len(), 2, "nobody isn't asked about");
    }

    #[test]
    fn the_app_hears_of_a_revocation() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        *REVOKED.lock().unwrap() = Revoked { handler: None, waiting: false };
        let heard = Arc::new(Mutex::new(0));
        let count = heard.clone();
        on_revoked(move || *count.lock().unwrap() += 1);
        apple_revoked();
        assert_eq!(*heard.lock().unwrap(), 0, "on the UI thread, later");
        ferrotwin::task::settle();
        apple_revoked();
        ferrotwin::task::settle();
        assert_eq!(*heard.lock().unwrap(), 2);

        // One from before the app's `start` waits for it.
        *REVOKED.lock().unwrap() = Revoked { handler: None, waiting: false };
        apple_revoked();
        apple_revoked();
        let count = heard.clone();
        on_revoked(move || *count.lock().unwrap() += 1);
        ferrotwin::task::settle();
        on_revoked(|| {});
        ferrotwin::task::settle();
        assert_eq!(*heard.lock().unwrap(), 3);
    }

    /// As on Android.
    #[test]
    fn no_platform() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        phone();
        PLATFORM.write().unwrap().take();
        assert_eq!(one(&asking(&AppleRequest::default())), Err(AppleError::Unavailable));
        assert_eq!(one(&asking_state("001.ada")), AppleState::Unavailable);
        assert_eq!(one(&asking_state("")), AppleState::Unavailable);
    }

    #[test]
    fn printing_a_credential_doesnt_show_its_secrets() {
        let shown = format!("{:?}", ada());
        assert!(shown.starts_with(r#"AppleCredential { user: "001.ada", identity_token: "…", authorization_code: "…", email: Some("ada@"#), "{shown}");
    }
}
