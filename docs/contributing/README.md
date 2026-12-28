# Contributing capabilities

ferrotwin has seven capability crates (links, notifications, contacts, photos, haptics, http,
posthog). These pages are for building the next ones without having to ask how.

## Where to start

1. [docs/how-it-works.md](../how-it-works.md)'s "How it works" and "Capabilities", then [docs/opinions.md](../opinions.md) and
   [docs/versioning.md](../versioning.md).
2. [capabilities.md](capabilities.md): how a capability is built, with ferrotwin-haptics walked
   through file by file. It covers the API conventions, the rules, what the CLI can't express yet
   (G1–G8), how to test, and the definition of done.
3. Pick a spec below. Each is self-contained and can be pasted into an issue: the goal, the
   proposed Rust API, the platform APIs, permissions and store gotchas, threading and lifecycle,
   what differs between platforms, a test plan, acceptance criteria, size and dependencies.
   [issues/](issues/README.md) has an issue drafted from each spec and each CLI gap, with labels
   and a size.
4. Before coding, check its open questions and dependencies (below). A spec is a proposal: if you
   want a different design, change the spec first ("Proposing a design change").

## The specs

| Capability | Spec | Size | Needs first |
|---|---|---|---|
| Share sheet | [share.md](capabilities/share.md) | S | **Done**: ferrotwin-share (#16) |
| Secure storage | [secure-storage.md](capabilities/secure-storage.md) | M | **Done**: ferrotwin-secure (#17) |
| Biometrics | [biometrics.md](capabilities/biometrics.md) | S–M | **Done**: ferrotwin-biometrics (#18) |
| Location | [location.md](capabilities/location.md) | M (foreground), L (background) | **Done** (foreground): ferrotwin-location (#19); nothing more for background (G1 is done) |
| Sign-in (OIDC, Google, Apple) | [sign-in.md](capabilities/sign-in.md) | L (M + M + S) | OIDC **done**: ferrotwin-auth (#20). Google **done**: ferrotwin-auth-google (#68). Apple **done**: ferrotwin-auth-apple (#69) |
| Web view and in-app browser | [web-view.md](capabilities/web-view.md) | S + M | **Done**: ferrotwin-web's in-app browser and embedded view (#21) |
| Background work | [background-work.md](capabilities/background-work.md) | M | **Done** (Android run on the emulator; iOS checked by swift-check-linux, not yet on a device): ferrotwin-background (#22) |
| Remote push | [remote-push.md](capabilities/remote-push.md) | L | **Done** (messages faked on the emulator and the simulator; not yet sent through FCM or APNs): ferrotwin-push (#23) |
| Maps | [maps.md](capabilities/maps.md) | L | nothing (G4 and ferrotwin-location are done) |
| In-app purchases | [in-app-purchases.md](capabilities/in-app-purchases.md) | L | **Done** (bought from Xcode's StoreKit Testing; nothing yet from Google Play): ferrotwin-store (#25) |

S is a few days of work, M a week or two, L several weeks, for someone new to ferrotwin, including
the example, flows and docs.

## The order we'd suggest

Smallest and unblocked first, so the first one teaches the layout. Then what other capabilities
need, then what waits on CLI work or accounts.

1. **Share sheet.** No permission, no SDK, no CLI change. It's a practice run of the whole
   definition of done.
2. **Secure storage.** No CLI change. Sign-in needs it to keep refresh tokens, and most real apps
   keep a secret somewhere.
3. **Biometrics.** Small: androidx.biometric on Android (K3). Done (#18).
4. **Location (foreground).** No CLI change, and maps uses it.
5. **Sign-in**: OIDC first (done, #20), then Google (done, #68), then Apple (done, #69).
   Most apps with accounts need it.
6. **Web view**: the in-app browser first (S), then the embedded view.
7. **Background work.**
8. **Remote push**: the most-asked-for of the large ones. Done (#23).
9. **Maps**, with ferrotwin-location for the user's dot.
10. **In-app purchases**, last: the most account setup, and Android can't be tested without a Play
    Console track. Done (#25).

**CLI groundwork.** G1–G4, G6 and G8 are done (#26–#31), and G7 (a `FragmentActivity`) turned out
not to be needed. G5 is left (native arguments with values back), which the controller pattern avoids (capabilities.md, "What the CLI can't express yet").

**Built features these use:**
- **Route parameters (`#[param]`):** remote push and maps usually open a screen for one item.
- **Images from URLs (`Image(url:)`):** sign-in's profile pictures (`picture_url`) and anything a
  push shows in the app.
- **iOS shipping (`ferrotwin run ios`, `build ios --archive`, `[ios]` signing):** G2's entitlement
  values follow its signing (push's `aps-environment`, Apple sign-in), and G8's StoreKit
  configuration lives in its scheme.

## Decisions the owner should make before these are built

The spec gives the options and a recommendation. A K number is the decision's row in
[docs/decisions.md](../decisions.md); one without a row gets one, with status **open**, when it comes up.

| Spec | Decision | Answer, or recommendation |
|---|---|---|
| remote-push | APNs on iOS + FCM on Android, or FCM on both | **Decided** (K1): APNs + FCM; FCM on iOS is an opt-in (`ios-fcm`, #67) |
| maps | MapKit + Google Maps, or MapLibre on both | **Decided** (K2): MapKit + Google Maps |
| biometrics | androidx.biometric (G7, an opt-in FragmentActivity) or the framework's BiometricPrompt | **Decided** (K3): androidx.biometric, which needs no G7 |
| sign-in | Google on iOS through OIDC or the GoogleSignIn SDK; OIDC first or all three at once | **Decided** (K4, K5): OIDC first (#20), then Google (#68: OIDC on iOS by default, the SDK an opt-in) and Apple (#69) |
| all | new capabilities' screens in one shared example app (`examples/capabilities`), or one app each | one shared app |
| location | where `open_settings` lives (the capability, or `ferrotwin::platform`) | `ferrotwin::platform`, when a third capability needs it |

## Proposing a design change

The specs and docs/opinions.md say what ferrotwin does. docs/decisions.md records why, with a status
per decision:

- **decided:** settled. Build it as written.
- **direction:** decided in principle, a question remains. Build the part that's decided, and
  ask about the rest.
- **researching:** someone is finding out. Don't build on it yet.
- **open:** not yet discussed.

To change a design:

1. Open an issue, or a draft PR that edits the spec, saying what you'd change and why. Give the
   evidence: a platform doc, a measurement, a failing case.
2. The owner adds or updates the row in docs/decisions.md. A new question starts **open**.
3. Build once it's **decided** or **direction**. A PR that departs from the spec or a decision
   says so in its description and in the spec it edits.
4. If the change touches one of ferrotwin's opinions (an error, a rule ferrotwin enforces on purpose),
   change docs/opinions.md first, as that file asks.

A change that docs/versioning.md calls breaking goes in a breaking release, under **Breaking** in
the CHANGELOG, with what an app must change.
