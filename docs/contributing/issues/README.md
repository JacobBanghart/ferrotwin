# Issue drafts

GitHub issues, written but not filed: one per capability spec in [../capabilities/](../capabilities/),
and one per piece of CLI groundwork (G1–G8 in [../capabilities.md](../capabilities.md#what-the-cli-cant-express-yet)).
The owner decides which to file. Each draft has a title, labels, a size, a summary that links its
spec, what blocks it, and an acceptance checklist taken from the spec.

| Draft | Size | Labels | Blocked by |
|---|---|---|---|
| [share.md](share.md) | S | capability, good first issue | nothing |
| [secure-storage.md](secure-storage.md) | M | capability | nothing |
| [g6-doctor-capability-pins.md](g6-doctor-capability-pins.md) (done, #30) | S | cli, good first issue | nothing |
| [biometrics.md](biometrics.md) (done, #18) | S–M | capability | nothing |
| [location.md](location.md) | M | capability | nothing (phase 1) |
| [sign-in.md](sign-in.md) (OIDC done, #20; Google done but for the iOS SDK opt-in, #68) | L | capability | Google's SDK opt-in (#68): `packages` in `ios-features`; Apple (#69): an entitlement an app can leave out |
| [web-view.md](web-view.md) | S + M | capability | G4 for part 2 |
| [g1-info-plist-fragments.md](g1-info-plist-fragments.md) | S | cli | nothing |
| [g2-entitlement-values.md](g2-entitlement-values.md) | S | cli | nothing |
| [g3-ios-app-delegate.md](g3-ios-app-delegate.md) (done, #28) | S | cli | nothing |
| [g4-capability-views.md](g4-capability-views.md) | S | cli | nothing |
| [background-work.md](background-work.md) | M | capability, blocked | G1 |
| [remote-push.md](remote-push.md) | L | capability, needs decision, blocked | G1, G2, G3; the APNs/FCM decision |
| [maps.md](maps.md) | L | capability, needs decision, blocked | G4; the SDK decision |
| [g7-fragment-activity.md](g7-fragment-activity.md) (not needed) | S | cli | nothing |
| [g8-storekit-configuration.md](g8-storekit-configuration.md) | S | cli | nothing |
| [in-app-purchases.md](in-app-purchases.md) | L | capability, blocked | G8; store accounts; the app's server |
| [g5-native-callbacks-with-values.md](g5-native-callbacks-with-values.md) | S–M | cli, needs decision | decision C3; only if the controller pattern isn't enough |

The order is the one [../README.md](../README.md) suggests: small and unblocked first, the CLI
groundwork alongside, then what waits on it. Sizes are for someone new to ferrotwin, with the example,
flows and docs: S is a few days, M a week or two, L several weeks.

**Labels** to create first: `capability`, `cli`, `size: S`, `size: M`, `size: L`, `needs decision`
(an owner's decision in docs/decisions.md comes first) and `blocked` (another issue comes first).
`good first issue` is one of GitHub's defaults, and GitHub suggests those issues to newcomers.

**Filing one.** The title is the first line, without the `# `. Paste the rest as the body. Then:

- Replace the relative links with links to the default branch. They resolve there only once these
  docs are on it.
- Replace a draft's file names in "Blocked by" with the issue numbers, once those are filed.

```sh
f=docs/contributing/issues/share.md
gh issue create --title "$(head -1 "$f" | sed 's/^# //')" --body-file <(tail -n +3 "$f") \
  --label capability --label "size: S" --label "good first issue"
```
