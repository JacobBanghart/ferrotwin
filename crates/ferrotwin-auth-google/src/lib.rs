//! Sign in with Google. On Android the person picks an account in the system's own sheet
//! (Credential Manager), without leaving the app. On iOS they sign in on Google's page in the
//! system's sign-in browser, by way of ferrotwin-auth, or with the `ios-sdk` feature by way of Google's
//! own SDK. Either way the app gets an ID token, which its
//! server verifies.
//!
//! ```ignore
//! let google = GoogleRequest::new("123-web.apps.googleusercontent.com", "123-ios.apps.googleusercontent.com");
//! ferrotwin_auth_google::sign_in(&google, |result| {
//!     AccountModel::shared().update(|s| match result {
//!         Ok(who) => s.send_to_our_server(who.id_token),
//!         Err(AuthError::Cancelled) => {}
//!         Err(e) => s.problem = e.to_string(),
//!     });
//! });
//! ```
//!
//! Nothing here outlives the process, and nothing is checked but the token's shape: whoever trusts
//! it verifies it.

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
pub use ferrotwin_auth::AuthError;
use ferrotwin_auth::OidcProvider;
use serde_json::Value;

uniffi::setup_scaffolding!();

/// Who the app is to Google: OAuth clients of one project in the Google Cloud console.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct GoogleRequest {
    /// The client of type "Web application", though the app is none: it stands for the app's
    /// server, and the ID tokens are for it (`aud`): Android's, and iOS's with the `ios-sdk` feature.
    pub server_client_id: String,
    /// The client of type "iOS", with the app's bundle ID. Without `ios-sdk`, iOS's ID tokens are for this one.
    pub ios_client_id: String,
    /// Comes back in the ID token (`nonce`) as it is here, for the server to know it asked for this
    /// one.
    pub nonce: Option<String>,
}

impl GoogleRequest {
    /// Without a nonce.
    pub fn new(server_client_id: &str, ios_client_id: &str) -> GoogleRequest {
        GoogleRequest { server_client_id: server_client_id.into(), ios_client_id: ios_client_id.into(), nonce: None }
    }
}

/// Who signed in. All but `id_token` is read from it, unverified: to show, not to trust. Printing
/// one with `{:?}` doesn't show the token.
#[derive(Clone, PartialEq, Eq)]
pub struct GoogleCredential {
    /// A JWT for the app's server to verify: signed by Google, for one of the app's client IDs, and
    /// not over. It lasts an hour.
    pub id_token: String,
    /// The account, the same on every phone and for good (`sub`). An email address can change hands.
    pub user: String,
    pub email: Option<String>,
    pub name: Option<String>,
    pub picture_url: Option<String>,
}

impl fmt::Debug for GoogleCredential {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GoogleCredential")
            .field("id_token", &"…")
            .field("user", &self.user)
            .field("email", &self.email)
            .field("name", &self.name)
            .field("picture_url", &self.picture_url)
            .finish()
    }
}

/// Why Android's sheet, or iOS's SDK, gave no account: [`AuthError`], as far as it can tell.
#[derive(uniffi::Enum, Clone, Debug, PartialEq, Eq)]
pub enum GoogleFailure {
    Cancelled,
    NoAccount,
    Unavailable,
    /// The connection went, or the system stopped it: [`AuthError::Network`].
    Interrupted { message: String },
    Failed { message: String },
}

/// The native side: ferrotwin-auth-google's Kotlin implements it on Android, and its Swift on iOS with
/// the `ios-sdk` feature. Each installs it at startup.
#[uniffi::export(with_foreign)]
pub trait GooglePlatform: Send + Sync {
    /// Shows the system's sheet of Google accounts, for `request` (its `server_client_id` is
    /// checked), or on iOS the SDK's page (its `ios_client_id` is too). Answers through [`google_signed_in`] or
    /// [`google_failed`] with `id`, exactly once.
    fn sign_in(&self, id: u64, request: GoogleRequest);
    /// Forgets which account signed in to this app.
    fn sign_out(&self);
}

type Answer = Box<dyn FnOnce(Result<GoogleCredential, AuthError>) + Send>;

static PLATFORM: RwLock<Option<Arc<dyn GooglePlatform>>> = RwLock::new(None);
/// The sheet that's up, and who asked.
static ASKING: Mutex<Option<(u64, Answer)>> = Mutex::new(None);
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// Called by the native adapter at startup, and by tests with a fake.
#[uniffi::export]
pub fn install_google_platform(platform: Arc<dyn GooglePlatform>) {
    *PLATFORM.write().unwrap_or_else(PoisonError::into_inner) = Some(platform);
}

/// Has the person pick a Google account, or sign in to one. `answer` gets who it is on the UI
/// thread, outside any action, never before this returns.
///
/// One at a time: a second is [`AuthError::Busy`] until the first has its answer. If the system ends
/// the app meanwhile, the sign-in is over and nothing answers; the person taps again.
pub fn sign_in(request: &GoogleRequest, answer: impl FnOnce(Result<GoogleCredential, AuthError>) + Send + 'static) {
    // Host tests take Android's way: one call to fake, and no server.
    let ios = cfg!(target_os = "ios");
    if ios && !cfg!(feature = "ios-sdk") { on_the_page(request, answer) } else { natively(request, ios, Box::new(answer)) }
}

/// For when the person signs out of the app. On Android the system forgets which account it was;
/// on iOS there's nothing to forget. The next [`sign_in`] asks which account either way (with the
/// `ios-sdk` feature that's up to Google's page), and the app's own session is the app's to end.
pub fn sign_out() {
    if let Some(platform) = platform() {
        platform.sign_out();
    }
}

fn platform() -> Option<Arc<dyn GooglePlatform>> {
    PLATFORM.read().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Android's way (Google advises against a redirect to an app's own scheme there), and iOS's with the
/// SDK.
fn natively(request: &GoogleRequest, ios: bool, answer: Answer) {
    let refuse = |error: AuthError, answer: Answer| {
        log::warn!("ferrotwin-auth-google: {error}");
        ferrotwin::task::on_main(move || answer(Err(error)));
    };
    if let Err(message) = client("server_client_id", &request.server_client_id)
        .and_then(|_| if ios { client("ios_client_id", &request.ios_client_id) } else { Ok("") })
        .and_then(|_| nonce(request))
    {
        return refuse(AuthError::Failed { message }, answer);
    }
    let Some(platform) = platform() else {
        return refuse(AuthError::Unavailable, answer);
    };
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    {
        let mut asking = ASKING.lock().unwrap_or_else(PoisonError::into_inner);
        if asking.is_some() {
            drop(asking);
            return refuse(AuthError::Busy, answer);
        }
        *asking = Some((id, answer));
    }
    platform.sign_in(id, request.clone());
}

/// The native adapter, with the ID token of the account they picked.
#[uniffi::export]
pub fn google_signed_in(id: u64, id_token: String) {
    finish(id, credential(id_token));
}

/// The native adapter, when the sheet closed without an account, or couldn't show.
#[uniffi::export]
pub fn google_failed(id: u64, failure: GoogleFailure) {
    finish(
        id,
        Err(match failure {
            GoogleFailure::Cancelled => AuthError::Cancelled,
            GoogleFailure::NoAccount => AuthError::NoAccount,
            GoogleFailure::Unavailable => AuthError::Unavailable,
            GoogleFailure::Interrupted { message } => AuthError::Network { message },
            GoogleFailure::Failed { message } => AuthError::Failed { message },
        }),
    );
}

fn finish(id: u64, result: Result<GoogleCredential, AuthError>) {
    let asking = ASKING.lock().unwrap_or_else(PoisonError::into_inner).take_if(|(asked, _)| *asked == id);
    match asking {
        Some((_, answer)) => ferrotwin::task::on_main(move || answer(result)),
        None => log::warn!("ferrotwin-auth-google: an answer for sign-in {id}, which isn't waiting for one"),
    }
}

/// iOS's way: Google's page, and an authorization code with PKCE. An iOS client has no secret.
fn on_the_page(request: &GoogleRequest, answer: impl FnOnce(Result<GoogleCredential, AuthError>) + Send + 'static) {
    let google = match google(request) {
        Ok(google) => google,
        Err(message) => {
            log::warn!("ferrotwin-auth-google: {message}");
            return ferrotwin::task::on_main(move || answer(Err(AuthError::Failed { message })));
        }
    };
    ferrotwin_auth::sign_in(&google, |result| {
        answer(result.and_then(|tokens| credential(tokens.id_token.ok_or_else(|| AuthError::Failed { message: "Google sent no ID token".into() })?)));
    });
}

/// Google as an OpenID Connect server, as <https://accounts.google.com/.well-known/openid-configuration>
/// has it.
fn google(request: &GoogleRequest) -> Result<OidcProvider, String> {
    // An iOS client's redirect is its own ID backwards, which Google knows without being told.
    let redirect = format!("com.googleusercontent.apps.{}:/oauth2redirect", client("ios_client_id", &request.ios_client_id)?);
    let mut google = OidcProvider::new(
        "https://accounts.google.com/o/oauth2/v2/auth",
        "https://oauth2.googleapis.com/token",
        &request.ios_client_id,
        &redirect,
        &["openid", "email", "profile"],
    );
    google.issuer = Some("https://accounts.google.com".into());
    // Which account, each time, as Android's sheet asks: the browser may know several, or one that
    // just signed out of the app.
    google.extra.push(("prompt".into(), "select_account".into()));
    google.extra.extend(nonce(request)?.map(|nonce| ("nonce".into(), nonce.to_owned())));
    Ok(google)
}

/// What comes before `.apps.googleusercontent.com` in a client ID.
fn client<'a>(what: &str, id: &'a str) -> Result<&'a str, String> {
    id.strip_suffix(".apps.googleusercontent.com")
        .filter(|own| !own.is_empty() && own.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'))
        .ok_or_else(|| format!("{what} isn't an OAuth client ID from the Google Cloud console (123-abc.apps.googleusercontent.com): {id:?}"))
}

/// One that's empty is a mistake, and Google might leave it out: the server would see none.
fn nonce(request: &GoogleRequest) -> Result<Option<&str>, String> {
    match request.nonce.as_deref() {
        Some("") => Err("the nonce is empty".into()),
        nonce => Ok(nonce),
    }
}

/// What the token says of the account.
fn credential(id_token: String) -> Result<GoogleCredential, AuthError> {
    let parts: Vec<&str> = id_token.split('.').collect();
    let claims: Value = <[&str; 3]>::try_from(parts)
        .ok()
        .and_then(|[_, payload, _]| URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')).ok())
        .and_then(|payload| serde_json::from_slice(&payload).ok())
        .unwrap_or_default();
    let claim = |name: &str| claims.get(name)?.as_str().filter(|text| !text.is_empty()).map(str::to_owned);
    let Some(user) = claim("sub") else {
        return Err(AuthError::Failed { message: "Google's ID token isn't one".into() });
    };
    Ok(GoogleCredential { user, email: claim("email"), name: claim("name"), picture_url: claim("picture"), id_token })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferrotwin_auth::AuthPlatform;
    use ferrotwin_http::{HttpAnswer, HttpPlatform, Request, Response};

    /// The platforms are the process's: one test at a time.
    static SERIAL: Mutex<()> = Mutex::new(());

    /// A phone whose sheet and browser stay up until the test answers, and Google's token endpoint.
    #[derive(Default)]
    struct Phone {
        sheets: Mutex<Vec<(u64, GoogleRequest)>>,
        signed_out: Mutex<u32>,
        pages: Mutex<Vec<(u64, String, String, bool)>>,
        requests: Mutex<Vec<Request>>,
        token_answer: Mutex<String>,
    }

    impl GooglePlatform for Phone {
        fn sign_in(&self, id: u64, request: GoogleRequest) {
            self.sheets.lock().unwrap().push((id, request));
        }
        fn sign_out(&self) {
            *self.signed_out.lock().unwrap() += 1;
        }
    }

    impl AuthPlatform for Phone {
        fn browse(&self, id: u64, url: String, callback_scheme: String, ephemeral: bool) {
            self.pages.lock().unwrap().push((id, url, callback_scheme, ephemeral));
        }
    }

    impl HttpPlatform for Phone {
        fn send(&self, request: Request, answer: Arc<HttpAnswer>) {
            self.requests.lock().unwrap().push(request);
            answer.respond(Response { status: 200, headers: vec![], body: self.token_answer.lock().unwrap().clone().into_bytes() });
        }
    }

    fn phone() -> Arc<Phone> {
        let phone = Arc::new(Phone::default());
        install_google_platform(phone.clone());
        ferrotwin_auth::install_auth_platform(phone.clone());
        ferrotwin_http::install_http_platform(phone.clone());
        ASKING.lock().unwrap_or_else(PoisonError::into_inner).take();
        phone
    }

    fn request() -> GoogleRequest {
        GoogleRequest::new("123-web.apps.googleusercontent.com", "123-ios.apps.googleusercontent.com")
    }

    fn token(claims: &str) -> String {
        format!("{}.{}.c2ln", URL_SAFE_NO_PAD.encode(r#"{"alg":"RS256"}"#), URL_SAFE_NO_PAD.encode(claims))
    }

    const ADA: &str = r#"{"iss":"https://accounts.google.com","sub":"42","email":"ada@example.com","name":"Ada Lovelace – Ω","picture":"https://example.com/a.png"}"#;

    fn ada() -> GoogleCredential {
        GoogleCredential {
            id_token: token(ADA),
            user: "42".into(),
            email: Some("ada@example.com".into()),
            name: Some("Ada Lovelace – Ω".into()),
            picture_url: Some("https://example.com/a.png".into()),
        }
    }

    type Got = Arc<Mutex<Vec<Result<GoogleCredential, AuthError>>>>;

    fn asking(how: fn(&GoogleRequest, Answer), request: &GoogleRequest) -> Got {
        let got = Got::default();
        let seen = got.clone();
        how(request, Box::new(move |result| seen.lock().unwrap().push(result)));
        assert!(got.lock().unwrap().is_empty(), "never before it returns");
        got
    }

    fn page(request: &GoogleRequest, answer: Answer) {
        on_the_page(request, answer);
    }

    fn public(request: &GoogleRequest, answer: Answer) {
        sign_in(request, answer);
    }

    fn one(got: &Got) -> Result<GoogleCredential, AuthError> {
        for _ in 0..500 {
            ferrotwin::task::settle();
            if let Some(result) = got.lock().unwrap().first() {
                return result.clone();
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("no answer");
    }

    fn is_failed(result: Result<GoogleCredential, AuthError>, with: &str) -> bool {
        matches!(result, Err(AuthError::Failed { message }) if message.contains(with))
    }

    #[test]
    fn the_sheet_gives_who_its_token_says() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let phone = phone();
        let asked = GoogleRequest { nonce: Some("n".into()), ..request() };
        let got = asking(public, &asked);
        let (id, seen) = phone.sheets.lock().unwrap()[0].clone();
        assert_eq!(seen, asked);
        google_signed_in(id, token(ADA));
        assert!(got.lock().unwrap().is_empty(), "the answer waits for the UI thread");
        assert_eq!(one(&got), Ok(ada()));

        // Only the account is always there.
        let got = asking(public, &request());
        let id = phone.sheets.lock().unwrap()[1].0;
        google_signed_in(id, token(r#"{"sub":"42","email":""}"#));
        let who = one(&got).unwrap();
        assert_eq!((who.user.as_str(), who.email, who.name, who.picture_url), ("42", None, None, None));
        assert!(phone.pages.lock().unwrap().is_empty());
    }

    #[test]
    fn the_sheet_says_why_not() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let phone = phone();
        for (failure, error) in [
            (GoogleFailure::Cancelled, AuthError::Cancelled),
            (GoogleFailure::NoAccount, AuthError::NoAccount),
            (GoogleFailure::Unavailable, AuthError::Unavailable),
            (GoogleFailure::Interrupted { message: "m".into() }, AuthError::Network { message: "m".into() }),
            (GoogleFailure::Failed { message: "m".into() }, AuthError::Failed { message: "m".into() }),
        ] {
            let got = asking(public, &request());
            let id = phone.sheets.lock().unwrap().last().unwrap().0;
            google_failed(id, failure);
            assert_eq!(one(&got), Err(error));
        }
        for bad in ["", "abc", "a.b.c", &token("[]"), &token(r#"{"sub":7}"#), token(ADA).trim_end_matches(".c2ln"), &format!("{}.x", token(ADA))] {
            let got = asking(public, &request());
            let id = phone.sheets.lock().unwrap().last().unwrap().0;
            google_signed_in(id, bad.into());
            assert!(is_failed(one(&got), "ID token"), "{bad}");
        }
    }

    #[test]
    fn one_sheet_at_a_time_and_one_answer_each() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let phone = phone();
        let first = asking(public, &request());
        assert_eq!(one(&asking(public, &request())), Err(AuthError::Busy));
        let id = phone.sheets.lock().unwrap()[0].0;
        google_failed(id + 100, GoogleFailure::Cancelled);
        assert_eq!(one(&asking(public, &request())), Err(AuthError::Busy), "another's end isn't this one's");
        google_signed_in(id, token(ADA));
        google_failed(id, GoogleFailure::Cancelled);
        assert_eq!(one(&first), Ok(ada()));
        assert_eq!((first.lock().unwrap().len(), phone.sheets.lock().unwrap().len()), (1, 1));
        asking(public, &request());
        assert_eq!(phone.sheets.lock().unwrap().len(), 2, "free again");
    }

    #[test]
    fn the_page_is_googles_for_the_ios_client() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let phone = phone();
        *phone.token_answer.lock().unwrap() = format!(r#"{{"access_token":"a","token_type":"Bearer","id_token":"{}"}}"#, token(ADA));
        let got = asking(page, &GoogleRequest { nonce: Some("n".into()), ..request() });
        let (id, url, scheme, ephemeral) = phone.pages.lock().unwrap()[0].clone();
        assert!(url.starts_with("https://accounts.google.com/o/oauth2/v2/auth?response_type=code&client_id=123-ios.apps.googleusercontent.com&"), "{url}");
        assert_eq!((scheme.as_str(), ephemeral), ("com.googleusercontent.apps.123-ios", false));
        for part in ["&redirect_uri=com.googleusercontent.apps.123-ios%3A%2Foauth2redirect&", "&scope=openid%20email%20profile&", "&prompt=select_account&nonce=n"] {
            assert!(url.contains(part), "{part} in {url}");
        }
        let state = url.split('&').find_map(|pair| pair.strip_prefix("state=")).unwrap();
        ferrotwin_auth::auth_browsed(id, format!("{scheme}:/oauth2redirect?code=c&state={state}&iss=https%3A%2F%2Faccounts.google.com"));
        assert_eq!(one(&got), Ok(ada()));
        let sent = phone.requests.lock().unwrap()[0].clone();
        assert_eq!(sent.url, "https://oauth2.googleapis.com/token");
        let form = String::from_utf8(sent.body).unwrap();
        assert!(form.contains("client_id=123-ios.apps.googleusercontent.com") && !form.contains("secret"), "{form}");
        assert!(phone.sheets.lock().unwrap().is_empty());
    }

    #[test]
    fn the_page_can_end_without_anyone() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let phone = phone();
        let got = asking(page, &request());
        let (id, url, ..) = phone.pages.lock().unwrap()[0].clone();
        assert!(!url.contains("nonce"), "{url}");
        ferrotwin_auth::auth_browse_failed(id, AuthError::Cancelled);
        assert_eq!(one(&got), Err(AuthError::Cancelled));

        *phone.token_answer.lock().unwrap() = r#"{"access_token":"a"}"#.into();
        let got = asking(page, &request());
        let (id, url, scheme, _) = phone.pages.lock().unwrap()[1].clone();
        let state = url.split('&').find_map(|pair| pair.strip_prefix("state=")).unwrap();
        ferrotwin_auth::auth_browsed(id, format!("{scheme}:/oauth2redirect?code=c&state={state}"));
        assert!(is_failed(one(&got), "no ID token"));
    }

    /// The one for the platform it runs on: an app that's on one alone may leave the other out.
    #[test]
    fn a_client_id_that_isnt_one_shows_nothing() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let phone = phone();
        for bad in ["", "123-web", ".apps.googleusercontent.com", "com.googleusercontent.apps.123-web", "a b.apps.googleusercontent.com", " 123-web.apps.googleusercontent.com"] {
            assert!(is_failed(one(&asking(public, &GoogleRequest::new(bad, &request().ios_client_id))), "server_client_id"), "{bad}");
            assert!(is_failed(one(&asking(page, &GoogleRequest::new(&request().server_client_id, bad))), "ios_client_id"), "{bad}");
        }
        for how in [public, page] {
            assert!(is_failed(one(&asking(how, &GoogleRequest { nonce: Some(String::new()), ..request() })), "nonce"));
        }
        assert!(phone.sheets.lock().unwrap().is_empty() && phone.pages.lock().unwrap().is_empty());
        asking(public, &GoogleRequest::new(&request().server_client_id, ""));
        asking(page, &GoogleRequest::new("", &request().ios_client_id));
        assert_eq!((phone.sheets.lock().unwrap().len(), phone.pages.lock().unwrap().len()), (1, 1));
        ferrotwin_auth::auth_browse_failed(phone.pages.lock().unwrap()[0].0, AuthError::Cancelled);
    }

    /// iOS with the SDK: the same sheet, for both clients.
    #[test]
    fn the_sdk_needs_both_clients() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let phone = phone();
        let sdk: fn(&GoogleRequest, Answer) = |request, answer| natively(request, true, answer);
        assert!(is_failed(one(&asking(sdk, &GoogleRequest::new("", &request().ios_client_id))), "server_client_id"));
        assert!(is_failed(one(&asking(sdk, &GoogleRequest::new(&request().server_client_id, ""))), "ios_client_id"));
        assert!(phone.sheets.lock().unwrap().is_empty());
        let got = asking(sdk, &request());
        let (id, asked) = phone.sheets.lock().unwrap()[0].clone();
        assert_eq!(asked, request());
        google_signed_in(id, token(ADA));
        assert_eq!(one(&got), Ok(ada()));
        assert!(phone.pages.lock().unwrap().is_empty());
    }

    #[test]
    fn signing_out_and_no_platform() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let phone = phone();
        sign_out();
        assert_eq!(*phone.signed_out.lock().unwrap(), 1);
        PLATFORM.write().unwrap().take();
        sign_out();
        assert_eq!(one(&asking(public, &request())), Err(AuthError::Unavailable));
    }

    #[test]
    fn printing_a_credential_doesnt_show_its_token() {
        let shown = format!("{:?}", ada());
        assert!(shown.starts_with(r#"GoogleCredential { id_token: "…", user: "42""#), "{shown}");
    }
}
