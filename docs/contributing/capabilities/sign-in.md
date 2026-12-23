# Sign-in: `ferrotwin-auth`

**The OIDC part is built** as ferrotwin-auth (#20); docs/reference/ferrotwin-auth.md is what it does.
It differs from what's below: `extra` is a list of pairs, `issuer` is kept for the redirect's `iss`,
the answers are `auth_browsed(id, url)` and `auth_browse_failed(id, error)`, only `AuthError` and the
platform trait cross UniFFI, and what's for Google and Apple (their requests, credentials and
`NoAccount`) comes with them, in #68 and #69.

**Google is built** as a crate of its own, ferrotwin-auth-google (#68);
docs/reference/ferrotwin-auth-google.md is what it does. A crate, not a part of ferrotwin-auth: an app
with only its own server then has none of Google's libraries (Kotlin has no `#if` to leave them out
by). Without the SDK, the ID token's audience on iOS is the iOS client: Google documents no `audience`
parameter, though its SDK sends one. The SDK is the crate's `ios-sdk` feature: its client is set when it
runs, so `GIDClientID` isn't needed, only the URL type, and AppAuth's session catches the redirect without
the app's `onOpenURL`. What does come back that way, and nothing takes yet, is the return from Google's
Device Policy app, which an organization may ask of a managed account (`handle(url)` in the SDK).

**Apple is built**, as a crate of its own too, ferrotwin-auth-apple (#69), whose entitlement comes only to
the apps that have it; docs/reference/ferrotwin-auth-apple.md is what it does. It has its own `AppleError`
and doesn't depend on ferrotwin-auth, which would ask an app with only Apple's sign-in for a redirect
scheme. Beyond what's below: the given and family names apart, `Transferred`, and Apple's button as a
view, which the app would otherwise write Swift for.

**Size:** L, in three parts: OIDC/OAuth core (M), Google (M), Sign in with Apple (S).
**Depends on**, all built: ferrotwin-http (the token requests), G2 (Apple's entitlement; #69 needs it
optional, below), G1 (only for
the opt-in GoogleSignIn SDK on iOS). **Recommended with:** ferrotwin-secure (built), to keep the
refresh token. **Testing on iOS devices:** a build signed through `[ios]` with the Sign in with Apple
capability.

## Goal

The user signs in with an identity provider: the app's own (any OpenID Connect or OAuth 2
server), Google or Apple. They do it in the platform's secure browser or the system's account
sheet, never in a web view the app controls. The app gets tokens it sends to its server, which
verifies them.

## Design in one paragraph

Only the parts that must be native are in the adapters:

- showing an authorization URL in the system's auth browser and returning the URL it redirected
  to (ASWebAuthenticationSession; Android's Auth Tab, or a Custom Tab);
- Apple's sheet (AuthenticationServices);
- Google's account sheet on Android (Credential Manager).

Everything else is Rust: PKCE, `state`, building the URL, checking the redirect, the token request
and refresh, parsing. That runs in host tests with a fake browser and a fake HTTP platform. It's
the reason this spec doesn't use AppAuth: AppAuth-Android's last release is old (check; it was
0.11.1 in 2022), and what it does beyond the browser is about a hundred lines of Rust that ferrotwin
can test.

## Proposed Rust API

```rust
/// An OpenID Connect or OAuth 2 authorization server, for a public (native) client with PKCE.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct OidcProvider {
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    pub client_id: String,
    /// A custom scheme the app owns ("com.example.app:/oauth2redirect"). https redirects (App
    /// Links, universal links) are a later addition: they need associated domains (G2).
    pub redirect_uri: String,
    pub scopes: Vec<String>,
    /// Extra authorization parameters (prompt=login, login_hint, audience).
    pub extra: Vec<AuthParam>,
    /// No shared browser cookies: iOS's prefersEphemeralWebBrowserSession; Android, Auth Tab's
    /// ephemeral browsing where the browser supports it. Also skips iOS's "wants to use … to sign
    /// in" alert.
    pub ephemeral: bool,
}

#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct AuthParam { pub name: String, pub value: String }

#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct AuthTokens {
    pub access_token: String,
    pub token_type: String,
    pub id_token: Option<String>,
    pub refresh_token: Option<String>,
    /// From expires_in, as ms since the Unix epoch.
    pub expires_at_ms: Option<i64>,
    pub scope: Option<String>,
}

#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct AppleRequest { pub email: bool, pub full_name: bool, /** raw nonce; hashed before Apple sees it */ pub nonce: Option<String> }

#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct AppleCredential {
    /// Stable per app (team): the account's key.
    pub user: String,
    /// A JWT for the app's server to verify (iss https://appleid.apple.com, aud the bundle id,
    /// nonce).
    pub identity_token: String,
    /// For the server's token request to Apple (needed to revoke on account deletion).
    pub authorization_code: String,
    /// Only on the first sign-in to this app, ever: store them then.
    pub email: Option<String>,
    pub full_name: Option<String>,
}

#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct GoogleRequest {
    /// The OAuth client of type "Web application": the id token's audience, which the server checks.
    pub server_client_id: String,
    /// The OAuth client of type "iOS" (used on iOS only).
    pub ios_client_id: String,
    pub nonce: Option<String>,
}

#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct GoogleCredential {
    /// A JWT for the app's server to verify (aud = server_client_id).
    pub id_token: String,
    pub email: Option<String>,
    pub name: Option<String>,
    pub picture_url: Option<String>,
}

#[derive(uniffi::Enum, Clone, Debug, PartialEq)]
pub enum AuthError {
    Cancelled,
    Busy,
    /// Not on this platform (Apple on Android), no browser that can do it, no Google Play
    /// services, or no platform installed.
    Unavailable,
    /// No Google account on the phone (Android's NoCredentialException).
    NoAccount,
    /// The redirect's `state` wasn't ours: dropped, never exchanged.
    StateMismatch,
    /// The server said no: an OAuth error response (`error`, `error_description`).
    Provider { error: String, description: Option<String> },
    /// The token request didn't get a response (ferrotwin_http::HttpError's text).
    Network { message: String },
    Failed { message: String },
}

/// Fetches `<issuer>/.well-known/openid-configuration` (ferrotwin-http) for the two endpoints.
pub fn discover(issuer: &str, client_id: &str, redirect_uri: &str, scopes: &[&str],
                answer: impl FnOnce(Result<OidcProvider, AuthError>) + Send + 'static);
/// Authorization code with PKCE (S256) in the system's auth browser, then the token request.
pub fn sign_in(provider: &OidcProvider, answer: impl FnOnce(Result<AuthTokens, AuthError>) + Send + 'static);
/// A new access token from a refresh token: no UI.
pub fn refresh(provider: &OidcProvider, refresh_token: &str, answer: impl FnOnce(Result<AuthTokens, AuthError>) + Send + 'static);
/// iOS only: Err(Unavailable) on Android (see "What differs").
pub fn sign_in_with_apple(request: AppleRequest, answer: impl FnOnce(Result<AppleCredential, AuthError>) + Send + 'static);
/// Whether Apple still considers `user` signed in to this app (iOS getCredentialState).
pub fn apple_state(user: &str, answer: impl FnOnce(AppleState) + Send + 'static);   // Authorized, Revoked, NotFound, Unavailable
/// Called when the user stops using Apple ID with this app (credentialRevokedNotification).
pub fn on_apple_revoked(handler: impl Fn() + Send + Sync + 'static);
pub fn sign_in_with_google(request: GoogleRequest, answer: impl FnOnce(Result<GoogleCredential, AuthError>) + Send + 'static);
/// Android: forgets the chosen account (Credential Manager's clearCredentialState), so the
/// sheet asks again. iOS: nothing to clear (ephemeral sessions keep no cookies).
pub fn sign_out_of_google();

#[uniffi::export(with_foreign)]
pub trait AuthPlatform: Send + Sync {
    /// Shows `url` in the auth browser; answers through auth_browsed(id, callback_url or error).
    fn browse(&self, id: u64, url: String, callback_scheme: String, ephemeral: bool);
    fn apple(&self, id: u64, email: bool, full_name: bool, hashed_nonce: Option<String>);
    fn apple_state(&self, id: u64, user: String);
    /// Android: Credential Manager. iOS: only with the opt-in GoogleSignIn SDK (#68);
    /// without it, Rust does Google as OIDC through browse.
    fn google(&self, id: u64, server_client_id: String, nonce: Option<String>);
    fn google_sign_out(&self);
}
// Answers: auth_browsed(id, Option<String>, Option<AuthError>), auth_apple_finished(id, …),
// auth_google_finished(id, …), auth_apple_state(id, …), auth_apple_revoked().
```

Tokens are the app's to keep: the reference page shows `ferrotwin_secure::set_string("refresh_token",
…, SecureAccess::AfterFirstUnlock)`. The crate keeps nothing between launches.

## Platform implementations

**The auth browser**
- iOS: `ASWebAuthenticationSession(url:callbackURLScheme:completionHandler:)`, with
  `presentationContextProvider` returning the key window and `prefersEphemeralWebBrowserSession`.
  `ASWebAuthenticationSessionError.canceledLogin` → `Cancelled`. The session catches the
  redirect itself, so the scheme needs no `CFBundleURLTypes` entry (and stays clear of
  ferrotwin.toml's `links`, which go to `ferrotwin::platform::on_link`). (iOS 17.4 adds a
  `Callback`-based initializer that also takes https callbacks. It's for the https later.)
- Android: **Auth Tab** (androidx.browser's `AuthTabIntent`, 1.9.0+, on browsers that support it,
  Chrome 137+ at the time of writing; check), launched through a `TwinResult` with its activity
  result contract. It returns the redirect URL, or a cancel, as an activity result.
  `CustomTabsClient.isAuthTabSupported(context, browserPackage)` decides. **Fallback**: a Custom
  Tab (`CustomTabsIntent`), with a redirect activity in this crate whose intent-filter takes only
  the redirect scheme. It has to be exported, since the browser starts it, which is why `state`
  is checked. Its scheme is a manifest placeholder from ferrotwin.toml
  `[auth] redirect-scheme`. The activity hands the URL to the adapter and finishes. "Cancelled" is
  the app's activity resuming with no redirect, as AppAuth's management activity decides it.
- Android `<queries>` for `android.support.customtabs.action.CustomTabsService`, so the adapter can
  find a browser that supports them on Android 11+.

**Google**
- Android: **Credential Manager** (`androidx.credentials:credentials`,
  `credentials-play-services-auth`, `com.google.android.libraries.identity.googleid:googleid`).
  `GetSignInWithGoogleOption.Builder(serverClientId).setNonce(…)` in a `GetCredentialRequest`;
  `CredentialManager.create(activity).getCredentialAsync(activity, request, cancellationSignal,
  executor, callback)`. `GoogleIdTokenCredential.createFrom(credential.data)` gives the id token,
  email, name and picture. `GetCredentialCancellationException` → `Cancelled`;
  `NoCredentialException` → `NoAccount`. Google discourages OAuth with custom schemes for Android
  clients, so Android goes this way, not through `browse`.
- iOS: **OIDC through `browse`**, with the iOS client: `https://accounts.google.com/o/oauth2/v2/auth`,
  `client_id = ios_client_id`, redirect `com.googleusercontent.apps.<id>:/oauth2redirect` (the
  reversed client id), PKCE, then the token request without a secret (an iOS client is public). The
  id token's audience is the iOS client. Pass `server_client_id` as `audience`, or have the
  server accept both audiences; check Google's current guidance when you build it. The
  GoogleSignIn-iOS SDK is an opt-in (#68, above): more in the app for the same token, so it isn't the
  default.
- The Google Cloud console needs an Android OAuth client per signing key: debug, upload and **Play
  App Signing's** SHA-1. The last is the usual reason it works locally and not from Play. The
  reference page says so.

**Apple**
- iOS: `ASAuthorizationAppleIDProvider().createRequest()` with `requestedScopes` and `nonce` (SHA-256
  hex of the raw nonce, which Rust computes), through `ASAuthorizationController` with its delegate
  and `presentationContextProvider`. `ASAuthorizationAppleIDCredential` → `AppleCredential`
  (`identityToken` and `authorizationCode` are `Data`, so decode them as UTF-8).
  `ASAuthorizationError.canceled` → `Cancelled`. `getCredentialState(forUserID:)`;
  `credentialRevokedNotification` → `auth_apple_revoked`.
- Entitlement `com.apple.developer.applesignin = ["Default"]`: an array, so it needs **G2**, and the
  App ID must have the capability in Apple's developer portal.
- Android: none. There's no Apple SDK. Apple's web flow with `email`/`name` scopes requires
  `response_mode=form_post` to an https URL, so it needs the app's server in the middle. The API
  answers `Unavailable` on Android, and the reference page shows the server-mediated way with
  `sign_in` for apps that need Apple on Android.

## Permissions, manifest, entitlements, store review

- Android: `INTERNET` (the runtime's app has it; declare it anyway), `<queries>` (above), the
  fallback redirect activity, placeholder `ferrotwinAuthScheme` from `[auth] redirect-scheme`.
- iOS: G2's `com.apple.developer.applesignin`, only when Apple is used: a crate of its own
  has it (above).
- **App Store 4.8 (Login Services):** an app that offers a third-party login for its primary
  account must also offer Sign in with Apple or an equivalent privacy-focused option. Check the
  guideline's current text.
- **App Store 5.1.1(v):** an app that creates accounts must let the user delete theirs in the app.
  With Apple, the server should revoke the user's Apple tokens (Apple's REST API).
- Play: Google's branding guidelines for the Google button. Credential Manager's sheet is
  Google's own UI.

## Threading and lifecycle

- `browse`, `apple`, `google` post to the main thread and return. Their answers come back on
  whatever thread, and Rust moves them through `on_main` after its own work. Token requests go
  through ferrotwin-http, which answers on a background thread; Rust then hops to the UI thread
  for the app's closure.
- One sign-in at a time (`Busy`). PKCE's verifier and the `state` live in Rust memory for that
  one flow.
- Process death while the browser is up (Android may kill the app behind it): the flow is lost,
  and so is its verifier. The redirect, if it arrives in a new process, is dropped
  (`StateMismatch`, logged). The user starts again. Documented, not persisted: persisting a
  verifier buys little.
- Backgrounding: the browser *is* the background. Nothing to do.

## What differs between platforms, and how the API shows it

| | iOS | Android | API |
|---|---|---|---|
| Apple | native sheet | none | `Err(Unavailable)` on Android; server-mediated OIDC documented |
| Google | OIDC in ASWebAuthenticationSession, or GoogleSignIn (`ios-sdk`) | Credential Manager sheet | one `GoogleCredential`; the id token's audience may differ (above) |
| Auth browser | ASWebAuthenticationSession | Auth Tab, else Custom Tab | one `sign_in` |
| Name/email from Apple | first sign-in only | — | documented on `AppleCredential` |

## Test plan

- **Unit tests** (fake `AuthPlatform` and fake `HttpPlatform`, both in Rust): the authorization
  URL carries `response_type=code`, `code_challenge` (S256 of the verifier), `state`, scopes and
  extras; a redirect with the wrong `state` → `StateMismatch` without a token request; an `error=`
  redirect → `Provider`; the token request is a form POST with `code_verifier` and no secret; a
  200 → `AuthTokens` with `expires_at_ms` computed; a 400 OAuth error → `Provider`; an HTTP error
  → `Network`; `refresh` posts `grant_type=refresh_token`; `discover` parses a real
  openid-configuration document (a fixture); Apple's nonce is hashed; answers on the UI thread.
- **Example screen**: "Sign in (OIDC)", "Sign in with Google", "Sign in with Apple", "Refresh",
  and the result: the `sub` and `exp` decoded from the id token's payload (not verified, display
  only) and which tokens arrived (`id: auth-status`).
- **Without accounts**: an OIDC test server the emulator reaches over https. One choice is a public
  demo IdP with a public PKCE client (Duende's demo server has one; check that it accepts a
  custom-scheme redirect). The other is Keycloak in a container on a dev machine behind https:
  ferrotwin's network rules refuse cleartext (N5), so plain http won't do. The flow signs in through
  the web form (Maestro can type into Chrome's and Safari's pages through accessibility), asserts
  the status, then Refresh.
- **Needs accounts** (manual, documented in the reference page): Google (a Cloud project, OAuth
  clients, a Google account on the emulator with Play services); Apple (a paid developer account,
  the capability on the App ID, a provisioned build signed through `[ios]`). The simulator
  can do Sign in with Apple when it's signed in to an Apple ID.
- Cancel paths in the flow: close the browser → `Cancelled`, on both.

## Acceptance criteria

- [ ] `sign_in` against the test IdP returns tokens on both platforms; `refresh` returns new ones.
- [ ] Cancel → `Cancelled` on both (Auth Tab and the Custom Tab fallback both checked on
      Android: force the fallback with a browser without Auth Tab).
- [ ] A forged redirect (wrong `state`, sent with `adb shell am start -a VIEW -d "<scheme>:/…"`)
      is refused.
- [ ] Google: an id token whose audience the docs name, on an emulator with a Google account
      (manual).
- [ ] Apple: a credential on a simulator or device signed in to an Apple ID (manual);
      `apple_state` reports `Authorized`, then `Revoked` after removing the app in Settings ›
      Apple ID › Sign in with Apple.
- [ ] No client secret anywhere in the app; no web view; no token kept by the crate.
- [ ] Unit tests (most of the logic), example, flow, reference page (with the console setup for
      Google and Apple), CHANGELOG per the definition of done.

## Decided (docs/decisions.md)

- Google on iOS goes through OIDC. The GoogleSignIn SDK is an opt-in (K4, #68).
- OIDC ships first (#20): it's the core and needs no account to test. Google (#68) and Apple (#69)
  follow (K5).
