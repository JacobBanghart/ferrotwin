# Capability: sign-in with OIDC, Google and Apple (ferrotwin-auth)

**OIDC (#20) and Apple (#69) are built**, and Google but for the GoogleSignIn SDK on iOS (#68).

**Labels:** `capability`, `size: L`, `needs decision`  
**Size:** L (OIDC core M, Google M, Apple S)  
**Spec:** [docs/contributing/capabilities/sign-in.md](../capabilities/sign-in.md)

## Summary

Sign the user in with the app's own OpenID Connect or OAuth 2 server, Google, or Apple, in the platform's secure browser or account sheet (never a web view the app controls), and hand the app tokens for its server to verify. Best built in three PRs: the OIDC core first (no account needed to test), then Google, then Sign in with Apple once G2 exists.

The spec has the proposed Rust API, the platform APIs, permissions and store review, threading and lifecycle, what differs between the platforms, and a test plan. A different design starts as a change to the spec (docs/contributing/README.md, "Proposing a design change").

## Blocked by

Sign in with Apple needs G2 ([g2-entitlement-values.md](g2-entitlement-values.md)). ferrotwin-http (there) makes the token requests. Secure storage ([secure-storage.md](secure-storage.md)) is recommended alongside, to keep the refresh token.

## Before starting

- The owner's questions in the spec: Google on iOS through OIDC or the GoogleSignIn SDK (the spec recommends OIDC, which avoids G1), and OIDC first or all three at once (recommended: OIDC first).

## Acceptance

From the spec:

- [ ] `sign_in` against the test IdP returns tokens on both platforms; `refresh` returns new ones.
- [ ] Cancel → `Cancelled` on both (Auth Tab and the Custom Tab fallback both checked on
      Android: force the fallback with a browser without Auth Tab).
- [ ] A forged redirect (wrong `state`, sent with `adb shell am start -a VIEW -d "<scheme>:/…"`)
      is refused.
- [ ] Google: an id token whose audience the docs name, on an emulator with a Google account
      (manual).
- [ ] Apple: a credential on a simulator or device signed in to an Apple ID (manual, after G2);
      `apple_state` reports `Authorized`, then `Revoked` after removing the app in Settings ›
      Apple ID › Sign in with Apple.
- [ ] No client secret anywhere in the app; no web view; no token kept by the crate.
- [ ] Unit tests (most of the logic), example, flow, reference page (with the console setup for
      Google and Apple), CHANGELOG per the definition of done.

And:

- [ ] Everything in the definition of done ([capabilities.md](../capabilities.md#definition-of-done)): the crate's layout, doc comments, unit tests with a fake, both adapters, an example in `examples/capabilities` with model tests, a Maestro flow on both platforms, `scripts/verify rust swift android semver` (and `ios` on a Mac), `docs/reference/ferrotwin-<name>.md`, the README, how-it-works.md and using-ferrotwin.md tables, and a CHANGELOG entry.
