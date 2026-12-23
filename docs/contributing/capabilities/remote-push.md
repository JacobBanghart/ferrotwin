# Remote push: `ferrotwin-push`

**Built** as ferrotwin-push (#23); docs/reference/ferrotwin-push.md is what it does. Where it
differs from this spec: on Android it registers by Firebase installation ID (`register()`,
`onRegistered`, a message's `fid`), as FCM deprecated registration tokens in 25.1, so there's no
`getToken`, `onNewToken` or `deleteToken`; no `firebase-sender-id` (Firebase reads it from the app
ID); the channel's key is `[push] android-channel`; it depends on ferrotwin-notifications, for its
Swift; the trait's methods are `register_device` and `unregister_device` (`register` is a C
keyword, and UniFFI's C header names them); there's no `push_token`: `push_registered` is every
token, and `on_token` hears only one that's new to the process; `wake.finish()` within 10 s, not
20, which is what FCM gives `onMessageReceived`; ferrotwin-notifications' Swift has two hooks,
`remotePresented` and `remoteOpened`, for remote notifications only. FCM's broadcast can be faked
after all, by root on a Google APIs emulator, and `flows/push.sh` does.

**Size:** L: the Android side (M), the iOS side (M), and a hook in
ferrotwin-notifications (S). **Depends on:** G1, G2, G3 (built); ferrotwin-notifications (channels, the
permission, the iOS delegate). **Route parameters (`#[param]`, built):**
a tapped push usually opens a screen for one thing, which needs a route with a parameter.
**Signing (`[ios]`, built):** a push entitlement needs a provisioning profile with Push
Notifications.

## Goal

The app's server sends a message to one phone. If it's a notification, the user sees it (in the
background, the OS shows it; in front, the app's banner shows too), and tapping it opens the app
where the message says. If it's data, the app's Rust gets it, in front or woken briefly in the
background, as far as each platform allows.

## One push service or two

**Decided: A** (K1 in docs/decisions.md). B's iOS side is an opt-in, the crate's
`ios-fcm` feature (#67), built after it: Firebase's delegate proxies are off, and TwinPush hands it the
device token.

| | **A. APNs on iOS, FCM on Android** | **B. FCM on both** |
|---|---|---|
| iOS client | the OS's own (`registerForRemoteNotifications`) | Firebase's SDK (Messaging, through Swift Package Manager), which swizzles the app delegate or needs G3 anyway |
| App size on iOS | nothing added | Firebase Core and Messaging, several MB |
| Server | two APIs: APNs (a `.p8` key, HTTP/2) and FCM HTTP v1 (a service account) | one API: FCM HTTP v1, with the APNs key uploaded to Firebase |
| Fits ferrotwin | the platform's own, as every other capability | an SDK where the OS has the thing |

Why **A**: no SDK on iOS, and the token's `service` field tells the server which API to
use. Many teams pick **B** for the single server API, and the Rust API below works for either: only
`PushToken.service` changes.

## Proposed Rust API

```rust
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq)]
pub enum PushService { Apns, Fcm }

#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct PushToken {
    pub service: PushService,
    pub token: String,
    /// APNs' development environment (a debug build's entitlement); false for production and FCM.
    pub sandbox: bool,
}

#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct PushMessage {
    /// The server's id for it, where there is one (FCM's message id, APNs' apns-id isn't
    /// delivered: the app's own key in `data`).
    pub id: Option<String>,
    /// The custom key-value data (FCM `data`; APNs' keys outside `aps`), strings only.
    pub data: HashMap<String, String>,
    /// The visible part, if it had one.
    pub title: Option<String>,
    pub body: Option<String>,
}

#[derive(uniffi::Enum, Clone, Debug, PartialEq)]
pub enum PushError {
    /// No Google Play services, a simulator that can't register, or no platform installed.
    Unavailable,
    /// The project's settings in ferrotwin.toml or the entitlement are missing or wrong (APNs'
    /// "no valid aps-environment entitlement").
    NotConfigured { message: String },
    Failed { message: String },
}

/// Registers with the push service and answers with the token. Doesn't ask for the notification
/// permission: visible pushes need ferrotwin_notifications::request_permission first, data
/// pushes don't.
pub fn register(answer: impl FnOnce(Result<PushToken, PushError>) + Send + 'static);
/// A new token (FCM rotates them; a reinstall changes APNs'). Send it to the server again.
pub fn on_token(handler: impl Fn(PushToken) + Send + Sync + 'static);
/// The user tapped a remote notification: in front, in the background, or from a cold start.
/// It waits for a handler and runs on the UI thread, as ferrotwin_notifications::on_opened.
pub fn on_opened(handler: impl Fn(PushMessage) + Send + Sync + 'static);
/// A message delivered to the app's code: with the app in front (any message), or woken in the
/// background (Android data messages; iOS content-available pushes). Runs on a background thread.
/// Call `wake.finish()` when done, within about 20 s; dropping it finishes it.
pub fn on_message(handler: impl Fn(PushMessage, PushWake) + Send + Sync + 'static);
/// Stops pushes to this phone: FCM deleteToken, APNs unregisterForRemoteNotifications.
pub fn unregister();

pub struct PushWake { /* run id */ }
impl PushWake { pub fn finish(self, new_data: bool); }

#[uniffi::export(with_foreign)]
pub trait PushPlatform: Send + Sync {
    fn register(&self);
    fn unregister(&self);
    fn finished(&self, wake_id: u64, new_data: bool);
}
// Answers and events: push_registered(token), push_failed(error), push_token(token),
// push_opened(message), push_received(message, wake_id).
```

`PushWake` is the same shape as ferrotwin-background's `BackgroundRun` (finish it, or dropping it
finishes it), so the two read alike.

## How it composes with ferrotwin-notifications

- **The permission** is ferrotwin-notifications' (`POST_NOTIFICATIONS`, iOS authorization).
  ferrotwin-push never prompts.
- **Channels (Android)** are ferrotwin-notifications': the app creates them with
  `ferrotwin_notifications::channel` in `start`. The server names one in
  `android.notification.channel_id`. The default for messages that don't is a manifest meta-data
  `com.google.firebase.messaging.default_notification_channel_id` = `${ferrotwinPushChannel}`, from
  ferrotwin.toml `[push] android-default-channel`.
- **In front:**
  - iOS calls `willPresent` on `UNUserNotificationCenter`'s delegate, which TwinNotifications.swift
    owns. It already answers `[.banner, .list, .sound]` for every notification, so remote ones show
    too.
  - Android: FCM calls `onMessageReceived` and shows nothing for a notification message. The push
    adapter posts it itself with `NotificationManagerCompat`, on the message's channel, with a tap
    intent to the launcher activity carrying the data. So it looks and taps the same as one the OS
    shows in the background.
- **Taps:**
  - iOS: TwinNotifications.swift's `didReceive` handles only its own alerts (the `twinui.alert`
    key). It needs a small hook, a static `TwinNotifications.otherResponse: ((UNNotificationResponse)
    -> Void)?` it calls for anything else, which TwinPush sets in its `install`. That's a change to
    ferrotwin-notifications' Swift (not a public API: Swift adapters share the app's module).
  - Android: the OS's tap starts the launcher activity with the data as extras (and
    `google.message_id`). The push adapter reads them through `TwinRuntime.onIntent`, as
    ferrotwin-notifications does with its own extra.
- **Ids don't clash**: ferrotwin alerts use their `u32` ids under the `twinui.alert.` prefix (iOS) or
  their own tags; remote notifications use FCM's and APNs' identifiers.
- **No Gradle dependency between the two modules is needed**, and the CLI doesn't support one:
  capability modules depend only on `:bindings` and `:ferrotwin` (`android.rs`). Android channels and
  `NotificationManagerCompat` are system-wide, so the push adapter posts on a channel without
  calling ferrotwin-notifications' Kotlin.

## Platform implementations

**Android: Firebase Cloud Messaging** (`com.google.firebase:firebase-messaging`, pinned exactly:
the CLI writes `implementation("…")`, so no BoM)
- **No `google-services.json` and no Gradle plugin.** The CLI can't add either. `install` calls
  `FirebaseApp.initializeApp(context, FirebaseOptions.Builder().setProjectId(…)
  .setApplicationId(…).setApiKey(…).setGcmSenderId(…).build())`. The values come from
  `<meta-data>` placeholders from ferrotwin.toml `[push] firebase-project-id`, `firebase-app-id`,
  `firebase-api-key`, `firebase-sender-id`, read back through `PackageManager`'s
  `GET_META_DATA`. Firebase's automatic init (`FirebaseInitProvider`) finds no config and logs it.
  Remove it in the manifest with `tools:node="remove"` if that's noisy. Check both against
  Firebase's current docs.
- `FirebaseMessaging.getInstance().token` → `push_registered`. `deleteToken()` for `unregister`.
- `TwinMessagingService : FirebaseMessagingService` (in the manifest with the
  `com.google.firebase.MESSAGING_EVENT` intent-filter, not exported):
  - `onNewToken` → `push_token`.
  - `onMessageReceived(RemoteMessage)` → data messages, and notification messages in front: post
    the notification (above) if it has one, then `push_received` with a wake id. The method has
    about 10–20 s. It runs on a background thread, so it may wait for Rust's `finished` up to a
    bound rather than return at once.
  - Its work goes through `TwinStart.afterStart`, as ferrotwin-notifications' receivers do.
- High-priority data messages wake the app; Android may deprioritise them if the app never shows
  a notification for them. A force-stopped app gets nothing until opened.

**iOS: APNs** (option A)
- `UIApplication.shared.registerForRemoteNotifications()` on the main thread. The token arrives in
  `application(_:didRegisterForRemoteNotificationsWithDeviceToken:)` and failures in
  `…didFailToRegisterForRemoteNotificationsWithError:`. Both are **application delegate** methods,
  which reach the capability through `ios-delegate` (**G3**, done): its `TwinApplicationDelegate`
  gets them. The token is the `Data` as lower-case hex.
- Background data: `application(_:didReceiveRemoteNotification:fetchCompletionHandler:)` (also
  through `ios-delegate`; it needs `UIBackgroundModes` `remote-notification`, from the
  capability's `ios/Info.plist` fragment: **G1**)
  for `content-available: 1` pushes → `push_received`; Rust's `finished(new_data)` calls the
  completion handler with `.newData`/`.noData`. iOS gives about 30 s, throttles these, and doesn't
  deliver them to an app the user force-quit.
- Taps: through ferrotwin-notifications' delegate hook (above). The message is the response's
  `userInfo` minus `aps`; `title`/`body` come from `aps.alert`.
- **Entitlement `aps-environment`** = `development` or `production`: a string, so **G2**. Debug
  builds use development; App Store builds use production. G2's
  `{ debug = "development", release = "production" }` writes each (capabilities.md, `ios-entitlements`).
- **`UIBackgroundModes` = `remote-notification`** for background data pushes: **G1**.

## Permissions, manifest, entitlements, store review

- Android: from FCM's manifest, `INTERNET` and its receive permission. The service, the
  meta-data placeholders and the default channel are in this crate's manifest. Visible pushes need
  `POST_NOTIFICATIONS`, from ferrotwin-notifications.
- iOS: `aps-environment` (G2), `UIBackgroundModes` `remote-notification` (G1). The App ID needs the
  Push Notifications capability.
- Store review: no marketing pushes without opt-in (App Store 4.5.4); Play's notification policies.
  Data the server sends through Google or Apple goes in the privacy labels if it's personal.

## Threading and lifecycle

- `register` posts to the main thread (iOS requires it) and answers through `on_main`.
- `on_opened` runs on the UI thread, after the app's start, waiting for a handler: the
  cold-start case is the important one, as for ferrotwin-notifications' `on_opened`.
- `on_message` runs on a background thread with a deadline: no UI, maybe no screen. It may update
  a model if one exists, store data, or schedule an alert with ferrotwin-notifications.
- Process death: the OS starts the process for a push (FCM's service; iOS's background launch).
  Installs run, then the handler, once `start` has set it.
- A token can change at any launch: the app sends it from `on_token` every time, and the server
  replaces the old one.

## What differs between platforms, and how the API shows it

| | Android (FCM) | iOS (APNs) | API |
|---|---|---|---|
| Token | FCM registration token | APNs device token | `PushToken.service` |
| Notification in front | app posts it | delegate shows it | the same for the user |
| Background data | data messages, high priority | `content-available`, throttled, ~30 s | `on_message` with `PushWake`; "best effort" in the docs |
| After force-quit/stop | nothing until opened | data: nothing until opened; visible: shown | documented |
| Channel | per message, or the default | none | `channel_id` in the payload; ignored on iOS |

The reference page gives the two payloads side by side for the same message, which is the thing
server authors need most.

## Test plan

- **Unit tests**: `register` answers once on the UI thread; `on_opened` waits for a handler (a cold
  start) and runs on the UI thread; `on_message` runs on another thread and a dropped `PushWake`
  reports `finished`; `on_token` replaces; no platform → `Unavailable`.
- **Example screen**: "Register" (shows the token, with a copy button through
  `ferrotwin::clipboard::copy`), the last message received and the last opened (`id: push-last`).
- **iOS simulator, no account needed for display and taps**:
  `xcrun simctl push <udid> <bundle id> payload.apns` delivers a notification as if from APNs, in
  front or behind. The flow asserts the banner, taps it, and asserts `push-last`; again after
  `killApp` for the cold start. Token registration works on the simulator from Xcode 14 on Apple
  silicon (it registers with APNs' sandbox), but sending to it needs the developer account's key.
- **Android**: FCM needs a Firebase project (free) and an emulator image with Google Play
  services; sending needs a service account. A shell script with `curl` to FCM v1 is enough. FCM's
  receive intent is protected, so `adb` can't fake a delivery: without a project, only the unit
  tests and a debug-only button in the example run the adapter's code. The reference page says
  this plainly.
- **Real device**: background data delivery and throttling on iOS can only be judged on one.

## Acceptance criteria

- [x] The owner's decision (A or B) recorded in docs/decisions.md (K1).
- [x] G1 (#26), G2 (#27), G3 (#28) built, with CLI tests, and apps without push unchanged (goldens).
- [ ] `register` returns a token on an Android emulator with Play services and a Firebase test
      project, and on an iOS simulator.
- [x] A notification sent in front, in the background and to a killed app shows, and its tap
      reaches `on_opened` with the data, on both (`flows/push.sh`, the messages faked).
- [x] A data message reaches `on_message` with the app in the background on Android.
- [ ] A `content-available` one on iOS: needs a device (the simulator makes a background fetch of it,
      without the message).
- [x] ferrotwin-notifications' alerts and their taps work exactly as before (examples/notes flows
      pass unchanged).
- [x] Unit tests, example, flows, reference page (setup for Firebase and APNs, both payloads),
      CHANGELOG per the definition of done.
