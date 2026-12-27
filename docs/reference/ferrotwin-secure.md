# ferrotwin-secure

Small secrets (tokens, keys, a PIN's hash) kept encrypted on the phone, readable only by this app
and only on this phone. iOS: the Keychain. Android: AES-256-GCM with a key in the Android Keystore,
over files in `noBackupFilesDir`. Gone when the app is uninstalled, on both.

## Setting it up

```toml
# Cargo.toml
ferrotwin-secure = "=0.6.1"
```

No ferrotwin.toml keys, no permission, no entitlement, no Info.plist key. iOS's Keychain is the
OS's own encryption, which counts as exempt for export documentation: an app's
`ITSAppUsesNonExemptEncryption = false` stays true to it. That answer is the app's to give.

## The API

```rust
use ferrotwin_secure::{SecureAccess, SecureError};

ferrotwin_secure::set_string("refresh-token", &token, SecureAccess::AfterFirstUnlock)?;
match ferrotwin_secure::get_string("refresh-token") {
    Ok(Some(token)) => …,
    Ok(None) => …,                        // never stored, or removed
    Err(SecureError::Lost) => …,          // was there, can't be read any more: sign in again
    Err(e) => log::warn!("{e}"),
}
```

| | |
|---|---|
| `set(key, &[u8], access)`, `set_string` | stores it, replacing what was there and its access |
| `get(key) -> Option<Vec<u8>>`, `get_string` | the value, or `None` |
| `remove(key)` | removing a key that isn't there is fine |
| `clear()` | everything this app stored |

A key is 1–128 of `A-Z a-z 0-9 . _ -`; anything else is `BadKey` before the platform is asked.

**Synchronous.** Every call runs on the caller's thread and returns when it's done. A read takes
3.5–4.8 ms on an API 36 emulator after warm-up (the example screen measures it); the first use on
Android also creates the Keystore key, which the adapter does on a background thread at launch.
Read a secret once, at `start` or in `ferrotwin::task::blocking`, and keep it in memory rather than
reading it in every action.

`SecureAccess`:

| | iOS | Android |
|---|---|---|
| `AfterFirstUnlock` (default) | `kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly` | the app's credential-encrypted storage: readable from the first unlock after a restart |
| `WhenUnlocked` | `kSecAttrAccessibleWhenUnlockedThisDeviceOnly` | a key with `setUnlockedDeviceRequired` (Android 9+; before that, as `AfterFirstUnlock`) |

A background sync that needs its token while the phone is locked stores it `AfterFirstUnlock`.

Errors: `Locked` (a `WhenUnlocked` value while the phone is locked, or anything before the first
unlock), `Lost` (the value was there but its key is gone or the data is damaged; it has been
deleted, so the next `get` is `None`), `BadKey { key }`, `Unavailable` (no platform installed),
`Failed { message }` (for the log).

## What survives what

- **Process death, a restart, an app update:** everything. Nothing is kept in memory.
- **Uninstall:** nothing. Android removes the files and the Keystore keys with the app. iOS keeps
  Keychain items after an uninstall, so the adapter deletes this app's items at the first launch
  after an install (a flag in UserDefaults, which iOS removes with the app).
- **A backup, a restore, a new phone:** nothing moves. iOS items are `…ThisDeviceOnly`; Android's
  files are in `noBackupFilesDir`, which is never backed up.

## How it's stored

- iOS: generic-password items, service `<bundle id>.ferrotwin`, account = the key.
- Android: `noBackupFilesDir/ferrotwin-secure/<hex SHA-256 of the key>`, one file per value: a
  version byte, the access byte, the 12-byte IV, the ciphertext and its tag. The key's name is the
  GCM associated data, so a file copied to another key's name doesn't decrypt. Keystore aliases
  `ferrotwin.secure.v1` and `ferrotwin.secure.v1.unlocked`. No dependency (not Jetpack Security,
  which is deprecated).

## Store review and privacy

Nothing leaves the phone, so there's no App Store privacy label or Play Data safety entry for it.

## Testing an app that uses it

Install a fake in the model tests:

```rust
#[derive(Default)]
struct Store(Mutex<HashMap<String, Vec<u8>>>);

impl ferrotwin_secure::SecurePlatform for Store {
    fn store(&self, key: String, value: Vec<u8>, _: SecureAccess) -> Option<SecureError> {
        self.0.lock().unwrap().insert(key, value);
        None
    }
    fn load(&self, key: String) -> SecureRead {
        SecureRead { value: self.0.lock().unwrap().get(&key).cloned(), error: None }
    }
    fn delete(&self, key: String) -> Option<SecureError> {
        self.0.lock().unwrap().remove(&key);
        None
    }
    fn delete_all(&self) -> Option<SecureError> {
        self.0.lock().unwrap().clear();
        None
    }
}

ferrotwin_secure::install_secure_platform(Arc::new(Store::default()));
```

Return `SecureRead { value: None, error: Some(SecureError::Locked) }` from `load` to test what the
app does when it can't read. examples/capabilities has a screen, `tests/model.rs` and
`flows/secure-storage.yaml` (save, kill the app, read it back, delete).
