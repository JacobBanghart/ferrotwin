# CLI groundwork G7: an opt-in FragmentActivity on Android

**Labels:** `cli`, `size: S`, `needs decision`  
**Size:** S  
**Spec:** [docs/contributing/capabilities.md](../capabilities.md#what-the-cli-cant-express-yet), "What the CLI can't express yet", G7

**Not needed:** from 1.4, androidx.biometric prompts from a `ComponentActivity`, and
ferrotwin-biometrics (#18) does. Kept for whoever meets a library that wants a `FragmentActivity`.

## Summary

The generated `MainActivity` is a `ComponentActivity`; androidx.biometric's `BiometricPrompt` wants a `FragmentActivity`. Recommended shape: a capability's metadata says it needs one, and only then does `MainActivity` extend `FragmentActivity` (with androidx.fragment). This exists only if the biometrics decision picks androidx.biometric, and only if androidx.biometric can't prompt from a plain ComponentActivity (biometrics.md says to check 1.4 first).

Needed by: biometrics, if it uses androidx.biometric. It lands as its own PR, before the capability that needs it.

## Acceptance

- [ ] The biometrics decision is recorded in docs/decisions.md, and the check of androidx.biometric 1.4 says this is needed.
- [ ] A capability's metadata key makes `MainActivity` a `FragmentActivity`; without it, the generated MainActivity is unchanged.
- [ ] With it, back handling, rotation, `TwinResult` and an example's flows behave as before.
- [ ] Tests beside the existing ones in `crates/ferrotwin-cli` (or `crates/ferrotwin-dsl`), `scripts/verify rust swift android` passing (and `scripts/verify ios` on a Mac for anything iOS), and a CHANGELOG entry under **Added** (or **Maintainers** if no app sees it). Apps that don't use it generate exactly what they did (the goldens and the examples' generated projects unchanged).
