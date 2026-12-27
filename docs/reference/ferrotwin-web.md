# ferrotwin-web

Web pages without leaving the app, two ways:

- **The in-app browser** (`browse`), for terms, a help article or a receipt: iOS's
  `SFSafariViewController`; Android's Custom Tabs (`androidx.browser`) in the user's default
  browser if it has them, else in one that does, or the browser itself where none has them.
- **A web view in a screen** (`Native("TwinWebView", …)`), for web content that's part of a
  screen: an article, a widget, a web feature the app hosts. Android's `WebView`, iOS's
  `WKWebView`, with an origin-checked bridge between the page and Rust. [The web view](#the-web-view)
  below.

Use the browser unless the page has to sit inside the screen or talk to the app.

## Setting it up

```toml
# Cargo.toml
ferrotwin-web = "=0.6.1"
```

No ferrotwin.toml keys. The crate's Android manifest declares `INTERNET` (the web view loads pages
itself; a normal permission, granted at install), and `<queries>` for the browsers that have Custom
Tabs (it picks one of them) and for those that open `https:` links (so it can tell whether the
default browser is one), which Android 11 and later need for the app to see them. It depends on
`androidx.browser` and `androidx.webkit`, and on iOS links SafariServices and WebKit. Nothing to
ask the user on either platform.

## The API

```rust
use ferrotwin_web::{browse, WebClosed, WebError};

fn open_terms(&mut self) {
    browse("https://example.com/terms", |result| {
        AboutModel::shared().update(|s| s.read_terms = result.is_ok());
    });
}
```

| | |
|---|---|
| `browse(url, answer)` | shows the page; `answer` gets `Result<WebClosed, WebError>` on the UI thread, outside any action, never before `browse` returns |

How it ends, by platform:

| | Android | iOS |
|---|---|---|
| Shown | `Ok(HandedOff)` as the tab opens: Custom Tabs report no closing | — |
| Closed (Done, or swiped away) | — | `Ok(Closed)` |

Errors:
- `NotWeb`: not an `https:` or `http:` URL with a host.
- `Busy`: a browser from an earlier call is up (iOS), or on Android not yet opened (two calls in one
  action). It keeps its answer. Android's slot frees as the tab opens, so a double tap whose taps
  both land opens two tabs, one over the other.
- `Unavailable`: no platform installed, no screen in front to show it from (on Android, the app in
  the background too: Android starts nothing from there), or no browser on the phone.
- `Failed { message }`: anything else.

What Rust checks (the URL, a platform, one browser at a time) is answered at once, without a
browser. The URL is trimmed first, and its scheme lower-cased.

## The web view

A screen shows one by name; everything else goes through Rust, keyed by that name:

```rust
use ferrotwin_web::{WebContent, WebEvent, WebSettings};

// In `start`, or before the screen shows: what the view named "article" shows and may do.
ferrotwin_web::configure("article", WebSettings {
    bridge_origins: vec!["https://help.example.com".into()],
    ..WebSettings::default()
});
ferrotwin_web::on_event("article", |event| match event {
    WebEvent::Message { message, .. } if message == "close" => ArticleModel::shared().update(|s| s.open = false),
    WebEvent::Failed { message, .. } => ArticleModel::shared().update(|s| s.error = message),
    _ => {}
});
let page = WebContent::Url { url: "https://help.example.com/a/42".into() };
if let Err(e) = ferrotwin_web::load("article", page) {
    log::warn!("the article: {e}"); // NotWeb: not an https: or http: URL
}
```

```rust
view {
    Column {
        Native("TwinWebView", web: "article", height: 480)
    }
}
```

`TwinWebView` takes `web:` (the name) and `height:` (points; default 320) and fills the width. It
has no label of its own: the screen reader reads the page, which its `<title>` names.

| | |
|---|---|
| `configure(web, settings)` | how the view behaves from now on. A page already showing keeps its JavaScript setting, and its bridge, until it loads again: a change to `bridge_origins` applies to pages loaded after it (on Android the page showing loses its bridge) |
| `load(web, content)` | a new page: shows `WebContent::Url { url }` or `WebContent::Html { html, base_url }` (HTML the app has, running as if it came from `base_url`: its relative links, its origin for the bridge; nothing is fetched for it). Now if the view is on screen, else when it appears. `Err(NotWeb)` for a URL that isn't `https:` or `http:` with a host of letters, digits, `-` and `.` (an internationalized name in its `xn--` form) or an IP address |
| `reload(web)` | loads the page again |
| `go_back(web) -> bool` | back within the view's history; `false` at its start or with no view, so a screen's `on_back` can go back itself then. On the UI thread (an action) |
| `post_message(web, message) -> bool` | sends a string to the page's `window.ferrotwin.onmessage`, if the page's origin is in `bridge_origins`; `false` (and logged) if not. A message for a page still loading waits until it finishes (64 at most), and is dropped if it finishes somewhere not listed |
| `on_event(web, handler)` | the view's events, on the UI thread, outside any action; replaces an earlier handler |
| `release(web)` | drops the platform's view and its page (a screen's `on_exit`); the next one starts from what `load` gives it. The settings and the handler stay |

`WebSettings`:
- `javascript` (default `true`).
- `bridge_origins`: origins (`https://example.com`: scheme, host, and a port other than the
  scheme's own) whose pages, in the view's main frame, get `window.ferrotwin`. Empty: no bridge.
- `allowed_hosts`: hosts the view may go to, besides the loaded content's, which is always
  allowed. A tap on a link to any other host, or to another scheme (`tel:`, `mailto:`), hands it
  to the system (the browser for a web page), reported as `LeftForBrowser`; so does a server's
  redirect of a tapped link to another host. A page going elsewhere by itself (a script, a meta
  refresh) goes nowhere. A server's redirect of what `load` or `reload` asked for is followed in
  the view (`example.com` to `www.example.com`); the bridge still goes only to its listed origins.
  iOS has no tap signal: WebKit reports a script's `click()` on a link as a link activation, so
  there a page can hand a link to the system without a tap. Nor does it mark a server's redirect:
  while the app's own load (or a tapped link) is under way, a script on the page still showing
  can take the view to another host (or hand its URL to the system).

`WebEvent`: `Started { url }` (the new page replaced the old), `Finished { url, title }`,
`Failed { url, message }` (the main frame only), `Message { origin, message }`,
`LeftForBrowser { url }`. A page loads as `Started` then `Finished`, or `Started` then `Failed`.
A link that fails before its page shows sends only `Failed`: the page before it is still there. Messages that waited for a page that failed go to it if it's showing
and its origin is listed (it may have loaded its bridge before failing).

### The bridge, in the page

The same on both platforms:

```js
window.ferrotwin.postMessage("ping");            // a string; JSON by convention
window.ferrotwin.onmessage = (message) => { … }; // what the app's post_message sends
```

`window.ferrotwin` exists only in the main frame of a page whose origin is in `bridge_origins`,
from before the page's own scripts run. Frames don't get it. What's under it is the platform's:
Android's `WebViewCompat.addWebMessageListener` object (never `addJavascriptInterface`, which
every frame and origin sees), which a listed origin's frames have too, and iOS's
`window.webkit.messageHandlers.ferrotwinBridge`, which every frame has. Both adapters check each
message's frame and origin: one from a frame, or from a page that isn't listed, is dropped. Android needs
a WebView with the web message listener and document-start scripts (androidx.webkit's
`WebViewFeature`), which current ones have; with an older one there's no bridge, and it's logged.

### What survives what

- **A configuration change** (rotation, dark mode, a new window size): the activity is recreated
  on Android, and the view with it would be. The adapter keeps one view per name, so the new
  screen gets the same page, its history, scroll and script state, without loading it again.
- **The screen going and coming back** (without `release`): the same, on both platforms.
- **A covered screen** (another pushed over it, another tab): its `on_exit` runs. Without
  `release` the page stays; with it, the view comes back empty and the screen's `on_enter` loads
  again.
- **The view off screen:** Android pauses it (`WebView.onPause`: what the WebView can, such as
  video and animations; the page's scripts go on).
- **The app in the background:** the page stays while the process lives.
- **The page's process ended** (memory, most often): a `Failed`, and the page loads again in a
  new view (iOS: the same view).
- **The process ended:** the page and its history go. Rust's `load` in `start` (or the screen's
  `on_enter`) loads it again when the view next shows.

### Safety

- No file or content access, no mixed content (an `http:` image on an `https:` page isn't
  loaded), Safe Browsing on (Android's default). iOS's App Transport Security applies: `http:`
  pages load only if the app's Info.plist allows them.
- The bridge is for origins the app lists. Treat what the page sends like user input.
- **App Store review 4.2:** an app that's mostly a web view is rejected. The view is for parts of
  an app, not for wrapping a website. The app's privacy labels must cover what its pages collect.

### What differs

- The engines: Android's WebView updates with Chrome, iOS's WebKit with the OS. Web features
  differ ([Chrome's WebView notes](https://developer.android.com/develop/ui/views/layout/webapps),
  [WebKit's](https://developer.apple.com/documentation/webkit)).
- `target="_blank"` links to an allowed host open in the view on iOS (it has no windows); on
  Android the WebView ignores the target and follows the link.
- Two `TwinWebView`s with the same name on one screen share one view: only one shows it.
- iOS's adapter is typechecked, not run: the iOS build is off in CI, and it hasn't been on a
  simulator.

## Which to use: `browse` or ferrotwin-links' `open`

- `browse` keeps the user in the app: the page sits over the screen, and Done (iOS) or Back
  (Android) returns to it.
- `ferrotwin_links::open` hands a URL to the app the platform picks for it: the browser for a web
  page, the dialer for `tel:`, Mail for `mailto:`. The user leaves the app.

Sign-in is neither: it goes through an auth session, never a page shown here.

## What differs

- **Cookies and sign-ins:** Android's Custom Tab is the user's browser, with its cookies and saved
  sign-ins. iOS's `SFSafariViewController` has Safari's autofill and Reader, but its cookies and
  website data are its own, apart from Safari's (iOS 11 and later).
- **Look:** Android's toolbar follows the system's light or dark scheme and shows the page title.
  The app's theme colour isn't applied (spec deviation). iOS shows Done and the page's address.
- **No browser with Custom Tabs (Android):** the browser itself opens the page (`ACTION_VIEW`). It
  answers `HandedOff` all the same, and the user leaves the app.
- **A fresh phone's Chrome** asks about an account the first time a tab opens.

## What survives what

- The app in the background with the browser up: iOS answers `Closed` when the user comes back and
  closes it; Android answered as it opened.
- The process ended while the browser is up: the answer is lost with Rust's state (iOS), and
  nothing reports it after the restart. Android's answer came before.

## Store review and privacy

Nothing specific. The crate collects nothing; the pages shown are the app's choice, and the app's
privacy labels cover what they do.

## Testing an app that uses it

Install a fake platform in the model tests: it records each browser and answers with
`browse_finished(id, closed)` or `browse_failed(id, error)`. For the web view it records what it's
told, and plays the adapter: `web_attached(web)` when the view shows (it's sent the settings and
the content then), and `web_event(web, event)` for what the page does.

```rust
struct Phone { browsers: Mutex<Vec<(u64, String)>>, posted: Mutex<Vec<String>> }

impl ferrotwin_web::WebPlatform for Phone {
    fn browse(&self, id: u64, url: String) {
        self.browsers.lock().unwrap().push((id, url));
    }
    fn configure(&self, _: String, _: WebSettings) {}
    fn load(&self, _: String, _: WebContent) {}
    fn reload(&self, _: String) {}
    fn go_back(&self, _: String) -> bool { false }
    fn post_message(&self, _: String, message: String) {
        self.posted.lock().unwrap().push(message);
    }
    fn release(&self, _: String) {}
}
```

examples/capabilities has "Open a page" and "Open a file" (a `file:` URL, refused in Rust), in its
model tests (`tests/model.rs`) and in a Maestro flow (`flows/web.yaml`). The flow opens the page,
waits for the toolbar's address, goes back and checks the answer.

Its web view shows HTML from the app, as `https://example.invalid` (no network): a Ping the app
answers with pong, a link to another host, and two frames that try the bridge. `flows/web-view.sh`
runs it on an Android emulator: `web-view.yaml` pings, checks a sandboxed frame has no
`window.ferrotwin` and a same-origin frame is never heard, and follows the link to the browser;
then dark mode recreates the activity, and `web-view-kept.yaml` checks the page wasn't loaded again
(it still answers with its reply) and that Reload loads it. Maestro reads a web view's content only
if the view was made during its session, so the second half asks the page through the bridge
rather than reading it.
