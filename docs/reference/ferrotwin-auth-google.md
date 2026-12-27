# ferrotwin-auth-google

Sign in with Google. Android: the person picks an account in the system's own sheet (Credential
Manager), without leaving the app. iOS: they sign in on Google's page, in the system's sign-in
browser, by way of [ferrotwin-auth](ferrotwin-auth.md); the app has no Google SDK unless it
[asks for it](#googles-sdk-on-ios). Either way the app
gets an ID token for its server to verify. The app has no Kotlin or Swift for it.

A crate of its own, so that an app without it has none of Google's libraries.

**Not tried yet**: a sign-in that succeeds, which needs a Google Cloud project's OAuth clients. What was
tried is a made-up client: Google's own error page on iOS, the account sheet on Android, and leaving them.

## Setting it up

```toml
# Cargo.toml: iOS's way is ferrotwin-auth's, whose requests ferrotwin-http sends.
ferrotwin-auth = "=0.6.0"
ferrotwin-auth-google = "=0.6.0"
ferrotwin-http = "=0.6.0"
```

```toml
# ferrotwin.toml: ferrotwin-auth asks for it. Google's sign-in doesn't use it: the app id will do, or
# with that among the app's `links`, anything else of its own ("com.example.app.auth").
[auth]
redirect-scheme = "com.example.app"
```

In the [Google Cloud console](https://console.cloud.google.com/auth/clients), one project has every
client of the app:

1. **Branding**: the app's name, as Google shows it. A logo as well means Google reviews the brand first.
2. **Audience**: External, unless only your organization's own accounts may sign in. While its status is
   Testing it's for trying out, with the accounts listed there as test users. **Publish it before the
   app is released.**
3. **Clients**, these:

| Type | What it needs | Where its ID goes |
|---|---|---|
| Web application | a name; no redirect URI | `server_client_id` |
| iOS | the bundle ID (`[app] id`) | `ios_client_id` |
| Android, one for each signing key | the package name (`[app] id`) and the key's SHA-1 | nowhere: Google finds it by the app |

An Android app is signed with several keys, and each needs a client of its own:

- the debug key, one per development machine: `keytool -list -v -keystore ~/.android/debug.keystore
  -alias androiddebugkey -storepass android`;
- the upload key, for a release build installed by hand: the same with its keystore and alias;
- **Play App Signing's key**, which Google Play signs with: the SHA-1 is in the Play Console, under
  App integrity. Leaving it out is the usual reason that signing in works everywhere but in the app
  from the store.

For [Google's SDK on iOS](#googles-sdk-on-ios) there's one thing more.

No client ID is a secret. The web client has a secret as well: it stays on the server, and an ID
token doesn't need it.

## The API

```rust
use ferrotwin_auth_google::{AuthError, GoogleRequest};

let google = GoogleRequest::new("123-web.apps.googleusercontent.com", "123-ios.apps.googleusercontent.com");
ferrotwin_auth_google::sign_in(&google, |result| {
    AccountModel::shared().update(|s| match result {
        Ok(who) => s.send_to_our_server(who.id_token),
        Err(AuthError::Cancelled) => {}               // they closed it; they can tap again
        Err(e) => s.problem = e.to_string(),
    });
});
```

| | |
|---|---|
| `sign_in(&request, answer)` | shows the sheet or the page; `answer` gets a `GoogleCredential` |
| `sign_out()` | when the person signs out of the app: Android forgets which account it was |

`answer` runs once on the UI thread, outside any action, never before the call returns. One sign-in
at a time: a second is `Busy`, and the first keeps its answer.

`GoogleRequest` has a `nonce` too: a value from the app's server, which comes back in the ID token,
so the server knows it asked for this one. It goes to Google as it is, not hashed: what the server
compares is what the app was given.

`GoogleCredential`:

- `id_token`: the JWT for the server. It lasts an hour, and there's no refresh token: the session
  after that is between the app and its server (keep its token in ferrotwin-secure).
- `user`: the account (`sub`), the same on every phone and for good. Email addresses can change hands.
- `email`, `name`, `picture_url`: to show, where Google gave them.

All but the token is read from the token, and **nothing here verifies it**. `{:?}` doesn't print it.

## On the server

Verify the ID token with one of [Google's libraries](https://developers.google.com/identity/sign-in/web/backend-auth):
its signature, that it isn't over, its issuer, and that its audience (`aud`) is one of the app's. **The
audience differs by platform**, so give the library both:

| From | `aud` |
|---|---|
| Android | the web client, `server_client_id` |
| iOS | the iOS client, `ios_client_id` |
| iOS, with Google's SDK | the web client, `server_client_id` |

With a `nonce` in the request, compare the token's with the one the server gave out, and take each
once. Then the `sub` is who it is. The server takes nothing else from the app about the account.

## Google's SDK on iOS

The `ios-sdk` feature has iOS sign in with Google's own SDK (GoogleSignIn 10.1.0) rather than
by way of ferrotwin-auth. That crate and its `redirect-scheme` stay as they are above:

```toml
# Cargo.toml
ferrotwin-auth-google = { version = "=0.6.0", features = ["ios-sdk"] }
```

```toml
# ferrotwin.toml: the iOS client's "iOS URL scheme", in the console: its ID backwards.
[auth-google]
ios-url-scheme = "com.googleusercontent.apps.123-ios"
```

The API is the same, and so is Android. `server_client_id` has to be the web client's now, in an app for
iOS alone too. What changes on iOS:

- The person sees Google's page in the same sign-in browser. Whether it asks which account, when the
  browser knows one, is up to Google: its SDK has no way to say so.
- The token's audience is the web client, as on Android, so the server has one to know.
- The app has Google's SDK and the packages it brings, with their privacy manifests. It's Google
  that keeps up with its own servers then, not ferrotwin.
- Changing `ios_client_id` means changing `ios-url-scheme` too: when they differ the answer is `Failed`,
  and says which it should be.
- A browser that fails is `Cancelled`, as when the person closes it: the SDK doesn't tell them apart. In
  Guided Access it answers `Unavailable`.
- A managed account whose organization wants Google's Device Policy app on the phone isn't signed in on the
  way back from there: the person taps again.

Without a reason for it, leave it off. With it on, the crate has the SDK forget the sign-in as soon as it
ends: Google's own tokens stay out of the keychain.

## How it ends

`AuthError` is ferrotwin-auth's, and this crate names it again.

| `AuthError` | When | What the app can do |
|---|---|---|
| `Cancelled` | the person closed the sheet or the page | stay signed out; let them tap again |
| `Busy` | a sign-in is under way | nothing |
| `NoAccount` | Android: no Google account on the phone, and Google Play services too old to offer adding one (newer ones do, and closing that is `Cancelled`) | offer another way in |
| `Unavailable` | no Google Play services on Android, or too old; or the app isn't in front; or, with `ios-sdk`, Guided Access | offer another way in |
| `Network { message }` | Google couldn't be reached, or Android stopped it halfway | try again |
| `Provider`, `StateMismatch` | iOS: as in ferrotwin-auth. Not with `ios-sdk`, where they're `Failed`, or `Cancelled` when Google refused | let them tap again |
| `Failed { message }` | a client ID that isn't one, an empty nonce, an answer that isn't one, an `ios_client_id` that isn't `ios-url-scheme`'s, or what Android or Google's SDK had no better word for | log it; let them tap again |

On Android the system says little about why. With an Android client missing in the console, or a phone
that's offline, Google's sheet may answer as if there were no account or the person had closed it. The
log has its own words, under `ferrotwin`.

## What differs between platforms

- **Android's sheet is the phone's**, with the accounts that are on it. **iOS's page is the
  browser's**: accounts signed in there are listed, and iOS asks first whether the app may "use
  google.com to sign in". Both ask which account every time, after `sign_out` or not
  (with `ios-sdk` that's up to Google).
- **Without Google Play services** (some phones sold in China, some emulator images) Android's answer
  is `Unavailable`. There's no page to fall back to: a redirect to an app's own scheme is off for Google's
  Android clients unless it's turned on in the console, and Google advises against it.
- **The app ended underneath.** Android may end it while the sheet is up; then nothing answers, and
  the person taps again. A rotation or a switch to dark mode is fine. When the sheet goes without a
  word (a tapped notification brought the app to the front), the answer is `Cancelled`, a few seconds
  after the app is in front again.

## The button

Google has [rules for its button](https://developers.google.com/identity/branding-guidelines): the
words ("Sign in with Google", "Continue with Google"), the logo, and as much room as any other
sign-in's. It's an ordinary `Button` or a `Row` with an `Image` in the screen; ferrotwin has none of
its own.

## Store review

The app gets the person's name, email address, picture and account ID: the privacy label and the Data
safety entry say so if they're kept. **Apple asks an app that has Google's sign-in for its accounts to
offer an equivalent that shares less**, such as
[Sign in with Apple](ferrotwin-auth-apple.md) (App Store Review Guideline 4.8). Both stores ask any app with accounts to let people delete theirs in it, and Google Play for a web page
that does it too, which its Data safety form links to.

## Testing an app that uses it

A host test takes Android's way: install a fake for the sheet, and answer as it would.

```rust
#[derive(Default)]
struct Phone(Mutex<Vec<u64>>);

impl GooglePlatform for Phone {
    fn sign_in(&self, id: u64, _request: GoogleRequest) {
        self.0.lock().unwrap().push(id);
    }
    fn sign_out(&self) {}
}

let phone = Arc::new(Phone::default());
ferrotwin_auth_google::install_google_platform(phone.clone());
model.sign_in_with_google();
let id = phone.0.lock().unwrap()[0];
// {"sub":"42","name":"Ada"}, between a header and a signature nobody looks at.
ferrotwin_auth_google::google_signed_in(id, "e30.eyJzdWIiOiI0MiIsIm5hbWUiOiJBZGEifQ.c2ln".into());
// or: ferrotwin_auth_google::google_failed(id, GoogleFailure::Cancelled);
```

examples/capabilities has both, and a Sign in with Google button with made-up client IDs: put your own
in its src/lib.rs, and the iOS one backwards in its ferrotwin.toml (it has `ios-sdk` on), with its app id
and your debug key in the console, to see it work.
