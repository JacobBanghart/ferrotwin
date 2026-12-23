//! Signing in with an OpenID Connect or OAuth 2 server: the app's own, or any that takes a public
//! (native) client with PKCE. The person signs in on the server's page in the system's sign-in
//! browser, which the app can't look into: iOS's `ASWebAuthenticationSession`; Android's Auth Tab,
//! or a Custom Tab where the browser has none. The app gets tokens.
//!
//! ```ignore
//! ferrotwin_auth::discover("https://login.example.com", "my-app", "com.example.app:/signed-in",
//!     &["openid", "offline_access"], |found| match found {
//!     Ok(provider) => ferrotwin_auth::sign_in(&provider, |result| {
//!         AccountModel::shared().update(|s| s.signed_in(result));
//!     }),
//!     Err(error) => …,
//! });
//! ```
//!
//! The browser is all that's native. PKCE, `state`, the URL, the redirect, the token request and
//! its answer are Rust, here, and the requests go through ferrotwin-http.
//!
//! The tokens are the app's to keep (ferrotwin-secure, for the refresh token): nothing here
//! outlives the process. Nor are they checked: the server that gets the ID token verifies it. A
//! client secret has no place in an app, where anyone can read it, so there's nowhere to put one.

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ferrotwin_http::{HttpError, Request, Response};
use serde_json::Value;
use sha2::{Digest, Sha256};

uniffi::setup_scaffolding!();

/// A server to sign in with, and who the app is to it. [`discover`] fills the endpoints in from
/// the server's own description.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OidcProvider {
    /// The page the person signs in on: `https:`.
    pub authorization_endpoint: String,
    /// Where a code or a refresh token becomes an access token: `https:`.
    pub token_endpoint: String,
    /// Who the server says it is, from [`discover`]: a redirect that names another issuer (`iss`,
    /// RFC 9207) is [`AuthError::StateMismatch`].
    pub issuer: Option<String>,
    /// The app's name at the server, registered there as a public (native) client.
    pub client_id: String,
    /// Where the server sends the browser when it's done, as registered there: a scheme of the
    /// app's own and a path, `com.example.app:/signed-in`. The scheme is a domain name's parts in
    /// reverse, in lower case, and on Android is ferrotwin.toml's `[auth] redirect-scheme`.
    pub redirect_uri: String,
    /// `openid` for an ID token, `offline_access` for a refresh token at most servers.
    pub scopes: Vec<String>,
    /// More for the sign-in page's URL: `prompt`, `login_hint`, `audience`, `nonce`.
    pub extra: Vec<(String, String)>,
    /// A browser with no cookies, and none kept: nobody is signed in already, and iOS doesn't ask
    /// whether the app may "use example.com to sign in". On Android only where the browser can;
    /// elsewhere its cookies are used all the same.
    pub ephemeral: bool,
}

impl OidcProvider {
    /// With nothing extra, and the browser's cookies.
    pub fn new(authorization_endpoint: &str, token_endpoint: &str, client_id: &str, redirect_uri: &str, scopes: &[&str]) -> OidcProvider {
        OidcProvider {
            authorization_endpoint: authorization_endpoint.into(),
            token_endpoint: token_endpoint.into(),
            issuer: None,
            client_id: client_id.into(),
            redirect_uri: redirect_uri.into(),
            scopes: scopes.iter().map(|&s| s.into()).collect(),
            extra: Vec::new(),
            ephemeral: false,
        }
    }
}

/// What the server gave. Printing one with `{:?}` shows which tokens there are, not the tokens.
#[derive(Clone, PartialEq, Eq)]
pub struct AuthTokens {
    /// For the `Authorization` header, after `token_type`.
    pub access_token: String,
    /// `Bearer`, nearly always.
    pub token_type: String,
    /// A JWT that says who signed in, for the app's server to verify. Unverified here.
    pub id_token: Option<String>,
    /// For [`refresh`]. Keep it in ferrotwin-secure, and replace it each time: many servers take
    /// each one once.
    pub refresh_token: Option<String>,
    /// When the access token ends, as ms since the Unix epoch by the phone's clock, if the server
    /// said.
    pub expires_at_ms: Option<i64>,
    /// What was granted, where that isn't what was asked for.
    pub scope: Option<String>,
}

impl fmt::Debug for AuthTokens {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let hidden = |there: bool| if there { "…" } else { "none" };
        f.debug_struct("AuthTokens")
            .field("access_token", &hidden(true))
            .field("token_type", &self.token_type)
            .field("id_token", &hidden(self.id_token.is_some()))
            .field("refresh_token", &hidden(self.refresh_token.is_some()))
            .field("expires_at_ms", &self.expires_at_ms)
            .field("scope", &self.scope)
            .finish()
    }
}

/// Why there are no tokens.
#[derive(uniffi::Enum, Clone, Debug, PartialEq, Eq)]
pub enum AuthError {
    /// The person closed the browser, or went back to the app without finishing.
    Cancelled,
    /// A sign-in is under way; that one keeps its answer.
    Busy,
    /// No browser on the phone, no screen in front to show it from, or no platform installed (a
    /// host test without a fake).
    Unavailable,
    /// No Google account on the phone (only from ferrotwin-auth-google, on Android).
    NoAccount,
    /// The redirect wasn't an answer to this sign-in: its `state`, its address or its issuer is
    /// another's. Nothing in it was used.
    StateMismatch,
    /// The server said no, in OAuth's words: `access_denied` when the person refused on its page;
    /// from [`refresh`], `invalid_grant` when the refresh token is over and they have to sign in
    /// again.
    Provider { error: String, description: Option<String> },
    /// The server couldn't be reached, or can't answer now (HTTP 429 or 5xx). Worth trying again,
    /// but the request may have got there: see [`refresh`].
    Network { message: String },
    /// Anything else: a provider that isn't filled in right, or a server that didn't answer as
    /// one. The message is for the log.
    Failed { message: String },
}

impl fmt::Display for AuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AuthError::Cancelled => f.write_str("cancelled"),
            AuthError::Busy => f.write_str("a sign-in is under way already"),
            AuthError::Unavailable => f.write_str("nothing to sign in with here"),
            AuthError::NoAccount => f.write_str("no account on the phone"),
            AuthError::StateMismatch => f.write_str("the redirect wasn't for this sign-in"),
            AuthError::Provider { error, description: Some(description) } => write!(f, "the server refused: {error} ({description})"),
            AuthError::Provider { error, description: None } => write!(f, "the server refused: {error}"),
            AuthError::Network { message } => write!(f, "couldn't reach the server: {message}"),
            AuthError::Failed { message } => write!(f, "signing in failed: {message}"),
        }
    }
}

impl std::error::Error for AuthError {}

/// The native side: ferrotwin-auth's Kotlin and Swift implement it, and install it at startup.
#[uniffi::export(with_foreign)]
pub trait AuthPlatform: Send + Sync {
    /// Shows `url` (https, checked) in the system's sign-in browser, until it's sent to a URL with
    /// `callback_scheme` or the person closes it. Answers through [`auth_browsed`] or
    /// [`auth_browse_failed`] with `id`, exactly once.
    fn browse(&self, id: u64, url: String, callback_scheme: String, ephemeral: bool);
}

type Answer = Box<dyn FnOnce(Result<AuthTokens, AuthError>) + Send>;

/// The sign-in under way.
struct SignIn {
    id: u64,
    answer: Answer,
    /// What its redirect needs, until that's in; the token request is under way after.
    browsing: Option<Browsing>,
}

struct Browsing {
    provider: OidcProvider,
    state: String,
    verifier: String,
}

static PLATFORM: RwLock<Option<Arc<dyn AuthPlatform>>> = RwLock::new(None);
static SIGNING_IN: Mutex<Option<SignIn>> = Mutex::new(None);
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// Called by the native adapter at startup, and by tests with a fake.
#[uniffi::export]
pub fn install_auth_platform(platform: Arc<dyn AuthPlatform>) {
    *PLATFORM.write().unwrap_or_else(PoisonError::into_inner) = Some(platform);
}

/// Reads the server's own description, `<issuer>/.well-known/openid-configuration`, for the
/// endpoints of an [`OidcProvider`]. `answer` gets it on the UI thread, outside any action, never
/// before this returns.
///
/// [`AuthError::Failed`] if what's there isn't a description of `issuer`.
pub fn discover(issuer: &str, client_id: &str, redirect_uri: &str, scopes: &[&str], answer: impl FnOnce(Result<OidcProvider, AuthError>) + Send + 'static) {
    let issuer = issuer.trim_end_matches('/').to_owned();
    let provider = OidcProvider::new("", "", client_id, redirect_uri, scopes);
    let answer = |result| ferrotwin::task::on_main(move || answer(result));
    if !is_https(&issuer) || issuer.contains(['?', '#']) {
        return answer(Err(failed(format!("the issuer isn't an https: URL without a query: {issuer:?}"))));
    }
    ferrotwin_http::get(&format!("{issuer}/.well-known/openid-configuration"), move |result| {
        answer(described(&issuer, provider, result));
    });
}

fn described(issuer: &str, provider: OidcProvider, result: Result<Response, HttpError>) -> Result<OidcProvider, AuthError> {
    let response = result.map_err(network)?;
    answering(&response)?;
    let found: Value = Some(&response)
        .filter(|r| r.ok())
        .and_then(|r| serde_json::from_slice(&r.body).ok())
        .ok_or_else(|| failed(format!("no openid-configuration at {issuer} (HTTP {})", response.status)))?;
    // Another server's description, at this one's address, would send the person elsewhere
    // (OpenID Connect Discovery, 4.3).
    let theirs = text(&found, "issuer").unwrap_or_default();
    if theirs.trim_end_matches('/') != issuer {
        return Err(failed(format!("{issuer} describes another issuer: {theirs:?}")));
    }
    match (text(&found, "authorization_endpoint"), text(&found, "token_endpoint")) {
        (Some(authorization_endpoint), Some(token_endpoint)) if is_endpoint(&authorization_endpoint) && is_endpoint(&token_endpoint) => Ok(OidcProvider { authorization_endpoint, token_endpoint, issuer: Some(theirs), ..provider }),
        _ => Err(failed(format!("{issuer}'s openid-configuration has no https: authorization and token endpoint"))),
    }
}

/// Signs the person in on the server's page, in the system's sign-in browser, and gets the tokens
/// (an authorization code with PKCE). `answer` gets how it ended on the UI thread, outside any
/// action, never before this returns.
///
/// One at a time: a second is [`AuthError::Busy`] until the first has its answer. If the system
/// ends the app while the browser is up, the sign-in is over and nothing answers; the person taps
/// again.
pub fn sign_in(provider: &OidcProvider, answer: impl FnOnce(Result<AuthTokens, AuthError>) + Send + 'static) {
    let answer: Answer = Box::new(answer);
    let refuse = |error: AuthError, answer: Answer| {
        log::warn!("ferrotwin-auth: {error}");
        ferrotwin::task::on_main(move || answer(Err(error)));
    };
    let (Some(state), Some(verifier)) = (random(), random()) else {
        return refuse(failed("the system gave no random numbers".into()), answer);
    };
    let (url, scheme) = match authorization_url(provider, &state, &verifier) {
        Ok(asked) => asked,
        Err(message) => return refuse(failed(message), answer),
    };
    let Some(platform) = PLATFORM.read().unwrap_or_else(PoisonError::into_inner).clone() else {
        return refuse(AuthError::Unavailable, answer);
    };
    let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
    {
        let mut signing_in = SIGNING_IN.lock().unwrap_or_else(PoisonError::into_inner);
        if signing_in.is_some() {
            drop(signing_in);
            return refuse(AuthError::Busy, answer);
        }
        *signing_in = Some(SignIn { id, answer, browsing: Some(Browsing { provider: provider.clone(), state, verifier }) });
    }
    platform.browse(id, url, scheme, provider.ephemeral);
}

/// A new access token for a refresh token, without the person. `answer` gets it on the UI thread,
/// outside any action, never before this returns. The answer's `refresh_token` is the one to keep
/// from now on: the server's new one, or this one again if it sent none.
///
/// [`AuthError::Provider`] with `invalid_grant` means the refresh token is over: have them sign in
/// again. After [`AuthError::Network`] nobody knows: the server may have had the request, and a new
/// token with it, before the connection went. Try once more with the same token, ready for
/// `invalid_grant`. Don't refresh twice at once with one token: a server that takes each once may end
/// the whole sign-in.
pub fn refresh(provider: &OidcProvider, refresh_token: &str, answer: impl FnOnce(Result<AuthTokens, AuthError>) + Send + 'static) {
    let kept = refresh_token.to_owned();
    let form = [("grant_type", "refresh_token"), ("refresh_token", refresh_token), ("client_id", &provider.client_id)];
    request_tokens(&provider.token_endpoint, &form, move |result| {
        let result = result.map(|tokens| AuthTokens { refresh_token: tokens.refresh_token.or(Some(kept)), ..tokens });
        ferrotwin::task::on_main(move || answer(result));
    });
}

/// The native adapter, when the browser was sent to `url`, which has the callback scheme.
#[uniffi::export]
pub fn auth_browsed(id: u64, url: String) {
    let browsing = {
        let mut signing_in = SIGNING_IN.lock().unwrap_or_else(PoisonError::into_inner);
        signing_in.as_mut().filter(|s| s.id == id).and_then(|s| s.browsing.take())
    };
    let Some(Browsing { provider, state, verifier }) = browsing else {
        return log::warn!("ferrotwin-auth: a redirect for sign-in {id}, which isn't waiting for one");
    };
    let code = match redirected(&url, &provider, &state) {
        Ok(code) => code,
        Err(error) => return finish(id, Err(error)),
    };
    let form = [
        ("grant_type", "authorization_code"),
        ("code", &code),
        ("redirect_uri", &provider.redirect_uri),
        ("client_id", &provider.client_id),
        ("code_verifier", &verifier),
    ];
    request_tokens(&provider.token_endpoint, &form, move |result| finish(id, result));
}

/// The native adapter, when the browser with `id` closed without a redirect, or couldn't show.
#[uniffi::export]
pub fn auth_browse_failed(id: u64, error: AuthError) {
    // Not once the redirect is in: the browser has done its part, and the tokens are on their way.
    finish_if(|s| s.id == id && s.browsing.is_some(), Err(error));
}

fn finish(id: u64, result: Result<AuthTokens, AuthError>) {
    finish_if(|s| s.id == id, result);
}

fn finish_if(this: impl FnOnce(&SignIn) -> bool, result: Result<AuthTokens, AuthError>) {
    let signing_in = SIGNING_IN.lock().unwrap_or_else(PoisonError::into_inner).take_if(|s| this(s));
    match signing_in {
        Some(SignIn { answer, .. }) => ferrotwin::task::on_main(move || answer(result)),
        None => log::warn!("ferrotwin-auth: an answer for a sign-in that isn't waiting for it"),
    }
}

/// What the URL of the sign-in page says itself, so `extra` can't.
/// (`response_mode`: only the redirect's query is read.)
const OURS: [&str; 8] = ["response_type", "response_mode", "client_id", "redirect_uri", "scope", "state", "code_challenge", "code_challenge_method"];

/// The sign-in page's URL and the redirect's scheme, or what's wrong with `provider`.
fn authorization_url(provider: &OidcProvider, state: &str, verifier: &str) -> Result<(String, String), String> {
    let endpoint = &provider.authorization_endpoint;
    if !is_endpoint(endpoint) {
        return Err(format!("the authorization endpoint isn't an https: URL: {endpoint:?}"));
    }
    // Before the person has signed in for nothing.
    if !is_endpoint(&provider.token_endpoint) {
        return Err(format!("the token endpoint isn't an https: URL: {:?}", provider.token_endpoint));
    }
    let scheme = provider.redirect_uri.split_once(':').map_or("", |(scheme, _)| scheme);
    let own = scheme.starts_with(|c: char| c.is_ascii_lowercase()) && scheme.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "+-.".contains(c));
    if !own || !scheme.contains('.') {
        return Err(format!("the redirect URI needs a scheme of the app's own, a domain name in reverse and in lower case (com.example.app:/signed-in): {:?}", provider.redirect_uri));
    }
    if provider.redirect_uri.len() == scheme.len() + 1 || provider.redirect_uri.contains(|c: char| c == '#' || c.is_whitespace() || c.is_control()) {
        return Err(format!("the redirect URI needs a path, and no `#` or spaces: {:?}", provider.redirect_uri));
    }
    if let Some((name, _)) = provider.extra.iter().find(|(name, _)| OURS.contains(&name.as_str())) {
        return Err(format!("`{name}` in `extra`: ferrotwin-auth sets that itself"));
    }
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier));
    let scope = provider.scopes.join(" ");
    let mut query = vec![
        ("response_type", "code"),
        ("client_id", &provider.client_id),
        ("redirect_uri", &provider.redirect_uri),
        ("state", state),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
    ];
    if !scope.is_empty() {
        query.push(("scope", &scope));
    }
    query.extend(provider.extra.iter().map(|(name, value)| (name.as_str(), value.as_str())));
    let joint = if endpoint.contains('?') { '&' } else { '?' };
    Ok((format!("{endpoint}{joint}{}", encoded(&query)), scheme.to_owned()))
}

/// The code in the redirect, or why there's none. Whose it is first: without our `state`, at our
/// address, from this server, nothing in it is the server's word.
fn redirected(url: &str, provider: &OidcProvider, state: &str) -> Result<String, AuthError> {
    // A browser may add the slash of an empty path.
    let address = |url: &str| url.split(['?', '#']).next().unwrap_or("").trim_end_matches('/').to_owned();
    let query = url.split('#').next().and_then(|url| url.split_once('?')).map_or("", |(_, query)| query);
    let value = |name: &str| query.split('&').filter_map(|pair| pair.split_once('=')).find(|(n, _)| *n == name).map(|(_, v)| decoded(v));
    let another = provider.issuer.as_deref().zip(value("iss")).is_some_and(|(ours, theirs)| ours.trim_end_matches('/') != theirs.trim_end_matches('/'));
    if value("state").as_deref() != Some(state) || address(url) != address(&provider.redirect_uri) || another {
        return Err(AuthError::StateMismatch);
    }
    if let Some(error) = value("error").filter(|e| !e.is_empty()) {
        return Err(AuthError::Provider { error, description: value("error_description").filter(|d| !d.is_empty()) });
    }
    value("code").filter(|code| !code.is_empty()).ok_or_else(|| failed("the redirect has no code".into()))
}

/// POSTs `form` to the token endpoint; `answer` on whatever thread, never before this returns.
fn request_tokens(endpoint: &str, form: &[(&str, &str)], answer: impl FnOnce(Result<AuthTokens, AuthError>) + Send + 'static) {
    if !is_endpoint(endpoint) {
        // Not on this thread, which may be inside the caller's action: `answer` hops itself.
        return answer(Err(failed(format!("the token endpoint isn't an https: URL: {endpoint:?}"))));
    }
    // Some servers answer with a form unless they're asked for JSON.
    let request = Request::post(endpoint, "application/x-www-form-urlencoded", encoded(form).into_bytes()).header("Accept", "application/json");
    ferrotwin_http::send(request, move |result| answer(result.map_err(network).and_then(|response| tokens(&response, now_ms()))));
}

fn tokens(response: &Response, now_ms: i64) -> Result<AuthTokens, AuthError> {
    let body: Value = serde_json::from_slice(&response.body).unwrap_or_default();
    // A few servers send their errors with a 200.
    if let Some(error) = text(&body, "error") {
        return Err(AuthError::Provider { error, description: text(&body, "error_description") });
    }
    answering(response)?;
    let Some(access_token) = text(&body, "access_token").filter(|_| response.ok()) else {
        return Err(failed(format!("the token endpoint answered HTTP {} without a token", response.status)));
    };
    // Seconds; some servers send them as text.
    let expires_in = body.get("expires_in").and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()));
    Ok(AuthTokens {
        access_token,
        token_type: text(&body, "token_type").unwrap_or_else(|| "Bearer".into()),
        id_token: text(&body, "id_token"),
        refresh_token: text(&body, "refresh_token"),
        expires_at_ms: expires_in.map(|s| now_ms.saturating_add(s.saturating_mul(1000))),
        scope: text(&body, "scope"),
    })
}

/// A server that's there but can't answer now is for another try, as one that isn't.
fn answering(response: &Response) -> Result<(), AuthError> {
    match response.status {
        status @ (429 | 500..) => Err(AuthError::Network { message: format!("HTTP {status}") }),
        _ => Ok(()),
    }
}

/// A member that's text, and not empty: no token, error or address is.
fn text(object: &Value, key: &str) -> Option<String> {
    object.get(key)?.as_str().filter(|text| !text.is_empty()).map(str::to_owned)
}

fn failed(message: String) -> AuthError {
    AuthError::Failed { message }
}

fn network(error: HttpError) -> AuthError {
    AuthError::Network { message: error.to_string() }
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// 32 random bytes as 43 URL-safe characters: a PKCE verifier as RFC 7636 suggests one.
fn random() -> Option<String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).ok()?;
    Some(URL_SAFE_NO_PAD.encode(bytes))
}

fn is_endpoint(url: &str) -> bool {
    is_https(url) && !url.contains('#')
}

/// `https://` and a host, no name or password before it, and nothing a URL can't hold (a browser
/// reads `\` as `/`).
fn is_https(url: &str) -> bool {
    let host = url.strip_prefix("https://").and_then(|rest| rest.split(['/', '?', '#']).next()).unwrap_or("");
    !host.is_empty() && !host.starts_with(':') && !host.contains('@') && !url.chars().any(|c| c == '\\' || c.is_whitespace() || c.is_control())
}

/// `name=value&…`, for a query and for a form.
fn encoded(pairs: &[(&str, &str)]) -> String {
    let escape = |text: &str| -> String {
        text.bytes()
            .map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") })
            .collect()
    };
    pairs.iter().map(|(name, value)| format!("{}={}", escape(name), escape(value))).collect::<Vec<_>>().join("&")
}

/// A query's value: `+` is a space, `%2F` a byte. What isn't an escape stays as it is.
fn decoded(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let escape = bytes.get(at + 1..at + 3).filter(|_| bytes[at] == b'%').filter(|hex| hex.iter().all(u8::is_ascii_hexdigit)).and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        out.push(escape.unwrap_or(if bytes[at] == b'+' { b' ' } else { bytes[at] }));
        at += if escape.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferrotwin_http::{HttpAnswer, HttpPlatform};

    /// The platforms are the process's: one test at a time.
    static SERIAL: Mutex<()> = Mutex::new(());

    const ISSUER: &str = "https://login.example.com";

    /// A phone whose browser stays up until the test answers, and a server that answers what the
    /// test says.
    #[derive(Default)]
    struct Phone {
        browsers: Mutex<Vec<(u64, String, String, bool)>>,
        requests: Mutex<Vec<Request>>,
        /// What the server answers next, last first.
        answers: Mutex<Vec<Result<(u16, String), HttpError>>>,
    }

    impl AuthPlatform for Phone {
        fn browse(&self, id: u64, url: String, callback_scheme: String, ephemeral: bool) {
            self.browsers.lock().unwrap().push((id, url, callback_scheme, ephemeral));
        }
    }

    impl HttpPlatform for Phone {
        fn send(&self, request: Request, answer: Arc<HttpAnswer>) {
            self.requests.lock().unwrap().push(request);
            match self.answers.lock().unwrap().pop() {
                Some(Ok((status, body))) => answer.respond(Response { status, headers: vec![], body: body.into_bytes() }),
                Some(Err(error)) => answer.fail(error),
                // Dropped: ferrotwin-http answers for it.
                None => {}
            }
        }
    }

    impl Phone {
        fn answers(&self, status: u16, body: &str) {
            self.answers.lock().unwrap().push(Ok((status, body.into())));
        }

        /// The browser that's up: its id, and its URL's query.
        fn page(&self) -> (u64, Vec<(String, String)>) {
            let (id, url, ..) = self.browsers.lock().unwrap().last().unwrap().clone();
            (id, pairs(url.split_once('?').unwrap().1))
        }

        /// The server sends the browser back, with the `state` it was given.
        fn redirect(&self, rest: &str) {
            let (id, query) = self.page();
            auth_browsed(id, format!("com.example.app:/signed-in?{rest}&state={}", value(&query, "state")));
        }
    }

    fn pairs(form: &str) -> Vec<(String, String)> {
        form.split('&').map(|pair| pair.split_once('=').unwrap()).map(|(n, v)| (decoded(n), decoded(v))).collect()
    }

    fn value(pairs: &[(String, String)], name: &str) -> String {
        pairs.iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("no {name} in {pairs:?}")).1.clone()
    }

    fn phone() -> Arc<Phone> {
        let phone = Arc::new(Phone::default());
        install_auth_platform(phone.clone());
        ferrotwin_http::install_http_platform(phone.clone());
        SIGNING_IN.lock().unwrap_or_else(PoisonError::into_inner).take();
        phone
    }

    fn provider() -> OidcProvider {
        OidcProvider::new("https://login.example.com/authorize", "https://login.example.com/token", "my app", "com.example.app:/signed-in", &["openid", "offline_access"])
    }

    type Got<T> = Arc<Mutex<Vec<Result<T, AuthError>>>>;

    /// Where an answer goes, and what gets it there.
    fn got<T: Send + 'static>() -> (Got<T>, impl FnOnce(Result<T, AuthError>) + Send + 'static) {
        let got: Got<T> = Arc::default();
        let seen = got.clone();
        (got, move |result| seen.lock().unwrap().push(result))
    }

    fn signing_in(provider: &OidcProvider) -> Got<AuthTokens> {
        let (got, answer) = got();
        sign_in(provider, answer);
        got
    }

    /// What `got` has once the UI thread has run: ferrotwin-http may answer from a thread of its
    /// own.
    fn one<T: Clone + Send + 'static>(got: &Got<T>) -> Result<T, AuthError> {
        for _ in 0..500 {
            ferrotwin::task::settle();
            if let Some(result) = got.lock().unwrap().first() {
                return result.clone();
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("no answer");
    }

    fn is_failed<T>(result: Result<T, AuthError>, with: &str) -> bool {
        matches!(result, Err(AuthError::Failed { message }) if message.contains(with))
    }

    #[test]
    fn a_sign_in_sends_a_challenge_and_gets_the_tokens_with_its_verifier() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let phone = phone();
        phone.answers(200, r#"{"access_token":"at","token_type":"Bearer","expires_in":3600,"id_token":"a.b.c","refresh_token":"rt","scope":"openid"}"#);
        let asked = OidcProvider { extra: vec![("login_hint".into(), "a+b@example.com".into())], ephemeral: true, ..provider() };
        let before = now_ms();
        let got = signing_in(&asked);

        let (_, url, scheme, ephemeral) = phone.browsers.lock().unwrap()[0].clone();
        assert!(url.starts_with("https://login.example.com/authorize?response_type=code&client_id=my%20app&"), "{url}");
        assert_eq!((scheme.as_str(), ephemeral), ("com.example.app", true));
        let (_, query) = phone.page();
        for (name, expected) in [
            ("redirect_uri", "com.example.app:/signed-in"),
            ("scope", "openid offline_access"),
            ("code_challenge_method", "S256"),
            ("login_hint", "a+b@example.com"),
        ] {
            assert_eq!(value(&query, name), expected);
        }
        assert!(!url.contains("secret") && phone.requests.lock().unwrap().is_empty());

        phone.redirect("code=a%2Fb%2Bc");
        let request = phone.requests.lock().unwrap()[0].clone();
        assert_eq!((request.method.as_str(), request.url.as_str()), ("POST", "https://login.example.com/token"));
        assert!(request.headers.iter().any(|h| h.name == "Content-Type" && h.value == "application/x-www-form-urlencoded"));
        let form = pairs(std::str::from_utf8(&request.body).unwrap());
        assert_eq!(form.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["grant_type", "code", "redirect_uri", "client_id", "code_verifier"], "and no secret");
        assert_eq!((value(&form, "grant_type"), value(&form, "code")), ("authorization_code".into(), "a/b+c".into()));
        let verifier = value(&form, "code_verifier");
        assert_eq!(verifier.len(), 43);
        assert_eq!(value(&query, "code_challenge"), URL_SAFE_NO_PAD.encode(Sha256::digest(verifier)));

        assert!(got.lock().unwrap().is_empty(), "the answer waits for the UI thread");
        let tokens = one(&got).unwrap();
        assert_eq!((tokens.access_token.as_str(), tokens.id_token.as_deref(), tokens.refresh_token.as_deref()), ("at", Some("a.b.c"), Some("rt")));
        let expires = tokens.expires_at_ms.unwrap();
        assert!((before + 3_600_000..=now_ms() + 3_600_000).contains(&expires));
    }

    /// RFC 7636, appendix B.
    #[test]
    fn the_challenge_is_the_rfcs() {
        let (url, _) = authorization_url(&provider(), "s", "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk").unwrap();
        assert!(url.contains("code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM&"), "{url}");
    }

    #[test]
    fn each_sign_in_has_its_own_state_and_challenge() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let phone = phone();
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..3 {
            let got = signing_in(&provider());
            let (id, query) = phone.page();
            seen.extend([value(&query, "state"), value(&query, "code_challenge")]);
            auth_browse_failed(id, AuthError::Cancelled);
            assert_eq!(one(&got), Err(AuthError::Cancelled));
        }
        assert_eq!(seen.len(), 6);
    }

    #[test]
    fn a_redirect_with_another_state_is_refused_before_anything_in_it_is_used() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let phone = phone();
        for forged in ["code=evil&state=guess", "code=evil", "error=access_denied&state=", "", "code=evil#state=guess", "#?code=evil&state="] {
            let got = signing_in(&provider());
            auth_browsed(phone.page().0, format!("com.example.app:/signed-in?{forged}"));
            assert_eq!(one(&got), Err(AuthError::StateMismatch), "{forged}");
        }
        assert!(phone.requests.lock().unwrap().is_empty(), "no code was exchanged");
    }

    /// Two servers of one app's: an answer from one isn't the other's.
    #[test]
    fn a_redirect_is_at_our_address_from_our_issuer() {
        let ours = OidcProvider { issuer: Some(ISSUER.into()), ..provider() };
        for good in ["?code=c&state=s", "/?code=c&state=s", "?code=c&state=s&iss=https%3A%2F%2Flogin.example.com", "?iss=https://login.example.com/&code=c&state=s#x"] {
            assert_eq!(redirected(&format!("com.example.app:/signed-in{good}"), &ours, "s"), Ok("c".into()), "{good}");
        }
        for bad in ["com.example.app:/other?code=c&state=s", "com.example.app:/signed-in?code=c&state=s&iss=https%3A%2F%2Fevil.example.com"] {
            assert_eq!(redirected(bad, &ours, "s"), Err(AuthError::StateMismatch), "{bad}");
        }
        assert_eq!(redirected("com.example.app:/signed-in?code=c&state=s&iss=whoever", &provider(), "s"), Ok("c".into()), "no issuer to hold it to");
    }

    #[test]
    fn the_servers_refusals_come_in_its_words() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let phone = phone();
        let refused = |error: &str, description: Option<&str>| Err(AuthError::Provider { error: error.into(), description: description.map(str::to_owned) });

        let got = signing_in(&provider());
        phone.redirect("error=access_denied&error_description=They+said+no%21");
        assert_eq!(one(&got), refused("access_denied", Some("They said no!")), "on its page");

        phone.answers(400, r#"{"error":"invalid_grant"}"#);
        let got = signing_in(&provider());
        phone.redirect("code=used");
        assert_eq!(one(&got), refused("invalid_grant", None), "at the token endpoint");

        let got = signing_in(&provider());
        phone.redirect("error=server_error&error_description=");
        assert_eq!(one(&got), refused("server_error", None), "without a word");

        let got = signing_in(&provider());
        phone.redirect("error=&session=1");
        assert!(is_failed(one(&got), "no code"));
    }

    #[test]
    fn a_token_request_that_gets_nowhere_says_which_way() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let phone = phone();
        phone.answers.lock().unwrap().push(Err(HttpError::Timeout));
        let got = signing_in(&provider());
        phone.redirect("code=c");
        assert_eq!(one(&got), Err(AuthError::Network { message: "timed out".into() }));

        let answered = |status, body| {
            phone.answers(status, body);
            let got = signing_in(&provider());
            phone.redirect("code=c");
            one(&got)
        };
        for (status, body) in [(404, "<html>"), (200, "{}"), (200, r#"{"access_token":""}"#), (400, r#"{"access_token":"at"}"#)] {
            assert!(is_failed(answered(status, body), &format!("HTTP {status}")), "{body}");
        }
        // There, but not able to: for another try.
        for (status, body) in [(503, "<html>"), (429, ""), (500, r#"{"access_token":"at"}"#)] {
            assert_eq!(answered(status, body), Err(AuthError::Network { message: format!("HTTP {status}") }));
        }
    }

    #[test]
    fn one_sign_in_at_a_time_until_its_tokens_are_in() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let phone = phone();
        let first = signing_in(&provider());
        let second = signing_in(&provider());
        assert!(second.lock().unwrap().is_empty(), "the refusal waits for the action to end too");
        assert_eq!(one(&second), Err(AuthError::Busy));
        let (id, _) = phone.page();
        assert_eq!(phone.browsers.lock().unwrap().len(), 1);

        // Neither another's end nor a second one for this frees or answers it.
        auth_browse_failed(id + 100, AuthError::Unavailable);
        auth_browsed(id + 100, "com.example.app:/signed-in?code=c".into());
        assert_eq!(one(&signing_in(&provider())), Err(AuthError::Busy));
        phone.answers(200, r#"{"access_token":"at"}"#);
        phone.redirect("code=c");
        // Its browser closing after the redirect is no cancel.
        auth_browse_failed(id, AuthError::Cancelled);
        auth_browsed(id, "com.example.app:/signed-in?code=again".into());
        assert_eq!(one(&first).unwrap().token_type, "Bearer");
        assert_eq!((first.lock().unwrap().len(), phone.requests.lock().unwrap().len()), (1, 1));

        signing_in(&provider());
        assert_eq!(phone.browsers.lock().unwrap().len(), 2, "free again");
    }

    #[test]
    fn a_provider_that_isnt_filled_in_right_shows_no_browser() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let phone = phone();
        let with = |change: fn(&mut OidcProvider)| {
            let mut provider = provider();
            change(&mut provider);
            provider
        };
        for (provider, why) in [
            (with(|p| p.authorization_endpoint = "http://login.example.com/authorize".into()), "authorization endpoint"),
            (with(|p| p.authorization_endpoint = "https://".into()), "authorization endpoint"),
            (with(|p| p.token_endpoint = "http://login.example.com/token".into()), "token endpoint"),
            (with(|p| p.redirect_uri = "https://example.com/signed-in".into()), "scheme of the app's own"),
            (with(|p| p.authorization_endpoint = "https://login.example.com@evil.example.com/".into()), "authorization endpoint"),
            (with(|p| p.authorization_endpoint = "https://evil.example.com\\@login.example.com/".into()), "authorization endpoint"),
            (with(|p| p.token_endpoint = "https://:443/token".into()), "token endpoint"),
            (with(|p| p.redirect_uri = "com.example.app:".into()), "needs a path"),
            (with(|p| p.redirect_uri = "com.example.app:/signed-in#x".into()), "no `#`"),
            (with(|p| p.redirect_uri = "myapp:/signed-in".into()), "domain name in reverse"),
            (with(|p| p.redirect_uri = "Com.Example.App:/signed-in".into()), "lower case"),
            (with(|p| p.redirect_uri = "signed-in".into()), "scheme of the app's own"),
            (with(|p| p.extra = vec![("state".into(), "mine".into())]), "`state` in `extra`"),
            (with(|p| p.extra = vec![("response_mode".into(), "fragment".into())]), "`response_mode` in `extra`"),
        ] {
            let got = signing_in(&provider);
            assert!(got.lock().unwrap().is_empty());
            assert!(is_failed(one(&got), why), "{provider:?}");
        }
        assert!(phone.browsers.lock().unwrap().is_empty());

        // An endpoint with a query of its own keeps it.
        signing_in(&with(|p| p.authorization_endpoint = "https://login.example.com/authorize?tenant=1".into()));
        assert!(phone.browsers.lock().unwrap()[0].1.contains("/authorize?tenant=1&response_type=code&"));
    }

    #[test]
    fn a_refresh_keeps_the_token_the_server_didnt_replace() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let phone = phone();
        // Seconds as text, as some servers send them.
        for (body, kept) in [(r#"{"access_token":"at2","expires_in":"75"}"#, "rt"), (r#"{"access_token":"at2","expires_in":75,"refresh_token":""}"#, "rt"), (r#"{"access_token":"at2","refresh_token":"rt2"}"#, "rt2")] {
            phone.answers(200, body);
            let (got, answer) = got();
            refresh(&provider(), "rt", answer);
            assert!(got.lock().unwrap().is_empty(), "not before it returns");
            let tokens = one(&got).unwrap();
            assert_eq!((tokens.refresh_token.as_deref(), tokens.expires_at_ms.is_some()), (Some(kept), kept == "rt"));
        }
        assert_eq!(phone.requests.lock().unwrap()[0].body, b"grant_type=refresh_token&refresh_token=rt&client_id=my%20app");
        assert!(phone.browsers.lock().unwrap().is_empty());

        let (got, answer) = got();
        refresh(&OidcProvider { token_endpoint: "http://login.example.com/token".into(), ..provider() }, "rt", answer);
        assert!(got.lock().unwrap().is_empty(), "nor a refusal");
        assert!(is_failed(one(&got), "token endpoint"));
    }

    #[test]
    fn discovery_reads_the_servers_endpoints() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let phone = phone();
        let discovering = |issuer: &str| {
            let (got, answer) = got();
            discover(issuer, "my app", "com.example.app:/signed-in", &["openid", "offline_access"], answer);
            got
        };
        phone.answers(
            200,
            r#"{"issuer":"https://login.example.com/","authorization_endpoint":"https://login.example.com/authorize",
                "token_endpoint":"https://login.example.com/token","code_challenge_methods_supported":["plain","S256"]}"#,
        );
        let found = discovering(&format!("{ISSUER}/"));
        assert!(found.lock().unwrap().is_empty(), "not before it returns");
        assert_eq!(one(&found), Ok(OidcProvider { issuer: Some(format!("{ISSUER}/")), ..provider() }), "a slash at the end is no other issuer");
        assert_eq!(phone.requests.lock().unwrap()[0].url, "https://login.example.com/.well-known/openid-configuration");

        for (status, body, why) in [
            (404, "", "HTTP 404"),
            (200, "<html>", "no openid-configuration"),
            (200, r#"{"issuer":"https://evil.example","authorization_endpoint":"https://evil.example/a","token_endpoint":"https://evil.example/t"}"#, "another issuer"),
            (200, r#"{"issuer":"https://login.example.com","token_endpoint":"https://login.example.com/token"}"#, "no https: authorization and token endpoint"),
            (200, r#"{"issuer":"https://login.example.com","authorization_endpoint":"http://login.example.com/a","token_endpoint":"https://login.example.com/token"}"#, "no https: authorization"),
        ] {
            phone.answers(status, body);
            assert!(is_failed(one(&discovering(ISSUER)), why), "{body}");
        }
        for issuer in ["http://login.example.com", "https://login.example.com?tenant=1", "https://login.example.com/#x"] {
            assert!(is_failed(one(&discovering(issuer)), "the issuer isn't an https: URL"), "{issuer}");
        }
        phone.answers.lock().unwrap().push(Err(HttpError::Timeout));
        assert!(matches!(one(&discovering(ISSUER)), Err(AuthError::Network { .. })));
    }

    #[test]
    fn printing_tokens_doesnt_show_them() {
        let response = Response { status: 200, headers: vec![], body: br#"{"access_token":"s3cret","id_token":"s3cret","expires_in":1}"#.to_vec() };
        let shown = format!("{:?}", tokens(&response, 0).unwrap());
        assert_eq!(shown, r#"AuthTokens { access_token: "…", token_type: "Bearer", id_token: "…", refresh_token: "none", expires_at_ms: Some(1000), scope: None }"#);
    }

    #[test]
    fn escapes_that_arent_stay_as_they_are() {
        for (value, meant) in [("a%20b+c", "a b c"), ("%C3%A9", "é"), ("100%", "100%"), ("%zz%4", "%zz%4"), ("%é1", "%é1"), ("100%+a", "100% a")] {
            assert_eq!(decoded(value), meant);
        }
    }

    #[test]
    fn no_platform_answers_unavailable() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        PLATFORM.write().unwrap_or_else(PoisonError::into_inner).take();
        assert_eq!(one(&signing_in(&provider())), Err(AuthError::Unavailable));
    }
}
