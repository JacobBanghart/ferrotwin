# ferrotwin-biometrics

Ask that the phone's owner is there, before something sensitive: Face ID, Touch ID, a fingerprint
or face unlock, and the phone's PIN or passcode if the app allows it. iOS: LocalAuthentication.
Android: Google's androidx.biometric. The system shows the prompt, and the app learns how it ended.

**It's a presence check, not encryption.** A pass says that someone who can unlock this phone is
holding it. A value that must be unreadable to anyone else has to be encrypted too.

## Setting it up

```toml
# Cargo.toml
ferrotwin-biometrics = "=0.6.0"
```

```toml
# ferrotwin.toml
[biometrics]
# iOS shows it the first time the app uses Face ID.
face-id-reason = "Unlock the app with your face."
```

`face-id-reason` is required: iOS ends an app that uses Face ID without one. It can be translated,
as every iOS reason (`{ t = "ns:key" }`). No entitlement. On Android the library declares
`USE_BIOMETRIC` (and `USE_FINGERPRINT`, for old versions), which the system grants without asking.

## The API

```rust
use ferrotwin_biometrics::{BiometricAvailability, BiometricError, BiometricRequest};

let request = BiometricRequest { allow_device_credential: true, ..BiometricRequest::new("Show your card") };
ferrotwin_biometrics::authenticate(request, |result| {
    CardModel::shared().update(|s| match result {
        Ok(()) => s.unlocked = true,
        Err(BiometricError::Cancelled) => {}          // stay locked; they can tap again
        Err(e) => s.problem = e.to_string(),
    });
});
```

| | |
|---|---|
| `authenticate(request, answer)` | shows the prompt; `answer` gets how it ended, once |
| `availability(allow_device_credential)` | what it could do now, without a prompt |
| `kind()` | `Face`, `Fingerprint`, `Iris` or `Optic`, for a button's label; `None` when the phone has none, or doesn't say |

`answer` runs on the UI thread, outside any action, never before `authenticate` returns. One prompt
at a time: a second call while one shows is `Busy`, and the first keeps its answer.

`BiometricRequest`:

| | iOS | Android |
|---|---|---|
| `reason` (required) | under the prompt's title with Touch ID and the passcode; Face ID shows it only once a try didn't match | the subtitle |
| `title` | not shown: iOS writes its own | the title; `None`: the app's name |
| `cancel_label` | the button that gives up; `None`: the system's "Cancel" | the same, but there's no such button with `allow_device_credential` |
| `allow_device_credential` | the passcode, after a face or finger that didn't match | the PIN, pattern or password, from the prompt's button |

With `allow_device_credential`, a phone with a PIN and no face or finger set up goes straight to the
PIN.

## How it ends

| `BiometricError` | When | What the app can do |
|---|---|---|
| `Cancelled` | the person gave up, or the system did: the app left the screen, a call came in | stay locked, and let them tap again |
| `NotRecognized` | iOS: it stopped offering tries without a match | the same |
| `LockedOut` | too many tries that didn't match | ask with `allow_device_credential`, or wait (30 seconds on Android, at first) |
| `NotEnrolled` | no face or finger is set up (nor a PIN, if it was allowed) | allow the device credential, or the app's own sign-in |
| `Denied` | iOS: the person refused this app Face ID | say where to turn it on (Settings › the app), or allow the device credential |
| `Unavailable` | no sensor, or none that works now | the app's own sign-in |
| `Busy` | a prompt is up already | nothing |
| `Failed { message }` | anything else; a blank `reason` | log it |

`BiometricAvailability` has the same `NotEnrolled`, `LockedOut`, `Denied` and `Unavailable`, or
`Ready`. It changes behind the app's back, in Settings: read it when the screen starts
(`view(on_start: …)` runs when the app comes back, too), not once at launch.

## What differs between platforms

- **Android never says `LockedOut` ahead of time.** `availability` is `Ready`, and the prompt answers
  `LockedOut`.
- **Android doesn't say which sensor it'll use.** `kind()` is what the phone has when that's one
  thing, and `None` with several. Say "biometrics" then, as Android's own prompt does.
- **A try that didn't match.** Android's prompt says so and waits for another, until `LockedOut`. iOS
  asks whether to try again, with your `cancel_label` beside it, and answers `NotRecognized` or
  `LockedOut` once it stops offering.
- **A face unlock on Android is often a weak one** (Class 2), which a photo may fool on some phones.
  It's accepted here, as this unlocks no key.

## Leaving the app

Both systems take the prompt down when the app leaves the screen, and it answers `Cancelled`. Ask
again when the person does, not from the `Cancelled` answer itself: they just said no, and on older
Android versions the last prompt's end can cancel the next one. On Android the prompt stays through
a rotation or a switch to dark mode, which make the activity again, and answers the new one. If the
system ends the app under the prompt, the prompt goes with it, and nothing answers.

On Android 8 to 10 the PIN is a screen of its own over the app, and leaving the app doesn't cancel
it: it's still there when they come back, and answers when they're done with it. (If Android opens
the app a second time instead, over the PIN, that's `Cancelled`.)

An app that locks itself should start locked and unlock on `Ok`, so that every other way out leaves
it locked.

## Store review

Nothing is collected: neither the app nor ferrotwin sees the face or the finger. So there's no App
Store privacy label or Play Data safety entry for it. Apple asks for `face-id-reason` to say what
Face ID is for in this app, and for another way in for people without it.

## Testing an app that uses it

Install a fake, and answer its prompts:

```rust
#[derive(Default)]
struct Phone(Mutex<Vec<u64>>);

impl BiometricsPlatform for Phone {
    fn availability(&self, _: bool) -> BiometricAvailability { BiometricAvailability::Ready }
    fn kind(&self) -> Option<BiometricKind> { Some(BiometricKind::Face) }
    fn authenticate(&self, id: u64, _: BiometricRequest) { self.0.lock().unwrap().push(id); }
}

let phone = Arc::new(Phone::default());
ferrotwin_biometrics::install_biometrics_platform(phone.clone());
model.show_card();                                                       // asks
let id = phone.0.lock().unwrap()[0];
ferrotwin_biometrics::biometrics_finished(id, None);                     // it's them
ferrotwin::task::settle();                                               // the answer has run
```

On a device, examples/capabilities has a Biometrics screen, and its `flows/biometrics.sh` is the
finger or the face:

- **Android emulator:** set a PIN, add a fingerprint in Settings touching the sensor with `adb emu
  finger touch 1`, and touch it the same way at the prompt. Another number is a finger that doesn't
  match.
- **iOS simulator:** Features › Face ID › Enrolled, then Matching Face or Non-matching Face. From a
  script, `xcrun simctl spawn <udid> notifyutil -p com.apple.BiometricKit_Sim.pearl.match` (or
  `.nomatch`). The simulator doesn't ask whether the app may use Face ID, so what the person sees
  the first time, and `Denied`, need an iPhone.
