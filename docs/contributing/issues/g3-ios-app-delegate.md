# CLI groundwork G3: an iOS application delegate capabilities can hook

**Done** in #28: built by Xcode 26.6 with a capability's `ios-delegate`, and examples/notes' flows run on
the iOS 26.5 simulator with it in place. No capability uses it yet, so its three callbacks are first
called by remote push.

**Labels:** `cli`, `size: S`  
**Size:** S  
**Spec:** [docs/contributing/capabilities.md](../capabilities.md#what-the-cli-cant-express-yet), "What the CLI can't express yet", G3

## Summary

The generated `TwinApp` has no `UIApplicationDelegate`, so nothing receives `application(_:didRegisterForRemoteNotificationsWithDeviceToken:)` or `didReceiveRemoteNotification:fetchCompletionHandler:`. Recommended shape: a generated `TwinAppDelegate` (`@UIApplicationDelegateAdaptor`) that forwards the delegate calls to the capabilities that register (`ios-delegate = "TwinPush.delegate"` in their metadata).

Needed by: remote push. It lands as its own PR, before the capability that needs it.

## Acceptance

- [x] A capability's `ios-delegate` puts a `TwinAppDelegate` into the generated App.swift, forwarding device-token registration (and its failure) and remote notifications with their completion handler to each registered delegate.
- [x] An app with no capability that registers one gets the App.swift it gets today.
- [x] ferrotwin-notifications' notification-center delegate keeps working with it in place: examples/notes' flows pass unchanged on the iOS simulator. (Their iOS 26.5 versions, #57.)
- [x] `scripts/swift-check-linux` parses it, and `scripts/verify ios` builds an example that has it. (examples/notes, given a test `ios-delegate`, built by iOS CI once; no example has one to build each time.)
- [x] Tests beside the existing ones in `crates/ferrotwin-cli` (or `crates/ferrotwin-dsl`), `scripts/verify rust swift android` passing (and `scripts/verify ios` on a Mac for anything iOS), and a CHANGELOG entry under **Added** (or **Maintainers** if no app sees it). Apps that don't use it generate exactly what they did (the goldens and the examples' generated projects unchanged). (`scripts/verify ios`: the one iOS CI build above.)
