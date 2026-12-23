# ferrotwin-auth

Sign in with an OpenID Connect or OAuth 2 server: the app's own, or any that takes a public (native)
client with PKCE. The person signs in on the server's page, in the system's sign-in browser, which
the app can't look into. The app gets tokens. iOS: `ASWebAuthenticationSession`. Android: Auth Tab,
or a Custom Tab where the browser has none. The app has no Kotlin or Swift for it.

For Google there's [ferrotwin-auth-google](ferrotwin-auth-google.md), with Android's own account sheet.
For Apple there's [ferrotwin-auth-apple](ferrotwin-auth-apple.md), with iOS's.

## Setting it up

```toml
# Cargo.toml: ferrotwin-http sends the token requests.
ferrotwin-auth = "=0.6.0"
ferrotwin-http = "=0.6.0"
```

```toml
# ferrotwin.toml
[auth]
# The scheme of the redirect URI: where the server sends the browser when it's done.
redirect-scheme = "com.example.app"
```

At the server, register the app as a public or native client (no secret), with the redirect URI
`com.example.app:/signed-in`: the scheme from ferrotwin.toml, one slash, and any path. The app id
makes a good scheme, as nobody else has it. It has a dot, it's in lower case, and it's not one of the
app's `links`: the redirect belongs to the sign-in and never reaches `on_link`. A redirect to an `https:` URL of
the app's isn't supported.

`redirect-scheme` is required on Android, whose manifest has it. iOS needs it nowhere but in the
redirect URI.

## The API

```rust
use ferrotwin_auth::{AuthError, AuthTokens};

ferrotwin_auth::discover("https://login.example.com", "my-app", "com.example.app:/signed-in",
    &["openid", "offline_access"], |found| match found {
        Ok(provider) => ferrotwin_auth::sign_in(&provider, signed_in),
        Err(e) => signed_in(Err(e)),
    });

fn signed_in(result: Result<AuthTokens, AuthError>) {
    AccountModel::shared().update(|s| match result {
        Ok(tokens) => s.welcome(tokens),              // keep the refresh token in ferrotwin-secure
        Err(AuthError::Cancelled) => {}               // they closed it; they can tap again
        Err(e) => s.problem = e.to_string(),
    });
}
```

| | |
|---|---|
| `discover(issuer, client_id, redirect_uri, scopes, answer)` | reads the endpoints from the server's `/.well-known/openid-configuration`, into an `OidcProvider` |
| `OidcProvider::new(authorization_endpoint, token_endpoint, client_id, redirect_uri, scopes)` | the same without asking, for a server that has none or an app that knows |
| `sign_in(&provider, answer)` | shows the sign-in page; `answer` gets the tokens |
| `refresh(&provider, refresh_token, answer)` | a new access token, without the person |

Each `answer` runs once on the UI thread, outside any action, never before the call returns. One
sign-in at a time: a second is `Busy`, and the first keeps its answer.

`OidcProvider` has three more fields:

- `issuer`: who the server says it is, filled in by `discover`. A redirect that names another issuer is
  refused. An app with several servers should give each its own redirect URI too (the same scheme,
  another path).
- `extra`: more for the page's URL, such as `("prompt", "login")`, `login_hint`, `audience` or
  `nonce`. Not what ferrotwin-auth sets itself (`state`, `scope`, …): that's `Failed`.
- `ephemeral`: a browser with no cookies, and none kept. The page asks who it is every time, and iOS
  skips its question whether the app may "use example.com to sign in". Without it, someone signed in
  at the server in their browser already may only see the page pass by.

`AuthTokens`: `access_token`, `token_type`, `id_token`, `refresh_token`, `expires_at_ms` (by the
phone's clock) and `scope`, each optional one there if the server sent it. `{:?}` doesn't print the
tokens, so one in a log line gives nothing away.

## Keeping the person signed in

Ask for `offline_access` (most servers' scope for a refresh token), keep the refresh token in
ferrotwin-secure, and call `refresh` when the access token is about to end or the app's server
answers 401. Then keep the answer's `refresh_token` in its place: many servers take each one once.
It's the old one again if the server sent none.

- `Provider { error: "invalid_grant", .. }`: the refresh token is over. Have them sign in again.
- `Network`: nobody knows. The server may have had the request, and used the token up, before the
  connection went. Keep the person signed in, try again with the same token, and be ready for
  `invalid_grant`.
- Don't refresh twice at once with one token. To a server that takes each once, the second looks
  stolen, and it may end the whole sign-in.

## How it ends

| `AuthError` | When | What the app can do |
|---|---|---|
| `Cancelled` | the person closed the browser, or came back to the app without finishing | stay signed out; let them tap again |
| `Busy` | a sign-in is under way | nothing |
| `Unavailable` | no browser on the phone, or the app isn't in front | say so |
| `StateMismatch` | the redirect wasn't this sign-in's: another `state`, address or issuer | let them tap again |
| `Provider { error, description }` | the server refused, in OAuth's words: `access_denied`, `invalid_grant`, … | depends on `error`; the description is for developers |
| `Network { message }` | the server couldn't be reached, or can't answer now (HTTP 429 or 5xx) | try again |
| `NoAccount` | only from ferrotwin-auth-google | offer another way in |
| `Failed { message }` | a provider that isn't filled in right, or an answer that isn't one | log it |

## What it checks, and what it doesn't

- Every sign-in has its own PKCE verifier (S256) and `state`, from the system's randomness. A redirect
  without that `state` isn't used. On Android any app can send one: it's ignored, and the page stays up.
- The endpoints and the issuer have to be `https:`. The server's description has to be of the issuer
  asked for.
- **The ID token isn't verified.** It comes straight from the server over TLS. Send it (or the access
  token) to the app's server, which verifies its signature, issuer, audience and any `nonce` before it
  believes it.
- **There's no client secret**, and nowhere to put one: anyone can read it out of an app. A server
  that insists on one needs the app's own server in between.

The requests to the token endpoint go through ferrotwin-http, its certificate pins included.

## What differs between platforms

- **Android has two ways.** Chrome 137 and later has Auth Tab, which hands the redirect straight
  to the app. Elsewhere the page is in a Custom Tab, or with no such browser in the browser itself,
  and the redirect comes by the scheme. The answers are the same.
- **`ephemeral` on Android** works only in a browser that can (Chrome 136 and later). Elsewhere its
  cookies are used all the same, and someone signed in may go straight through. To be asked who it is
  everywhere, add `("prompt", "login")` to `extra`, if the server takes it (OpenID Connect ones do).
- **Cancelling.** iOS's "Cancel" on its question counts as `Cancelled`, as closing the page does. In a
  Custom Tab, going back to the app (Back, or the tab's ✕) is what tells; the browser itself, with
  no Custom Tabs, the same. So does making the tab small (Chrome 124 to 136 has a button for it), and
  signing in there afterwards does nothing: the person taps again in the app.
- **The app ended under the browser.** Android may end it while the page is up; then nothing answers,
  and the person taps again. A rotation or a switch to dark mode is fine.

## Store review

Signing in shares what the server does: the app's privacy label and Data safety entry say what the
account collects. Apple asks an app with an account to let people delete it in the app, and one with
a third party's sign-in (Google, Facebook, …) to offer an equivalent that shares less, such as Sign
in with Apple. An app with only its own accounts is exempt from the second.

## Testing an app that uses it

Install a fake for the browser and one for ferrotwin-http (the server), and answer as they would:

```rust
#[derive(Default)]
struct Phone(Mutex<Vec<(u64, String)>>);

impl AuthPlatform for Phone {
    fn browse(&self, id: u64, url: String, _callback_scheme: String, _ephemeral: bool) {
        self.0.lock().unwrap().push((id, url));
    }
}

let phone = Arc::new(Phone::default());
ferrotwin_auth::install_auth_platform(phone.clone());
model.sign_in();
let (id, url) = phone.0.lock().unwrap()[0].clone();
let state = url.split(['?', '&']).find_map(|pair| pair.strip_prefix("state=")).unwrap();
ferrotwin_auth::auth_browsed(id, format!("com.example.app:/signed-in?code=c&state={state}"));
// or: ferrotwin_auth::auth_browse_failed(id, AuthError::Cancelled);
```

examples/capabilities/tests/model.rs has both, and waits for the server's answers, which come by way
of another thread. On a device, the example's Sign in screen uses a public test server
(demo.duendesoftware.com), whose page says who can sign in, and `flows/auth.sh` drives it.
