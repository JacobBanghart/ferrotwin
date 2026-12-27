# ferrotwin-share

The platform's share sheet: the app hands it text, a link or files, and the user picks where they
go (Messages, Mail, a chat app, Files, Copy). Android's chooser (`Intent.createChooser` over
`ACTION_SEND`, `ACTION_SEND_MULTIPLE` for several files); iOS's `UIActivityViewController`, a
popover anchored on the screen's centre on iPad.

## Setting it up

```toml
# Cargo.toml
ferrotwin-share = "=0.6.1"
```

No ferrotwin.toml keys, no permission on either platform. The crate's Android manifest adds a
`FileProvider` (authority `<applicationId>.ferrotwin.share`, not exported) and a receiver for the
chooser's report (not exported).

## The API

```rust
use ferrotwin_share::{share, ShareItem, ShareOutcome, ShareError};

fn share_note(&mut self) {
    share(ShareItem { subject: Some("A note".into()), ..ShareItem::text(&self.body) }, |result| {
        NotesModel::shared().update(|s| s.shared = matches!(result, Ok(ShareOutcome::Shared { .. })));
    });
}
```

| | |
|---|---|
| `share(item, answer)` | shows the sheet; `answer` gets `Result<ShareOutcome, ShareError>` on the UI thread, outside any action, never before `share` returns |
| `ShareItem { text, url, files, subject }` | at least one of `text`, `url`, `files`; `ShareItem::text`, `::url`, `::file(path, mime_type)` for one of each |
| `SharedFile { path, mime_type }` | an absolute path in `ferrotwin::platform::data_dir()` or the app's cache; `mime_type` is what Android picks targets by (iOS reads the extension) |

Outcomes, and what each platform can say:

| | Android | iOS |
|---|---|---|
| A target chosen | `Shared { target: Some(package) }` | `Shared { target: Some(activity type) }` |
| Dismissed | `Ok(HandedOff)`: Android doesn't report it | `Err(Cancelled)` |
| The sheet's own Copy | `Shared { target: Some("copy") }` from Android 15, `HandedOff` before | `Shared { target: Some("com.apple.UIKit.activity.CopyToPasteboard") }` |

A target's name is the platform's: compare it only within one platform.

Errors: `Cancelled` (iOS: dismissed), `Busy` (a sheet is up already; it keeps its answer),
`Unavailable` (no platform installed, or no screen to show the sheet from), `NotShareable { path }`
(a file that isn't there, or outside the data directory and cache), `Failed { message }`
(including nothing to share). What Rust checks (something to share, a platform, the files, one
sheet at a time) is answered at once, without a sheet. The adapters can still answer `Unavailable`
(no screen in front to show it from) or `NotShareable` after `share` returns, and iOS answers
`Failed` when the chosen target reports an error.

Text and link: Android sends them as one text, the link on its own line after the text; iOS hands
the target two items. Most targets show both. The subject goes where a target has one (Mail).

## Files

Files are shared where they are, read-only: Android grants the chosen app a content URI for each
(this crate's FileProvider, serving `filesDir` and `cacheDir`), iOS a file URL. Nothing is copied,
so keep the file until the target is done with it. A file anywhere else, or a symlink out of those
directories, answers `NotShareable` before the sheet shows.

## What survives what

- The user going on to the chosen app: Android answers when the choice is made, iOS when the
  target is done (its composer sent or closed), whether or not the app is in the background.
- The process ended while the sheet or the chosen app is up (Android, behind a chat app): the
  answer is lost with Rust's state, and nothing reports it after the restart.
- A rotation on Android: the chooser's result reaches the recreated activity (`TwinResult`).

## Store review and privacy

Nothing specific. The crate collects nothing and sends nothing; what's shared goes where the user
picked. iOS's sheet doesn't offer Save to Photos, which would need
`NSPhotoLibraryAddUsageDescription`.

## Testing an app that uses it

Install a fake platform in the model tests: it records each sheet and answers with
`share_finished(id, outcome)` or `share_failed(id, error)`.

```rust
struct Phone { sheets: Mutex<Vec<(u64, ShareItem)>> }

impl ferrotwin_share::SharePlatform for Phone {
    fn show_share_sheet(&self, id: u64, item: ShareItem) {
        self.sheets.lock().unwrap().push((id, item));
    }
    fn cache_dir(&self) -> String {
        std::env::temp_dir().to_string_lossy().into_owned()
    }
}
```

A test that shares files calls `ferrotwin::platform::platform_started` first, so `data_dir()` has
a value. examples/capabilities has a screen (`tests/model.rs`) and a Maestro flow
(`flows/share.yaml`) that dismisses the sheet, copies through it and pastes the text back.
