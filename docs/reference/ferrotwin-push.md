# ferrotwin-push

Push notifications: the app's server sends a message to one phone. Either the user sees a
notification, and a tap on it opens the app where the message says, or the app's Rust gets data,
woken for a moment if it isn't in front. iOS: Apple's push service (APNs), with no SDK. Android:
Firebase Cloud Messaging (FCM). A server that speaks only FCM can have it [on iOS too](#fcm-on-ios-too).

**The app writes no Kotlin and no Swift for this**: the Firebase setup, the messaging service, the
application delegate, the entitlement and the notification shown in front are all in the crate. An
app has its settings in ferrotwin.toml and its handlers in Rust.

The server calls two APIs, APNs' and FCM's, unless iOS has FCM too; each token says which one it's for.

**Not tried yet**: a registration that succeeds, and a message sent by APNs or FCM themselves. They need
their accounts and a phone. What was tried is messages handed to an iOS simulator and an Android
emulator: in front, in the background, at a cold start, and tapped (data in the background on Android only).

## Setting it up

```toml
# Cargo.toml: ferrotwin-notifications has the permission and Android's channels.
ferrotwin-push = "=0.6.1"
ferrotwin-notifications = "=0.6.1"
```

```toml
# ferrotwin.toml
[push]
firebase-project-id = "my-app-1234"
firebase-app-id = "1:123456789012:android:0123456789abcdef"
firebase-api-key = "AIza…"
android-channel = "news"                      # for a message that names no channel
# small-icon = "assets/notification.xml"      # the status bar's icon, in place of ferrotwin's bell

[notifications]
ongoing-reason = "…"                          # ferrotwin-notifications asks for it on Android
```

**Firebase (Android).** In the [Firebase console](https://console.firebase.google.com) make a
project (free), add an Android app with `[app] id` as its package name, and copy the three values
from the project's settings. In the google-services.json it offers they are `project_id`,
`mobilesdk_app_id` and `current_key`; the file itself isn't needed. None of them is a secret: they
ship inside every app. The server's service account key is one, and never goes in the app.

**Apple (iOS).** Push needs a paid developer account. Turn on Push Notifications for the app's
identifier, sign with a provisioning profile made after that (`[ios]` in ferrotwin.toml), and make
an APNs key (`.p8`) for the server. The crate adds the `aps-environment` entitlement (`development`
in a development build, `production` in a release) and the `remote-notification` background mode.

## FCM on iOS too

By default the server calls two APIs, and the iOS app has no SDK for push. With the `ios-fcm` feature
iOS registers with FCM as well, by way of Firebase's own SDK (Firebase Messaging 13.3.0), and the server
calls FCM's alone. Messages still reach an iPhone through Apple's service: Firebase hands them on.

Take it when the server, or the service that sends for it, speaks only FCM. Otherwise leave it: it's an SDK
of several packages in the app, and Google sees every message.

```toml
# Cargo.toml
ferrotwin-push = { version = "=0.6.1", features = ["ios-fcm"] }
```

```toml
# ferrotwin.toml, beside the settings above
[push]
ios-firebase-app-id = "1:123456789012:ios:0123456789abcdef012345"
ios-firebase-api-key = "AIza…"
```

1. In the same Firebase project add an iOS app, with `[app] id` as its bundle ID, and copy the two values: in the
   GoogleService-Info.plist it offers they are `GOOGLE_APP_ID` and `API_KEY`. The file itself isn't needed.
2. In the project's settings, under Cloud Messaging, upload the APNs key (`.p8`) with its key ID and your team
   ID. It takes one for development (builds from Xcode), one for production, or both: a key made for both of
   Apple's environments goes in both. The rest of the Apple setup is as above. Without the key the app registers, and nothing arrives.
3. Build with Xcode 26.2 or later, which Firebase asks for.

The Rust API is the same, and so is Android. What changes on iOS:

- A token's `service` is `Fcm`, and it's a `fid`, as Android's. An app that had APNs tokens gets the new one at
  its next launch (`on_token`): the server then has to forget the old one, or the user hears twice.
- A message's `id` is there.
- With no network `register` may answer `Failed`, as on Android, within 30 seconds. Firebase goes on trying
  for some minutes, and so does the next launch: `on_token` hears.
- `unregister` with no network: Apple's service stops at once, so nothing arrives. Firebase may not hear
  until the server's next message to that token.
- Firebase starts when the app registers, not before. It doesn't touch the app's delegates. Its line in the log
  that "the default Firebase app has not yet been configured" is the crate asking, just before it does that.

What the server sends an iPhone is in [What the server sends](#what-the-server-sends): FCM's form, with an
`apns` part.

## The API

```rust
// In ferrotwin.toml's `start`, before any screen, so a tap that launched the app lands too:
ferrotwin_notifications::channel(Channel::new("news", "News", Importance::High));
ferrotwin_push::on_token(|token| send_to_my_server(token));
ferrotwin_push::on_opened(|message| {
    if let Some(id) = message.data.get("order") {
        navigation::push(OrderRoute { id: id.clone() });
    }
});
ferrotwin_push::on_message(|message, wake| {
    let new = refresh(&message);
    wake.finish(new);
});

// From a screen, once the user wants them:
ferrotwin_notifications::request_permission(|_allowed| {
    ferrotwin_push::register(|result| log::info!("{result:?}"));
});

// When they sign out:
ferrotwin_push::unregister();
```

- `register(answer)`: registers this phone and answers on the UI thread with a `PushToken` or a
  `PushError`. **Nothing registers before the app's first `register`**; after it, each launch
  registers again by itself, also when it answered `Failed` (no network), and `on_token` hears the
  token once there is one. It asks the user nothing: data needs no permission, and a notification
  needs `ferrotwin_notifications::request_permission`.
- `on_token(handler)`: the phone's token, each time it's new to the process: after `register`, at
  each launch after that, and when the service replaces it. Send it to the server every time, in
  place of the last one.
- `PushToken`: `service` (`Apns` or `Fcm`), `token`, and `sandbox` (APNs' sandbox: a development
  build or the simulator).
- `on_opened(handler)`: the user tapped a notification, with the app in front, behind, or not
  running. On the UI thread, after the app's start; a tap that came first waits for the handler.
- `on_message(handler)`: a message reached the app's code. **On a thread of its own, not the UI
  thread**: there may be no screen, and the work may block. It may update a screen's model
  (`…Model::shared().update(…)`). Call `wake.finish(new_data)` when done, within about 10 seconds;
  dropping `wake` finishes it too.
- `PushMessage`: `data`, the app's own keys, all text (on iOS a value that isn't text comes as
  JSON); `title` and `body`; `id`, FCM's message id. Android doesn't say the title and text when a
  notification it showed itself is tapped, and APNs' messages have no id: put what the app needs in
  `data`.
- `PushError`: `Unavailable` (no Google Play services, a simulator that can't register, no
  platform installed), `NotConfigured { message }` (iOS: signed without the entitlement; Android:
  a setting that can't be one, such as a mistyped API key), `Failed { message }` (no network, or a Firebase project
  that doesn't exist). With no network iOS doesn't fail (without `ios-fcm`): it answers once there is one.
- `unregister()`: no more pushes to this phone, and no registering at launch. Tell the server too:
  with no network, Android tells Firebase at a later launch, and messages arrive until then.

## What the server sends

The same message in both forms. `order` is the app's own key, and reaches Rust as
`message.data["order"]`.

**A notification**

| | APNs | FCM (HTTP v1) |
|---|---|---|
| Where | `POST https://api.push.apple.com/3/device/<token>`; a token with `sandbox` goes to `api.sandbox.push.apple.com` | `POST https://fcm.googleapis.com/v1/projects/<project id>/messages:send` |
| Signed with | a JWT from the `.p8` key | an OAuth token from the service account |
| Headers | `apns-topic: <bundle id>`, `apns-push-type: alert`, `apns-priority: 10` | — |

APNs:

```json
{
  "aps": { "alert": { "title": "Shipped", "body": "Order 41 is on its way" }, "sound": "default" },
  "order": "41"
}
```

FCM:

```json
{
  "message": {
    "fid": "<token>",
    "notification": { "title": "Shipped", "body": "Order 41 is on its way" },
    "data": { "order": "41" },
    "android": { "priority": "HIGH", "notification": { "channel_id": "news" } }
  }
}
```

**Data only**, for `on_message`: APNs with `apns-push-type: background` and `apns-priority: 5`

```json
{ "aps": { "content-available": 1 }, "order": "41" }
```

and FCM with no `notification`:

```json
{ "message": { "fid": "<token>", "data": { "order": "41" }, "android": { "priority": "HIGH" } } }
```

To an iPhone with `ios-fcm`, FCM's form with what Apple's service wants in `apns`: for a notification its
sound, and for data what wakes the app. One message can have both `android` and `apns`.

```json
{ "message": { "fid": "<token>",
    "notification": { "title": "Shipped", "body": "Order 41 is on its way" },
    "data": { "order": "41" },
    "apns": { "payload": { "aps": { "sound": "default" } } } } }
```

```json
{ "message": { "fid": "<token>", "data": { "order": "41" },
    "apns": { "headers": { "apns-push-type": "background", "apns-priority": "5" },
              "payload": { "aps": { "content-available": 1 } } } } }
```

- **`fid`, not `token`**: the crate registers with FCM's newer registration, a Firebase
  installation ID, since registration tokens are deprecated. A server library too old to know `fid`
  needs an update.
- FCM's `data` values must be text.
- A token that no longer works: APNs answers `410 Unregistered`, FCM `404 UNREGISTERED`. Forget it.
  APNs' `400 BadDeviceToken` is most often a sandbox token sent to production, or the reverse.
- Leave out FCM's `click_action` (no screen of the app's answers to it, so the tap does nothing) and
  `title_loc_key`/`body_loc_key` (Android's own string resources): send the text.
- A message can come twice, or late, or not at all: treat it as a hint, and fetch what matters.

## What each platform does

With `ios-fcm`, iOS is as in its column here: Apple's service delivers either way.

| | Android (FCM) | iOS (APNs) |
|---|---|---|
| A notification, app in front | shown, and `on_message` runs | the same |
| A notification, app behind or not running | shown; `on_message` doesn't run | shown; `on_message` runs only if it also has `content-available` |
| Data, app in front | `on_message` | `on_message` |
| Data, app behind | `on_message`, soon with `HIGH` priority; Android lowers it for an app that uses it without showing anything | `on_message`, when iOS chooses: it holds back all but a few an hour |
| Data, app not running | the process starts for it | the same |
| After the user force-stops or force-quits the app | nothing until it's opened again | notifications still show; no data until it's opened again |
| Time for `on_message` | about 10 seconds | about 30 seconds, and the crate answers for the app after 25 |
| The notification's channel | `channel_id`, else `[push] android-channel` | none |

Make the channels in `start`. If the app made neither the message's channel nor the default one, the
notification shows on a plain one named after the app, and the log says so.

A tapped push and a tapped alert of ferrotwin-notifications don't mix: this crate's `on_opened`
hears the server's, `ferrotwin_notifications::on_opened` the app's own. An app that watches an earlier
version's keys with `on_legacy_opened` shouldn't name one the server still sends: on Android that
handler takes it from the push.

**Treat a tap's data as a link, not an order.** On Android another app on the phone can open this one
with any data in it, as with every app on Firebase. Open the screen it names, and let the app and the
user do the rest: don't pay, delete or sign in because `on_opened` said so.

## What it doesn't do

- **Pictures and buttons.** A notification has a title and text. FCM's `image` shows only when
  the app isn't in front (Android shows that one itself), and iOS needs a second program in the app (a
  notification service extension) for one, which ferrotwin doesn't generate. Nor are there action
  buttons.
- **The Firebase console's "recipient time zone"** on iOS, with `ios-fcm`: Firebase's SDK would show such a
  message itself, later, and isn't asked to. Topics aren't there on either platform: send to tokens.
- **Phones without Google Play services**: `register` answers `Unavailable`.

## Store review

- The App Store doesn't allow marketing pushes to users who haven't opted in (guideline 4.5.4), nor
  an app that needs push to work.
- With `ios-fcm` the iOS app has Google's SDK and an installation ID of Firebase's: say so in the App
  Store's privacy answers, as for Android in Google Play's.
- Personal data in a message passes through Google or Apple: declare it in the privacy answers, or
  send only an id and let the app fetch the rest.

## Testing an app that uses it

Install a fake `PushPlatform`, and be the platform yourself:

```rust
struct Phone;
impl PushPlatform for Phone {
    fn register_device(&self) {
        push_registered(PushToken { service: PushService::Fcm, token: "t".into(), sandbox: false });
    }
    fn unregister_device(&self) {}
    fn finished(&self, _wake_id: u64, _new_data: bool) {}
}

ferrotwin_push::install_push_platform(Arc::new(Phone));
let data = HashMap::from([("order".to_owned(), "41".to_owned())]);
ferrotwin_push::push_opened(PushMessage { data, ..PushMessage::default() }); // the user taps one
ferrotwin::task::settle();                                                   // on_opened has run
```

`push_received(message, 1)` is a message for `on_message`, on its own thread: wait for `finished`.

Without a server, on examples/capabilities (its `flows/push.sh` does both):

- **iOS simulator**: `xcrun simctl push <udid> <bundle id> payload.apns`, with the JSON above: a
  notification, not data. The simulator turns a push with `content-available` into a background fetch
  without the message (Apple's FB7625283), so `on_message` for one needs an iPhone.
- **Android emulator** with a Google APIs image (not Google Play: it takes root): `adb root`, then
  send FCM's own broadcast, `adb shell am broadcast -a com.google.android.c2dm.intent.RECEIVE
  -p <app id> --es google.message_id 1 --es from 0 --es order 41`, and for a notification also
  `--es gcm.n.e 1 --es gcm.n.title Shipped --es gcm.n.body Hello`.

Registering for real needs the Firebase project, or on iOS the signed app. A simulator registers with
APNs' sandbox on a Mac with Apple silicon, but in a virtual machine (a CI runner) `register` is never
answered.
