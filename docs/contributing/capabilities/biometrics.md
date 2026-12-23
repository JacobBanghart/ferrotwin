# Biometrics: `ferrotwin-biometrics`

**Built** as ferrotwin-biometrics (#18); docs/reference/ferrotwin-biometrics.md is what it does.
Where it differs from this spec: androidx.biometric 1.4 prompts from a `ComponentActivity`
(`registerForAuthenticationResult`), so there's no G7; `title` and `cancel_label` are optional (the
app's name, the system's "Cancel"), and `BiometricRequest::new(reason)` is the usual request;
`NotRecognized` is iOS's `authenticationFailed`, which Android doesn't have; `availability` doesn't
say `LockedOut` on Android, which reports `BIOMETRIC_SUCCESS` then; before
Android 11 the adapter opens the PIN screen itself (`createConfirmDeviceCredentialIntent`, a
`TwinResult`), as the library loses its answer when the activity is made again under it; and the
adapter answers `Cancelled` itself where the library loses an answer (the activity destroyed under
the prompt, or an answer that comes while it's made again).

**Size:** S–M (M with G7). **Depends on:** G7, unless androidx.biometric can
prompt from a `ComponentActivity` (below). **Pairs with:** secure storage, for secrets that need the user present (a
later step).

## Goal

The app asks "is this the phone's owner?" before something sensitive (showing a saved card,
unlocking the app after a while) with Face ID, Touch ID, a fingerprint or face unlock, and
optionally the phone's PIN or passcode as a fallback. It learns whether the user passed, cancelled
or can't use biometrics here.

A pass proves that someone who can unlock the phone is present. It doesn't encrypt anything: data
that must be unreadable without the user is secure storage's job, with a key that requires
authentication (secure-storage.md, "Open questions").

## Proposed Rust API

```rust
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq)]
pub enum BiometricKind { Face, Fingerprint, Iris, Optic }

#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq)]
pub enum BiometricAvailability {
    Ready,
    /// The hardware is there, but nothing is enrolled.
    NotEnrolled,
    /// Too many failed attempts: the phone wants its PIN or passcode first.
    LockedOut,
    /// iOS: the user refused this app Face ID (the first-use prompt, or Settings).
    Denied,
    /// No hardware, or the OS is too old.
    Unavailable,
}

#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct BiometricRequest {
    /// Why, in the app's words: iOS's localizedReason, Android's subtitle.
    pub reason: String,
    /// Android's prompt title (iOS has none; its title is the system's).
    pub title: String,
    /// Android's negative button; iOS's cancel title (localizedCancelTitle).
    pub cancel_label: String,
    /// The phone's PIN, pattern or passcode is accepted too.
    pub allow_device_credential: bool,
}

#[derive(uniffi::Enum, Clone, Debug, PartialEq)]
pub enum BiometricError {
    Cancelled,          // the user, the system (a call came in), or the app going to the background
    NotEnrolled,
    LockedOut,
    Denied,
    Unavailable,
    Busy,
    Failed { message: String },
}

/// Synchronous and cheap on both platforms: what `authenticate` would do now.
pub fn availability(allow_device_credential: bool) -> BiometricAvailability;
/// The phone's biometric, where the platform says (iOS); on Android, None unless the phone has
/// exactly one kind of sensor (PackageManager's FEATURE_FINGERPRINT / FEATURE_FACE / FEATURE_IRIS).
pub fn kind() -> Option<BiometricKind>;
/// Shows the system's prompt. `answer` runs on the UI thread, outside any action, never before this
/// returns.
pub fn authenticate(request: BiometricRequest, answer: impl FnOnce(Result<(), BiometricError>) + Send + 'static);

#[uniffi::export(with_foreign)]
pub trait BiometricsPlatform: Send + Sync {
    fn availability(&self, allow_device_credential: bool) -> BiometricAvailability;
    fn kind(&self) -> Option<BiometricKind>;
    fn authenticate(&self, id: u64, request: BiometricRequest);
}
#[uniffi::export] pub fn install_biometrics_platform(platform: Arc<dyn BiometricsPlatform>);
#[uniffi::export] pub fn biometrics_finished(id: u64, error: Option<BiometricError>);
```

`kind()` lets the app say "Use Face ID" vs "Use your fingerprint". Where it's `None`, the app
says "biometrics", as Android's own prompt does.

## Platform implementations

**iOS: LocalAuthentication**
- `LAContext.canEvaluatePolicy(_:error:)` for `availability`. The policy is
  `.deviceOwnerAuthenticationWithBiometrics`, or `.deviceOwnerAuthentication` with
  `allow_device_credential`. Errors map: `LAError.biometryNotEnrolled` → `NotEnrolled`,
  `.biometryLockout` → `LockedOut`. `.biometryNotAvailable` while `biometryType != .none` →
  `Denied`, else `Unavailable`.
- `LAContext.biometryType`: `.faceID` → `Face`, `.touchID` → `Fingerprint`, `.opticID` → `Optic`.
- `evaluatePolicy(_:localizedReason:reply:)`, with `localizedCancelTitle`, and
  `localizedFallbackTitle = ""` when device credentials aren't allowed. That hides "Enter
  Password", which would otherwise answer `.userFallback`. The reply comes on a private queue: call
  `biometrics_finished` from there; Rust moves the answer to the UI thread. `.userCancel`,
  `.systemCancel`, `.appCancel` → `Cancelled`.
- A fresh `LAContext` per call, so one success isn't reused for the next.

**Android: two options; androidx.biometric is decided** (K3 in docs/decisions.md)

| | androidx.biometric `BiometricPrompt` | the framework's `android.hardware.biometrics.BiometricPrompt` |
|---|---|---|
| Needs | a `FragmentActivity` (G7): the generated `MainActivity` is a `ComponentActivity` | any `Activity` |
| API levels | 23+ (ferrotwin's min is 26) | 28+; `setAllowedAuthenticators` 30+; device credential on 29 through the deprecated `setDeviceCredentialAllowed` |
| Vendor quirks | handled by the library (Google's recommendation) | ours |
| Cost | `androidx.biometric:biometric` + androidx.fragment | none |

**Decided: androidx.biometric, with G7 built as an opt-in.** A capability's metadata says
it needs a FragmentActivity (`android-fragment-activity = true`), and only then does the CLI
generate `MainActivity : FragmentActivity`. Apps without it keep today's goldens byte for byte.
`FragmentActivity` is a `ComponentActivity`, so `TwinResult` and the runtime are unaffected.
Before building G7, check whether androidx.biometric 1.4 (in alpha in 2025) can prompt from a
plain `ComponentActivity`. If it can, there's no G7.

With androidx.biometric:
- `BiometricManager.from(app).canAuthenticate(authenticators)` for `availability`:
  `BIOMETRIC_SUCCESS` → `Ready`, `BIOMETRIC_ERROR_NONE_ENROLLED` → `NotEnrolled`,
  `BIOMETRIC_ERROR_NO_HARDWARE`, `BIOMETRIC_ERROR_HW_UNAVAILABLE` and
  `BIOMETRIC_ERROR_SECURITY_UPDATE_REQUIRED` → `Unavailable`.
- Authenticators: `BIOMETRIC_WEAK` (this is a presence check, and many phones' face unlock is
  only Class 2), or with `DEVICE_CREDENTIAL` too. Check the combinations the library rejects on
  API 28–29 before relying on one.
- `BiometricPrompt(activity, executor, callback)` from `TwinRuntime.activity`, on the main thread
  (`TwinStart.post`). `PromptInfo` gets the title, `reason` as the subtitle, and the negative
  button (only without device credentials; with them, Android forbids one).
- `onAuthenticationError` codes: `ERROR_USER_CANCELED`, `ERROR_NEGATIVE_BUTTON` and
  `ERROR_CANCELED` → `Cancelled`; `ERROR_LOCKOUT` and `ERROR_LOCKOUT_PERMANENT` → `LockedOut`;
  `ERROR_NO_BIOMETRICS` → `NotEnrolled`. `onAuthenticationFailed` is a single failed attempt: the
  prompt stays up, so no answer yet.
- `kind()`: from `PackageManager.hasSystemFeature`, only when exactly one is present.

## Permissions, manifest, entitlements, store review

- iOS: `NSFaceIDUsageDescription` is required (iOS ends an app that uses Face ID without one):
  `ios-info = { NSFaceIDUsageDescription = "face-id-reason" }`, the app's `[biometrics]
  face-id-reason` in ferrotwin.toml. Xcode accepts it as an `INFOPLIST_KEY_` build setting, which is
  all `ios-info` writes. Confirm that on the first iOS build.
- Android: `USE_BIOMETRIC`, a normal permission. androidx.biometric's own manifest declares it.
- No entitlement. Store review: say in the app what biometrics are for; nothing is collected.

## Threading and lifecycle

- `availability` and `kind` are synchronous and fast on both (`canEvaluatePolicy`,
  `canAuthenticate`). They can run on the UI thread, e.g. from a getter that decides whether to
  show "Unlock with Face ID".
- `authenticate` posts to the main thread and returns; one prompt at a time (`Busy`).
- Backgrounding: both systems cancel the prompt when the app leaves the foreground → `Cancelled`.
  The app asks again when it comes back, if it still needs to (`on_resume`).
- Rotation (Android): androidx.biometric keeps the prompt across activity recreation, through its
  fragment. The callback must then be re-attached to the new activity, as the library's docs
  describe. That's another reason for the library.
- Process death while the prompt is up: the answer is lost, which is fine: the prompt is gone too.

## What differs between platforms, and how the API shows it

| | iOS | Android | API |
|---|---|---|---|
| Which biometric | known | usually not | `kind() -> Option` |
| App-level refusal | Face ID can be refused per app | none | `Denied` (iOS only) |
| Prompt title | the system's | the app's (`title`) | `title` documented as Android's |
| Face unlock strength | Face ID is strong | often weak (Class 2) | `BIOMETRIC_WEAK`: a presence check, documented |

## Test plan

- **Unit tests**: availability and kind pass through; the answer comes after `authenticate`
  returns, on the UI thread; a second call while one is up → `Busy`; no platform → `Unavailable`
  for both.
- **Example screen**: "Unlock" (biometrics only) and "Unlock or PIN"; status lines for
  `availability`, `kind` and the last result (`id: bio-status`).
- **Android emulator**: enrol a fingerprint (Settings › Security, with a PIN set: `adb shell
  locksettings set-pin 1234`). In the flow, tap Unlock; a wrapper script then sends
  `adb -s emulator-<port> emu finger touch 1` (a match; an unenrolled finger id fails one
  attempt), and Maestro asserts the status reads passed. Back → `Cancelled`. Five bad touches →
  `LockedOut`.
- **iOS simulator**: Features › Face ID › Enrolled. A matching or non-matching face is sent with
  `xcrun simctl spawn <udid> notifyutil -p com.apple.BiometricKit_Sim.pearl.match` (`…nomatch`),
  as far as we know. Check this on the Mac, and use the Simulator menu if it doesn't work. The
  flow taps Allow on the Face ID usage prompt the first time.
- **Real device**: none needed for the first version.

## Acceptance criteria

- [ ] `availability` reports `Ready`, `NotEnrolled` and `Unavailable` correctly on an emulator and
      a simulator set up for each.
- [ ] A match → `Ok(())`; Cancel/Back → `Cancelled`; lockout → `LockedOut`, on both.
- [ ] `allow_device_credential` lets the PIN or passcode pass on both.
- [ ] iOS: the Face ID usage prompt shows the app's `face-id-reason`; refusing it → `Denied`.
- [ ] Android: the prompt survives a rotation and still answers.
- [ ] Generated projects of apps that don't use it are unchanged (goldens), whatever G7 does.
- [ ] Unit tests, example, flow, reference page, CHANGELOG per the definition of done.
