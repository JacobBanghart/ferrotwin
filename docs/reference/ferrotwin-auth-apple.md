# ferrotwin-auth-apple

Sign in with Apple. iOS: the system's own sheet, for the Apple Account that's on the phone, and
Apple's own button for a screen. The app gets an identity token for its server to verify, and can ask
later whether the person has taken it back. Android: there is none, and it says so. The app has no
Swift or Kotlin for it.

A crate of its own, so that an app without it doesn't ask for the entitlement.

**Not tried yet**: a sign-in that succeeds, and one taken back later. They need an Apple Account on the
device. What was tried is a simulator without one: the button, iOS asking for an account, and leaving it.

## Setting it up

```toml
# Cargo.toml
ferrotwin-auth-apple = "=0.6.0"
```

Nothing goes in ferrotwin.toml. The build gives the app the entitlement
(`com.apple.developer.applesignin`), and Apple has to allow it for the app's ID:

- In the [developer portal](https://developer.apple.com/account/resources/identifiers/list), under
  Identifiers, the App ID has **Sign in with Apple** ticked, as a primary App ID. It takes a paid
  membership. Signing automatically, Xcode ticks it at the first build for a phone.
- With a provisioning profile of your own (`[ios] profile`), make it again after that: a profile has
  what the App ID had. `ferrotwin doctor` says if it's missing.
- To send mail to the addresses of people who hide theirs, the server's domain is registered there
  too, under Services › Sign in with Apple for Email Communication.

The simulator needs none of this, only an Apple Account signed in to in its Settings.

## The button

```rust
view {
    Column(gap: 12, padding: 16) {
        Native("TwinAppleButton", tap: sign_in_with_apple)
    }
}
```

It's Apple's, with the words in the app's language, black on a light screen and white on a dark one.
App Review looks at any other button that signs in with Apple: its words, logo, colors and size have
[rules](https://developer.apple.com/design/human-interface-guidelines/sign-in-with-apple). These may
be left out, and are in this order:

| | |
|---|---|
| `words:` | `"sign-in"` (the default), `"sign-up"` or `"continue"` |
| `height:` | 44, in points; from 30 to 64 |
| `radius:` | 8, of its corners |
| `color:` | `"auto"` (the default), `"black"`, `"white"` or `"outline"` (white with a black edge), for one on a background of its own |
| `enabled:` | true; a bool of the screen's, false while the app's server is busy with it, say |

It's as wide as there's room for, up to 375 points: Apple's isn't made to be wider. **On Android it shows
nothing**, and takes no room, so one screen does for both.

## The API

```rust
use ferrotwin_auth_apple::{AppleError, AppleRequest};

ferrotwin_auth_apple::sign_in(&AppleRequest::default(), |result| {
    AccountModel::shared().update(|s| match result {
        Ok(who) => {
            s.keep_apple_user(&who.user);             // ferrotwin-secure, for state()
            s.send_to_our_server(who);                // the name too: it comes this once
        }
        Err(AppleError::Cancelled) => {}              // they closed it; they can tap again
        Err(e) => s.problem = e.to_string(),
    });
});
```

| | |
|---|---|
| `sign_in(&request, answer)` | shows the sheet; `answer` gets an `AppleCredential` |
| `state(user, answer)` | is that account still signed in to the app with Apple, as the phone knows it |
| `on_revoked(handler)` | runs when they stop using Apple with the app while it's running |

Every answer comes once, on the UI thread, outside any action, never before the call returns. One
sign-in at a time: a second is `Busy`, and the first keeps its answer.

`AppleRequest` asks for the email address and the name by default (`email`, `full_name`). Its `nonce`
is a value from the app's server. Apple gets the nonce's SHA-256, in lowercase hex, and that's what is
in the identity token: the server hashes its own the same way and compares. It's this crate that hashes
it, so give it as it is. ([ferrotwin-auth-google](ferrotwin-auth-google.md)'s goes to Google unhashed.)

`AppleCredential`:

- `user`: the account, the same on every phone and in every app of the developer team.
- `identity_token`: the JWT for the server. The session after that is between the app and its server.
- `authorization_code`: for the server too, once, within five minutes (below).
- `given_name`, `family_name`, `full_name`: **only the first time they sign in to the app, ever.** Not
  after a reinstall, and not on another phone. Send them to the server with the token, and keep them
  until it has them.
- `email`: that first time only as well, and to show, not to trust: the server has it from the token,
  every time. It may be one of Apple's that forwards to theirs.

`{:?}` prints neither the token nor the code. **Nothing here verifies anything.**

When trying it out, the first time comes again after you stop using Apple with the app: in Settings,
your name › Sign in with Apple › the app.

## Later on

Ask when the app starts, from the function that ferrotwin.toml's `start` names, with the `user` it
kept. It's quick, and doesn't use the network.

```rust
fn check(user: String) {
    ferrotwin_auth_apple::state(&user, |state| match state {
        // And forget `user`, or it signs out whoever comes next, with Google say.
        AppleState::Revoked | AppleState::NotFound => AccountModel::shared().update(|s| s.sign_out()),
        // The server's to sort out, with the new `user` for the app to keep.
        AppleState::Transferred => AccountModel::shared().update(|s| s.ask_our_server_who_i_am()),
        AppleState::Authorized | AppleState::Unavailable => {}
    });
}
```

| `AppleState` | |
|---|---|
| `Authorized` | still signed in |
| `Revoked` | they stopped using Apple with the app: sign them out |
| `NotFound` | never signed in to it with the Apple Account that's on this phone, which may be someone else's now: sign them out |
| `Transferred` | the app moved to another developer team, where they have another `user`: the server [asks Apple which](https://developer.apple.com/documentation/signinwithapple/transferring-your-apps-and-users-to-another-team) |
| `Unavailable` | can't tell: Android, no Apple Account on the phone, or iOS gave no answer. No reason to sign anyone out |

Ask only about someone who signed in with Apple: of no one (an empty `user`) it can't tell. Set
`on_revoked` in the same place, and ask again from it: the system says that someone has, not who. Try
both on a phone: developers report simulators that say `Revoked` of everyone.

## On the server

Verify the identity token with a JWT library: signed by one of
[Apple's keys](https://appleid.apple.com/auth/keys), issuer (`iss`) `https://appleid.apple.com`, audience
(`aud`) the app's bundle ID, and not over. With a `nonce` in the request, compare the hashes, refuse a
token that has none, and take each once.

- **Who it is** is the token's `sub`: accounts go by that, not by an email address.
- **The email address is the token's `email`**, on every sign-in if the app asked for it once, and
  missing for some accounts. **Never take one that the app sent beside the token**: anyone can send
  theirs with somebody else's address.
- The name isn't in the token. That one is only the app's word for it: to show.

An app that lets people delete their account also has the server tell Apple, with
[its revoke call](https://developer.apple.com/documentation/signinwithapplerestapi/revoke-tokens). That
takes one of Apple's own tokens (a refresh token, say), which the server gets for the
`authorization_code` when they sign in. Both calls are signed with a key from the developer portal,
which stays on the server: never in the app.

## How it ends

| `AppleError` | When | What the app can do |
|---|---|---|
| `Cancelled` | the person closed the sheet | stay signed out; let them tap again |
| `Busy` | a sign-in is under way | nothing |
| `Unavailable` | Android; or the app isn't in front | offer another way in |
| `Failed { message }` | anything else | log it; let them tap again |

iOS says little about why. With no Apple Account on the phone it tells the person so itself, and points
them to Settings; closing that is `Failed`, with iOS's error 1000, not `Cancelled`. An app that's signed without the entitlement, or whose App ID doesn't have it, fails the
same way every time.

## Android

Apple has no sign-in for Android apps, only web pages. They send who it is to an https address of the
app's server, not to an app. An app that needs it there has its server in between: the server is the
one that signs in with Apple, and the app signs in with the server, with
[ferrotwin-auth](ferrotwin-auth.md). The audience of those identity tokens is the web's Services ID, not
the bundle ID. Many offer something else on Android instead:
[Google](ferrotwin-auth-google.md), or their own accounts.

## Store review

- **An app that has someone else's sign-in for its accounts** (Google's, say) has to offer an equivalent
  one that takes no more than a name and an email address, can hide the address, and doesn't follow
  people for advertising without asking ([App Store Review Guideline
  4.8](https://developer.apple.com/app-store/review/guidelines/#login-services)). Sign in with Apple is one.
  It has exceptions: an app with only its own accounts, or one for a school's or a company's, for some.
- **An app where people make an account** has to let them delete it there (5.1.1(v)), and Apple asks
  that the server then revokes their tokens.
- The privacy label says so if the server keeps their name, email address or user ID.

## What ends it

- **The app ended underneath.** iOS may end it while the sheet is up; then nothing answers, and the
  person taps again.
- **The crate keeps nothing.** `user` is the app's to keep; signing out of the app is the app's own, and
  Apple isn't told.

## Testing an app that uses it

A host test installs a fake, and answers as the phone would.

```rust
#[derive(Default)]
struct Phone(Mutex<Vec<u64>>);

impl ApplePlatform for Phone {
    fn sign_in(&self, id: u64, _email: bool, _full_name: bool, _hashed_nonce: Option<String>) {
        self.0.lock().unwrap().push(id);
    }
    fn state(&self, id: u64, _user: String) {
        ferrotwin_auth_apple::apple_state_is(id, AppleState::Authorized);
    }
}

let phone = Arc::new(Phone::default());
ferrotwin_auth_apple::install_apple_platform(phone.clone());
model.sign_in_with_apple();
let id = phone.0.lock().unwrap()[0];
ferrotwin_auth_apple::apple_failed(id, AppleError::Cancelled);
// or: ferrotwin_auth_apple::apple_signed_in(id, AppleCredential { … });
// or: ferrotwin_auth_apple::apple_revoked();
ferrotwin::task::settle();
```

examples/capabilities has the button and the question on its Sign in screen.
