//! The app being built: its ferrotwin.toml, its crate (from cargo metadata), the capabilities in
//! its dependencies, and its screens.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use syn::visit::Visit;

pub struct Project {
    /// The app crate's directory (where ferrotwin.toml is).
    pub dir: PathBuf,
    pub package: String,
    /// Its ID, as cargo's metadata has it: a dependency may have the app's name.
    pub package_id: String,
    /// What `cargo build -p` takes for it.
    pub package_spec: String,
    /// The library target's name: lib<name>.so / lib<name>.a, and UniFFI's crate name.
    pub lib: String,
    pub target_dir: PathBuf,
    pub config: Config,
    /// The ferrotwin runtime first, then each capability crate the app depends on.
    pub capabilities: Vec<Capability>,
    pub screens: Vec<ferrotwin_dsl::Screen>,
    /// The crate's theme.toml (design tokens); empty without one.
    pub theme: ferrotwin_dsl::theme::Theme,
    /// The ferrotwin-dsl the app's proc macro uses (the Rust side of every screen), as resolved.
    pub dsl: Resolved,
    /// The translations ferrotwin.toml's `[i18n]` names: the languages the OS is told about, and
    /// the words of `{ t = "ns:key" }` settings.
    pub catalog: Option<ferrotwin_dsl::i18n::Catalog>,
    /// Every ferrotwin crate in the app (`ferrotwin`, `ferrotwin-*`), as resolved: one release, or a mix.
    pub family: Vec<Resolved>,
    /// What the app's Cargo.toml asks for as `ferrotwin` (None: it gets ferrotwin through another
    /// crate).
    pub wanted: Option<Wanted>,
    /// Every UniFFI in the app, as resolved: one, or the app's own beside ferrotwin's.
    pub uniffi: Vec<String>,
}

/// Where a platform's native views are, and how its code declares one.
pub struct Natives {
    /// The folder, in the app crate and in a capability: `android/kotlin` or `ios`.
    pub dir: &'static str,
    /// A capability's folders of it in this app, its features' among them.
    pub sources: fn(&Capability) -> Vec<PathBuf>,
    /// The keyword a view is declared with: `fun` (a `@Composable`) or `struct` (a SwiftUI view).
    pub declares: &'static str,
    /// The capability metadata key listing the views it ships.
    pub key: &'static str,
    pub views: fn(&CapabilityMeta) -> &[String],
    /// The package a capability's view must be in, where the generated code imports it.
    pub package: fn(&Capability) -> Option<String>,
    /// The modifiers that keep a view from another module, as an error names them.
    pub hidden: &'static str,
}

pub const ANDROID_NATIVES: Natives =
    Natives { dir: "android/kotlin", sources: |c| c.android_kotlin(), declares: "fun", key: "android-views", views: |m| &m.android_views, package: |c| Some(c.android_namespace()), hidden: "private or internal" };
pub const IOS_NATIVES: Natives =
    Natives { dir: "ios", sources: |c| vec![c.dir.join("ios")], declares: "struct", key: "ios-views", views: |m| &m.ios_views, package: |_| None, hidden: "private or fileprivate" };

/// The native views capabilities ship, each by name with the capability, checked: each is
/// declared in the capability's folder, public, in the package it's imported from, and no name is
/// shipped twice or declared by the app too (in `app_root`). With the app's declarations.
fn shipped_views<'a>(app_root: &Path, side: &Natives, capabilities: &'a [Capability]) -> Result<(Declarations, BTreeMap<&'a str, &'a Capability>), String> {
    let (key, declares) = (side.key, side.declares);
    let app = Declarations::read(&[app_root.to_path_buf()])?;
    let mut shipped: BTreeMap<&str, &Capability> = BTreeMap::new();
    for capability in capabilities {
        let names = (side.views)(&capability.meta);
        if names.is_empty() {
            continue;
        }
        let root = capability.dir.join(side.dir);
        let own = Declarations::read(&(side.sources)(capability))?;
        for name in names {
            if let Some(other) = shipped.insert(name, capability) {
                return Err(if other.package == capability.package {
                    format!("{}: {key} lists {name} twice", capability.package)
                } else {
                    format!("native view {name}: {} and {} both ship it ({key}); one name, one view", other.package, capability.package)
                });
            }
            if app.find(declares, name) != Declared::No {
                return Err(format!(
                    "native view {name}: the app declares `{declares} {name}` in {} and {} ships it ({key}); rename the app's",
                    app_root.display(),
                    capability.package
                ));
            }
            match own.find(declares, name) {
                Declared::No => return Err(format!("{}: {key} names {name}, and nothing in {} declares `{declares} {name}`", capability.package, root.display())),
                Declared::Hidden => {
                    return Err(format!("{}: {key} names {name}, and its `{declares} {name}` in {} is {}; make it public", capability.package, root.display(), side.hidden))
                }
                Declared::Public { package } => {
                    let wanted = (side.package)(capability);
                    if wanted.is_some() && package != wanted {
                        return Err(format!(
                            "{}: {key} names {name}, declared in package {} and imported from {}: its file's package must be the capability's android-namespace",
                            capability.package,
                            package.as_deref().unwrap_or("(none)"),
                            wanted.as_deref().unwrap_or_default()
                        ));
                    }
                }
            }
        }
    }
    Ok((app, shipped))
}

/// Whether, and how, a folder declares a view.
#[derive(Debug, PartialEq)]
enum Declared {
    No,
    /// `private`, `internal` (Kotlin) or `fileprivate` (Swift): another module can't call it.
    Hidden,
    /// Callable, from the file with this `package` line (Kotlin's; None in Swift).
    Public { package: Option<String> },
}

/// Every file of a native source folder: its code (comments left out, so a comment naming a view
/// doesn't declare it) and its Kotlin `package`.
struct Declarations(Vec<(Option<String>, String)>);

impl Declarations {
    fn read(roots: &[PathBuf]) -> Result<Self, String> {
        let mut files = Vec::new();
        for root in roots.iter().filter(|root| root.is_dir()) {
            crate::util::files(root, &mut files).map_err(|e| format!("{}: {e}", root.display()))?;
        }
        Ok(Self(
            files
                .iter()
                .map(|file| {
                    let code = code_of(&std::fs::read_to_string(file).unwrap_or_default());
                    let package = code.lines().map(str::trim).find_map(|l| l.strip_prefix("package ")).map(|p| p.trim_end_matches(';').trim().to_string());
                    (package, code)
                })
                .collect(),
        ))
    }

    /// Whether it has `{declares} {name}` (`fun TwinMap(`, `fun <T> TwinMap(`, `struct TwinMap<Content>`),
    /// the name whole, and whether a modifier before it hides it from other modules.
    fn find(&self, declares: &str, name: &str) -> Declared {
        let mut found = Declared::No;
        for (package, code) in &self.0 {
            for (at, m) in code.match_indices(&format!("{declares} ")) {
                // The keyword whole: not the end of `nofun `.
                if code[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_') {
                    continue;
                }
                let mut rest = &code[at + m.len()..];
                if rest.starts_with('<') {
                    let mut depth = 0;
                    let mut previous = ' ';
                    let Some(end) = rest.char_indices().find_map(|(i, c)| {
                        // `->` in a function type's bound isn't a closing bracket.
                        depth += match (previous, c) { (_, '<') => 1, ('-', '>') => 0, (_, '>') => -1, _ => 0 };
                        previous = c;
                        (depth == 0).then_some(i)
                    }) else { continue };
                    rest = rest[end + 1..].trim_start();
                }
                if !rest.starts_with(name) || rest[name.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_') {
                    continue;
                }
                // Top level only: a member (`object Maps { fun TwinMap() }`) isn't imported by its name.
                if code[..at].matches('{').count() != code[..at].matches('}').count() {
                    continue;
                }
                // The modifiers before it, back to the end of the last declaration or statement.
                let before = code[..at].rsplit(['\n', ';', '{', '}']).next().unwrap_or("");
                if before.split_whitespace().any(|w| matches!(w, "private" | "internal" | "fileprivate")) {
                    found = Declared::Hidden;
                } else {
                    return Declared::Public { package: package.clone() };
                }
            }
        }
        found
    }
}

/// Kotlin or Swift without its comments.
fn code_of(source: &str) -> String {
    let (mut code, mut rest) = (String::new(), source);
    while let Some(at) = rest.find("//").into_iter().chain(rest.find("/*")).min() {
        code.push_str(&rest[..at]);
        let end = if rest[at..].starts_with("//") { "\n" } else { "*/" };
        rest = rest[at..].find(end).map_or("", |to| &rest[at + to + end.len()..]);
        code.push('\n');
    }
    code + rest
}

/// A package as cargo resolved it for the app.
pub struct Resolved {
    pub name: String,
    pub version: String,
    /// Where it comes from: a directory (path dependency) or the registry/git source.
    pub source: String,
}

/// Words in ferrotwin.toml: as written, or `{ t = "ns:key" }` from the catalog (so the app's name
/// and its permission prompts are localized like the rest).
#[derive(Deserialize, Clone, Debug)]
#[serde(untagged)]
pub enum Words {
    Text(String),
    Key {
        t: String,
    },
}

#[derive(Deserialize)]
pub struct Config {
    pub app: AppConfig,
    /// Capability sections ([notifications], …), read by the capability that names them.
    #[serde(flatten)]
    pub sections: BTreeMap<String, toml::Table>,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct AppConfig {
    pub id: String,
    pub name: Words,
    pub version: String,
    pub build: u32,
    pub root: String,
    /// A `#[uniffi::export] fn` in the app crate the app calls once at launch, after the runtime
    /// and the capabilities and before any screen (to open a database, install a translator).
    #[serde(default)]
    pub start: Option<String>,
    /// `start` on a thread of its own while the main thread prepares the first frame. Everything
    /// that touches the app waits for it: the first screen, links, tapped notifications, activity
    /// results, the capabilities' receivers, and what Rust posts to the main thread.
    #[serde(default)]
    pub start_in_background: bool,
    /// URL schemes the app opens (`myapp://…`); each link reaches `ferrotwin::platform::on_link`.
    #[serde(default)]
    pub links: Vec<String>,
    /// Android's minimum API level: 26 by default, 24 at the lowest. Below 26 the build adds
    /// java.time (core library desugaring) and a square launcher icon.
    #[serde(default = "default_min_sdk")]
    pub min_sdk: u32,
    /// Lets the phone back up the app's data (Android's Auto Backup and transfer to a new phone,
    /// iCloud on iOS). Off by default: what an app keeps stays on the phone unless it says
    /// otherwise.
    #[serde(default)]
    pub backup: bool,
    /// After the OS ends the app in the background, it comes back on the screens it showed
    /// (Android's saved instance state; on iOS a file written as the app goes to the background): every stack, each screen's route
    /// parameters, the chosen tabs. Off by default: a screen its opener fills in can't fill
    /// itself in a new process, and comes back empty; a screen with `#[param]`s that loads in
    /// `on_enter` can.
    #[serde(default)]
    pub restore_navigation: bool,
    /// Behind the icon on Android, where it's cut to the launcher's shape ("#RRGGBB"; white when
    /// absent).
    #[serde(default)]
    pub icon_background: Option<String>,
    /// Android's adaptive icon drawn for it, in place of assets/icon.png there (iOS keeps that):
    /// the foreground layer, a square image of all 108 dp, used as it is. Launchers show the
    /// middle 72 dp and cut it to their shape inside the middle 66.
    #[serde(default)]
    pub android_icon_foreground: Option<String>,
    /// The adaptive icon's background layer as an image (square, all 108 dp), in place of
    /// `icon-background`'s color.
    #[serde(default)]
    pub android_icon_background: Option<String>,
    /// Which ways the app turns: `any` (the default: as the phone is held) or `portrait`, on
    /// both platforms.
    #[serde(default)]
    pub orientation: Orientation,
}

#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Orientation {
    #[default]
    Any,
    Portrait,
}

/// `id` is Android's application id, iOS's bundle id, the generated code's package and a path
/// under the generated project (from which the CLI deletes what it no longer writes), so it can't
/// be just anything: `com.example.app`, at least two parts, each a letter then letters, digits or
/// `_`.
fn check_id(id: &str) -> Result<(), String> {
    let part = |part: &str| part.starts_with(|c: char| c.is_ascii_alphabetic()) && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if id.split('.').count() >= 2 && id.split('.').all(part) {
        Ok(())
    } else {
        Err(format!("ferrotwin.toml: id = \"{id}\" isn't an app id: write it like \"com.example.app\" (at least two parts, each a letter then letters, digits or `_`)"))
    }
}

/// White, behind an Android icon with no `icon-background`.
pub const DEFAULT_ICON_BACKGROUND: &str = "#FFFFFF";

/// One background behind Android's icon: a color or an image.
fn check_icon_background(app: &AppConfig) -> Result<(), String> {
    match (&app.icon_background, &app.android_icon_background) {
        (Some(color), Some(image)) => Err(format!(
            "icon-background = \"{color}\" and android-icon-background = \"{image}\": the icon has one background, a color or an image: remove one"
        )),
        _ => Ok(()),
    }
}

/// The settings of ferrotwin's own capabilities that are checked closer than being there: only in an app
/// with the capability, by `ours` (ferrotwin's crates in it). Another crate's may have the section's
/// name, with keys of its own.
fn check_sections(config: &Config, ours: &[&str]) -> Result<(), String> {
    type Check = fn(&Config) -> Result<(), String>;
    let checks: [(&str, Check); 3] = [
        ("ferrotwin-auth", check_redirect_scheme),
        ("ferrotwin-auth-google", check_google_scheme),
        ("ferrotwin-push", check_firebase_on_ios),
    ];
    checks.iter().filter(|(package, _)| ours.contains(package)).try_for_each(|(_, check)| check(config))
}

/// ferrotwin-auth's `[auth] redirect-scheme`: one Android matches (it compares them as written, and
/// browsers send them in lower case), and the redirect's alone. As one of `links` too, Android would
/// ask the person which of the app's two activities is meant.
fn check_redirect_scheme(config: &Config) -> Result<(), String> {
    let Some(auth) = config.sections.get("auth") else { return Ok(()) };
    // iOS builds without the setting, so a misspelling would show on Android only.
    if let Some(key) = auth.keys().find(|key| *key != "redirect-scheme") {
        return Err(format!("[auth] has no `{key}`: `redirect-scheme` is all there is in it"));
    }
    let Some(value) = auth.get("redirect-scheme") else { return Ok(()) };
    let scheme = value.as_str().unwrap_or_default();
    let valid = scheme.starts_with(|c: char| c.is_ascii_lowercase()) && scheme.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "+-.".contains(c));
    // With a dot (RFC 8252, 7.1): nobody else's by accident, and none of the web's or the phone's.
    if !valid || !scheme.contains('.') {
        return Err(format!(
            "[auth] redirect-scheme = {value}: a URL scheme of the app's own, without the colon, like \"com.example.app\" (a domain name in reverse, in lower case: letters, digits, `+`, `-` and at least one `.`)"
        ));
    }
    if config.app.links.iter().any(|link| link.eq_ignore_ascii_case(scheme)) {
        return Err(format!("[auth] redirect-scheme = \"{scheme}\" is in `links` too: a sign-in's redirect needs a scheme of its own"));
    }
    Ok(())
}

/// ferrotwin-auth-google's `[auth-google] ios-url-scheme`: the iOS client's ID backwards. Google's SDK
/// takes no other, and would say so only when somebody signs in.
fn check_google_scheme(config: &Config) -> Result<(), String> {
    let Some(google) = config.sections.get("auth-google") else { return Ok(()) };
    if let Some(key) = google.keys().find(|key| *key != "ios-url-scheme") {
        return Err(format!("[auth-google] has no `{key}`: `ios-url-scheme` is all there is in it"));
    }
    let Some(value) = google.get("ios-url-scheme") else { return Ok(()) };
    let scheme = value.as_str().unwrap_or_default();
    let own = scheme.strip_prefix("com.googleusercontent.apps.").unwrap_or_default();
    if own.is_empty() || !own.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
        return Err(format!(
            "[auth-google] ios-url-scheme = {value}: the iOS client's \"iOS URL scheme\" in the Google Cloud console, its ID backwards and without a colon, like \"com.googleusercontent.apps.123-abc\""
        ));
    }
    if config.app.links.iter().any(|link| link.eq_ignore_ascii_case(scheme)) {
        return Err(format!("[auth-google] ios-url-scheme = \"{scheme}\" is in `links` too: it's for the sign-in alone; remove it from `links`"));
    }
    Ok(())
}

/// ferrotwin-push's settings for Firebase on iOS (`ios-fcm`): Firebase's SDK ends the app for ones that
/// can't be right, when it registers.
fn check_firebase_on_ios(config: &Config) -> Result<(), String> {
    let Some(push) = config.sections.get("push") else { return Ok(()) };
    let check = |key: &str, good: fn(&str) -> bool, what: &str| match push.get(key) {
        Some(value) if !value.as_str().is_some_and(good) => Err(format!("[push] {key} = {value}: {what}, from the Firebase project's settings")),
        _ => Ok(()),
    };
    check(
        "ios-firebase-app-id",
        |id| {
            let parts: Vec<&str> = id.split(':').collect();
            matches!(parts[..], ["1", number, "ios", hash]
                if !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())
                    && !hash.is_empty() && hash.bytes().all(|b| b.is_ascii_hexdigit()))
        },
        "the iOS app's ID, like \"1:123456789012:ios:0123456789abcdef012345\" (GOOGLE_APP_ID in GoogleService-Info.plist)",
    )?;
    check(
        "ios-firebase-api-key",
        |key| key.len() == 39 && key.starts_with('A') && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
        "the iOS app's API key, 39 characters that start with A (API_KEY in GoogleService-Info.plist)",
    )?;
    if push.contains_key("ios-firebase-app-id") {
        check("firebase-project-id", |id| !id.is_empty(), "the project's ID")?;
    }
    Ok(())
}

/// ferrotwin's runtime and adapters run on API 24 and up.
fn check_min_sdk(min_sdk: u32) -> Result<(), String> {
    let lowest = crate::android::LOWEST_MIN_SDK;
    if min_sdk < lowest { Err(format!("min-sdk = {min_sdk}, and ferrotwin runs on API {lowest} and up: raise it")) } else { Ok(()) }
}

fn default_min_sdk() -> u32 {
    26
}

/// Each package's features in this app. `cargo metadata` can't say: it answers for the whole
/// workspace, where another member's features would count for this app.
fn app_features(manifest: &Path) -> Result<HashMap<String, HashSet<String>>, String> {
    let output = std::process::Command::new("cargo")
        .args(["tree", "-e", "normal", "--target", "all", "--prefix", "none", "-f", "{p}|{f}", "--manifest-path"])
        .arg(manifest)
        .output()
        .map_err(|e| format!("cargo tree: {e}"))?;
    if !output.status.success() {
        return Err(format!("cargo tree failed:\n{}", String::from_utf8_lossy(&output.stderr)));
    }
    Ok(parse_features(&String::from_utf8_lossy(&output.stdout)))
}

/// `cargo tree -f '{p}|{f}'`: `name v1.0.0 (/path)|a,b`, with ` (*)` where it's been listed before.
fn parse_features(tree: &str) -> HashMap<String, HashSet<String>> {
    let mut out: HashMap<String, HashSet<String>> = HashMap::new();
    for line in tree.lines() {
        let Some((package, features)) = line.trim_end_matches(" (*)").rsplit_once('|') else { continue };
        let Some(name) = package.split_whitespace().next() else { continue };
        out.entry(name.to_owned()).or_default().extend(features.split(',').filter(|f| !f.is_empty()).map(str::to_owned));
    }
    out
}

/// A crate with a `[package.metadata.ferrotwin]` section: its Rust API is a dependency like any
/// other; this says how its native side goes into the app.
pub struct Capability {
    pub package: String,
    /// The package with `-` as `_`: the Rust crate name, and UniFFI's.
    pub crate_name: String,
    pub dir: PathBuf,
    pub meta: CapabilityMeta,
    /// Its Cargo features the app turns on, as cargo resolved them for the app alone.
    pub features: HashSet<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct CapabilityMeta {
    /// Its section in ferrotwin.toml.
    pub name: String,
    pub android_namespace: Option<String>,
    #[serde(default)]
    pub android_compose: bool,
    /// `@Composable` functions it ships in its namespace's package, for a screen's
    /// `Native("Name", …)`; they need `android-compose = true`.
    #[serde(default)]
    pub android_views: Vec<String>,
    /// SwiftUI views (`struct Name: View`) it ships in its `ios/`, for a screen's `Native("Name", …)`.
    #[serde(default)]
    pub ios_views: Vec<String>,
    /// Its native code links the NDK's shared C++ runtime (whisper.cpp, built by CMake): the
    /// app ships `libc++_shared.so` beside its library.
    #[serde(default)]
    pub android_cxx_shared: bool,
    /// Called with the Application at startup.
    pub android_install: Option<String>,
    /// Manifest placeholder → key in the capability's ferrotwin.toml section.
    #[serde(default)]
    pub android_placeholders: BTreeMap<String, String>,
    /// App resource (`string/<name>` or `bool/<name>`) → key in the capability's ferrotwin.toml
    /// section, for XML a manifest placeholder can't reach (an accessibility service's
    /// `res/xml`). The app's value overrides the capability module's resource of that name.
    #[serde(default)]
    pub android_resources: BTreeMap<String, String>,
    /// Optional `true`/`false` key in the capability's ferrotwin.toml section → app resources
    /// (`string/<name>`, `bool/<name>`) written with these raw values when it's true (`@null`,
    /// `true`): a switch the capability's `res/xml` or adapter reads. Absent or false writes
    /// nothing, and the module's own resources stay.
    #[serde(default)]
    pub android_resources_if: BTreeMap<String, BTreeMap<String, String>>,
    /// Drawable → optional key in the capability's ferrotwin.toml section naming a file in the app
    /// crate (`assets/notification.xml`): the app's picture in place of the module's drawable of
    /// that name (a notification's small icon). Absent, the module's stays.
    #[serde(default)]
    pub android_drawables: BTreeMap<String, String>,
    #[serde(default)]
    pub android_dependencies: Vec<String>,
    /// Maven repositories (URLs) its dependencies come from, besides Google's and Maven Central.
    #[serde(default)]
    pub android_repositories: Vec<String>,
    /// What goes into the app only with one of the crate's features on: feature → what.
    #[serde(default)]
    pub android_features: BTreeMap<String, AndroidFeature>,
    /// Called at startup.
    pub ios_install: Option<String>,
    /// A Swift expression for its `TwinApplicationDelegate` (`TwinPush.delegate`): the app
    /// delegate's calls only UIKit's delegate gets (a remote notification's device token, a
    /// remote notification), forwarded to it.
    pub ios_delegate: Option<String>,
    #[serde(default)]
    pub ios_frameworks: Vec<String>,
    /// System libraries the app links (`-l<name>`): `c++` for C++ inside its Rust (whisper.cpp).
    #[serde(default)]
    pub ios_libraries: Vec<String>,
    #[serde(default)]
    pub ios_entitlements: crate::entitlements::IosEntitlements,
    /// Info.plist key → key in the capability's ferrotwin.toml section (a usage description).
    #[serde(default)]
    pub ios_info: BTreeMap<String, String>,
    /// Swift packages its Swift uses (the PostHog SDK): XcodeGen `packages`, linked to the app.
    #[serde(default)]
    pub ios_packages: Vec<SwiftPackage>,
    /// What goes into the iOS app only with one of the crate's features on: feature → what.
    #[serde(default)]
    pub ios_features: BTreeMap<String, IosFeature>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct IosFeature {
    /// Info.plist key → key in the capability's ferrotwin.toml section, as `ios-info`.
    #[serde(default)]
    pub info: BTreeMap<String, String>,
    /// Swift packages, as `ios-packages`.
    #[serde(default)]
    pub packages: Vec<SwiftPackage>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct AndroidFeature {
    #[serde(default)]
    pub dependencies: Vec<String>,
    #[serde(default)]
    pub repositories: Vec<String>,
    /// Its android/network-security.xml goes into the config the CLI writes for pins.
    #[serde(default)]
    pub network_security: bool,
    /// It has Kotlin of its own: `android/kotlin-<feature>/` is compiled only with it, and
    /// `android/kotlin-no-<feature>/` only without.
    #[serde(default)]
    pub kotlin: bool,
    /// Permissions the app's manifest asks for (`android.permission.READ_CONTACTS`): what an API
    /// behind the feature needs, which an app without the feature doesn't ask for.
    #[serde(default)]
    pub permissions: Vec<String>,
}

/// `{ name = "PostHog", url = "https://github.com/PostHog/posthog-ios", exact = "3.98.2" }`; the
/// product linked is the package's name. `exact` pins that version; `from` takes it or any later
/// one before the next major (SwiftPM's "up to next major"), so the SDK an app gets can move.
///
/// Unknown keys are ignored, as they were before `exact` (a capability that carried one still
/// loads); a misspelled `exact` or `from` leaves neither, which [`SwiftPackage::version`] refuses.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct SwiftPackage {
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default)]
    pub exact: Option<String>,
}

/// A capability's `[package.metadata.ferrotwin]`, read and checked; errors name its Cargo.toml.
fn capability_meta(manifest: &str, value: &serde_json::Value) -> Result<CapabilityMeta, String> {
    let meta: CapabilityMeta = serde_json::from_value(value.clone()).map_err(|e| format!("{manifest}: [package.metadata.ferrotwin]: {e}"))?;
    let featured = meta.ios_features.iter().flat_map(|(name, f)| f.packages.iter().map(move |p| (format!("ios-features.{name}.packages"), p)));
    for (key, swift) in meta.ios_packages.iter().map(|p| ("ios-packages".to_string(), p)).chain(featured) {
        swift.version().map_err(|e| format!("{manifest}: [package.metadata.ferrotwin] {key} {e}"))?;
    }
    for (key, view) in meta.android_views.iter().map(|v| ("android-views", v)).chain(meta.ios_views.iter().map(|v| ("ios-views", v))) {
        if syn::parse_str::<syn::Ident>(view).is_err() {
            return Err(format!("{manifest}: [package.metadata.ferrotwin] {key}: \"{view}\" isn't a name a screen's Native(\"…\") can give"));
        }
    }
    if !meta.android_views.is_empty() && !meta.android_compose {
        return Err(format!(
            "{manifest}: [package.metadata.ferrotwin] android-views = {:?}: views are Compose, so its module needs android-compose = true; add it",
            meta.android_views
        ));
    }
    Ok(meta)
}

/// How a Swift package's version is pinned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SwiftVersion<'a> {
    Exact(&'a str),
    From(&'a str),
}

impl SwiftPackage {
    /// Its version: one of `exact` and `from`.
    pub fn version(&self) -> Result<SwiftVersion<'_>, String> {
        match (&self.exact, &self.from) {
            (Some(exact), None) => Ok(SwiftVersion::Exact(exact)),
            (None, Some(from)) => Ok(SwiftVersion::From(from)),
            (Some(_), Some(_)) => Err(format!("{}: `exact` and `from`; give one", self.name)),
            (None, None) => Err(format!("{}: no version; give `exact = \"…\"` (or `from`)", self.name)),
        }
    }
}

impl std::fmt::Display for SwiftVersion<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            SwiftVersion::Exact(v) => write!(f, "{v} (exact)"),
            SwiftVersion::From(v) => write!(f, "{v} or later before the next major"),
        }
    }
}

impl Capability {
    /// Its Android namespace: its Gradle module's, and the Kotlin package its views are in.
    pub fn android_namespace(&self) -> String {
        self.meta.android_namespace.clone().unwrap_or_else(|| format!("dev.ferrotwin.{}", self.crate_name))
    }

    /// Its Gradle module (`:ferrotwin-notifications`).
    pub fn module(&self) -> &str {
        &self.package
    }

    /// What its features on the app's side bring: an AAR's manifest, for one, is the app's manifest.
    fn android_features(&self) -> impl Iterator<Item = &AndroidFeature> {
        self.meta.android_features.iter().filter(|(feature, _)| self.features.contains(*feature)).map(|(_, wanted)| wanted)
    }

    /// Its `android-features` that have Kotlin of their own.
    pub fn android_kotlin_features(&self) -> impl Iterator<Item = &String> {
        self.meta.android_features.iter().filter(|(_, wanted)| wanted.kotlin).map(|(feature, _)| feature)
    }

    /// The folders of its Kotlin in this app: `android/kotlin`, and for each of those features
    /// `android/kotlin-<feature>`, or without it `android/kotlin-no-<feature>`.
    pub fn android_kotlin(&self) -> Vec<PathBuf> {
        let native = self.dir.join("android");
        let of = |feature: &String| if self.features.contains(feature) { format!("kotlin-{feature}") } else { format!("kotlin-no-{feature}") };
        std::iter::once("kotlin".to_string()).chain(self.android_kotlin_features().map(of)).map(|folder| native.join(folder)).collect()
    }

    /// Its Maven dependencies in this app.
    pub fn android_dependencies(&self) -> impl Iterator<Item = &String> {
        self.meta.android_dependencies.iter().chain(self.android_features().flat_map(|f| &f.dependencies))
    }

    /// The Maven repositories they come from.
    pub fn android_repositories(&self) -> impl Iterator<Item = &String> {
        self.meta.android_repositories.iter().chain(self.android_features().flat_map(|f| &f.repositories))
    }

    /// The permissions its features on the app's side ask for.
    pub fn android_permissions(&self) -> impl Iterator<Item = &String> {
        self.android_features().flat_map(|f| &f.permissions)
    }

    /// Info.plist keys it asks for, and the ferrotwin.toml key of each: its own, then its features'.
    pub fn ios_info(&self) -> impl Iterator<Item = (&String, &String)> {
        self.meta.ios_info.iter().chain(self.ios_features().flat_map(|f| &f.info))
    }

    /// Its Swift packages in this app: its own, then its features'.
    pub fn ios_packages(&self) -> impl Iterator<Item = &SwiftPackage> {
        self.meta.ios_packages.iter().chain(self.ios_features().flat_map(|f| &f.packages))
    }

    /// What its features the app turns on bring to iOS.
    fn ios_features(&self) -> impl Iterator<Item = &IosFeature> {
        self.meta.ios_features.iter().filter(|(feature, _)| self.features.contains(*feature)).map(|(_, wanted)| wanted)
    }

    /// The Swift compilation conditions of its `ios-features` the app turns on, one each
    /// (`FERROTWIN_CONTACTS_ADDRESS_BOOK` for ferrotwin-contacts' `address-book`), sorted: its
    /// Swift writes what only a feature needs inside `#if`, so an app without the feature doesn't
    /// compile it (App Store Connect's scan reads what's compiled, not what's called).
    pub fn swift_conditions(&self) -> Vec<String> {
        let word = |s: &str| -> String { s.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() } else { '_' }).collect() };
        let name = word(&self.meta.name);
        // ios_features is a BTreeMap: sorted already.
        self.meta.ios_features.keys().filter(|f| self.features.contains(*f)).map(|f| format!("FERROTWIN_{name}_{}", word(f))).collect()
    }

    /// Whether its android/network-security.xml goes into the app's: only for a feature that needs it.
    pub fn adds_network_security(&self) -> bool {
        self.android_features().any(|f| f.network_security)
    }
}

impl Project {
    pub fn load(dir: &Path) -> Result<Project, String> {
        let dir = dir.canonicalize().map_err(|e| format!("{}: {e}", dir.display()))?;
        let config_path = dir.join("ferrotwin.toml");
        if !config_path.exists() && dir.join("twinui.toml").exists() {
            return Err(format!("{}: twinui is ferrotwin now: rename twinui.toml to ferrotwin.toml (docs/upgrading.md, \"twinui is now ferrotwin\")", dir.display()));
        }
        let config_text = std::fs::read_to_string(&config_path)
            .map_err(|e| format!("{}: {e} (an app needs a ferrotwin.toml next to its Cargo.toml)", config_path.display()))?;
        let config: Config = toml::from_str(&config_text).map_err(|e| format!("{}: {e}", config_path.display()))?;
        check_id(&config.app.id)?;
        check_min_sdk(config.app.min_sdk).map_err(|e| format!("{}: {e}", config_path.display()))?;
        check_icon_background(&config.app).map_err(|e| format!("{}: {e}", config_path.display()))?;
        if config.app.start_in_background && config.app.start.is_none() {
            return Err(format!("{}: start-in-background = true, but there's no start to run", config_path.display()));
        }

        let output = std::process::Command::new("cargo")
            .args(["metadata", "--format-version", "1", "--manifest-path"])
            .arg(dir.join("Cargo.toml"))
            .output()
            .map_err(|e| format!("cargo metadata: {e}"))?;
        if !output.status.success() {
            return Err(format!("cargo metadata failed:\n{}", String::from_utf8_lossy(&output.stderr)));
        }
        let metadata: Metadata = serde_json::from_slice(&output.stdout).map_err(|e| format!("cargo metadata: {e}"))?;

        let manifest = dir.join("Cargo.toml");
        let app = metadata
            .packages
            .iter()
            .find(|p| Path::new(&p.manifest_path) == manifest)
            .ok_or_else(|| format!("no package for {}", manifest.display()))?;
        let lib = app
            .targets
            .iter()
            .find(|t| t.kind.iter().any(|k| k == "cdylib"))
            .map(|t| t.name.replace('-', "_"))
            .ok_or_else(|| format!("{}: the app crate needs a library with crate-type [\"lib\", \"cdylib\", \"staticlib\"]", manifest.display()))?;

        // Every package the app depends on, directly or not; not its tests' (a dev-dependency
        // on a capability, for its types in a fake, doesn't put it in the app).
        let deps: HashMap<&str, Vec<&str>> = metadata
            .resolve
            .nodes
            .iter()
            .map(|n| {
                let shipped = n.deps.iter().filter(|d| d.dep_kinds.is_empty() || d.dep_kinds.iter().any(|k| k.kind.as_deref() != Some("dev")));
                (n.id.as_str(), shipped.map(|d| d.pkg.as_str()).collect())
            })
            .collect();
        let mut seen = HashSet::new();
        let mut queue = VecDeque::from([app.id.as_str()]);
        while let Some(id) = queue.pop_front() {
            if seen.insert(id) {
                queue.extend(deps.get(id).into_iter().flatten());
            }
        }

        let mut features = app_features(&manifest)?;
        let mut capabilities = Vec::new();
        for package in metadata.packages.iter().filter(|p| seen.contains(p.id.as_str())) {
            if package.metadata.as_ref().is_some_and(|m| m.get("twinui").is_some() && m.get("ferrotwin").is_none()) {
                return Err(format!("{}: [package.metadata.twinui] is [package.metadata.ferrotwin] now (docs/upgrading.md, \"twinui is now ferrotwin\")", package.manifest_path));
            }
            let Some(ferrotwin) = package.metadata.as_ref().and_then(|m| m.get("ferrotwin")) else { continue };
            let meta = capability_meta(package.manifest_path.as_str(), ferrotwin)?;
            capabilities.push(Capability {
                package: package.name.clone(),
                crate_name: package.name.replace('-', "_"),
                dir: Path::new(&package.manifest_path).parent().unwrap().to_path_buf(),
                meta,
                features: features.remove(&package.name).unwrap_or_default(),
            });
        }
        capabilities.sort_by(|a, b| (a.package != "ferrotwin", &a.package).cmp(&(b.package != "ferrotwin", &b.package)));
        if capabilities.first().is_none_or(|c| c.package != "ferrotwin") {
            return Err("the app doesn't depend on ferrotwin".into());
        }

        // The proc macro writes each screen's Rust from the app's ferrotwin-dsl; this CLI writes its
        // Kotlin and Swift from its own. Different emitters give a model and views that don't
        // agree (names, change notifications), found at best by Gradle and at worst at run time.
        let dsl = metadata
            .packages
            .iter()
            .find(|p| p.name == "ferrotwin-dsl" && seen.contains(p.id.as_str()))
            .map(Package::resolved)
            .ok_or("the app doesn't depend on ferrotwin-dsl (through ferrotwin)")?;
        let mut family: Vec<Resolved> = metadata
            .packages
            .iter()
            .filter(|p| seen.contains(p.id.as_str()) && p.ours())
            .map(Package::resolved)
            .collect();
        family.sort_by(|a, b| (a.name != "ferrotwin", &a.name).cmp(&(b.name != "ferrotwin", &b.name)));
        let ours: Vec<&str> = family.iter().map(|p| p.name.as_str()).collect();
        check_sections(&config, &ours).map_err(|e| format!("{}: {e}", config_path.display()))?;
        let wanted = app.dependencies.iter().find(|d| d.name == "ferrotwin").map(DepSpec::wanted);
        let mut uniffi: Vec<String> =
            metadata.packages.iter().filter(|p| p.name == "uniffi" && seen.contains(p.id.as_str())).map(|p| p.version.clone()).collect();
        uniffi.sort();
        uniffi.dedup();

        // A screen the CLI can't read may be one written for another ferrotwin: say so.
        let screens = find_screens(&dir).map_err(|e| match version_problem(&dsl) {
            Some(problem) => format!("{e}\n(and: {problem})"),
            None => e,
        })?;
        let theme = ferrotwin_dsl::theme::Theme::load(&dir)?;
        let catalog = ferrotwin_dsl::i18n::Catalog::load(&dir)?;
        let problems = catalog.as_ref().map(ferrotwin_dsl::i18n::Catalog::parity).unwrap_or_default();
        for problem in problems.iter().take(20) {
            eprintln!("ferrotwin: i18n: {problem}");
        }
        if problems.len() > 20 {
            eprintln!("ferrotwin: i18n: … and {} more", problems.len() - 20);
        }
        if !screens.iter().any(|s| s.name == config.app.root) {
            let names: Vec<_> = screens.iter().map(|s| s.name.to_string()).collect();
            return Err(format!("ferrotwin.toml: root = \"{}\", but the screens are: {}", config.app.root, names.join(", ")));
        }

        Ok(Project {
            dir,
            package: app.name.clone(),
            package_id: app.id.clone(),
            package_spec: package_spec(app, &metadata.packages),
            lib,
            target_dir: PathBuf::from(metadata.target_directory),
            config,
            capabilities,
            screens,
            theme,
            dsl,
            catalog,
            family,
            wanted,
            uniffi,
        })
        .and_then(|project| {
            project.words(&project.config.app.name, None).map_err(|e| format!("ferrotwin.toml [app] name: {e}"))?;
            Ok(project)
        })
    }

    /// `words` in `locale` (None: the source language).
    pub fn words(&self, words: &Words, locale: Option<&str>) -> Result<String, String> {
        match words {
            Words::Text(text) => Ok(text.clone()),
            Words::Key { t } => {
                let catalog = self.catalog.as_ref().ok_or_else(|| format!("{{ t = \"{t}\" }} needs a catalog: [i18n] in ferrotwin.toml"))?;
                let locale = locale.unwrap_or(&catalog.source);
                catalog.text(locale, t).map(str::to_owned).ok_or_else(|| format!("no `{t}` in the catalog ({})", catalog.source))
            }
        }
    }

    /// The locales the OS is told the app has: the shipped ones in a release build, every one
    /// in the catalog in a debug build (the source first).
    pub fn locales(&self, release: bool) -> Vec<String> {
        let Some(catalog) = &self.catalog else { return Vec::new() };
        let mut locales = vec![catalog.source.clone()];
        let all: Vec<&String> = if release { catalog.shipped.iter().collect() } else { catalog.locales.keys().collect() };
        locales.extend(all.into_iter().filter(|l| **l != catalog.source).cloned());
        locales
    }

    /// Where the generated native projects go: target/ferrotwin/<app>/<platform>.
    pub fn out_dir(&self, platform: &str) -> PathBuf {
        self.target_dir.join("ferrotwin").join(&self.package).join(platform)
    }

    /// The native views a screen can name, `Native("Name", …)`: the app's own, each in its crate's
    /// `android/kotlin/` (`fun Name(`) or `ios/` (`struct Name`), as `side` says, and the ones
    /// capabilities ship (android-views or ios-views), each in the capability's folder. A missing
    /// one is an error with the stub the screen calls, rather than a compiler's later; so is a
    /// name two of them declare.
    pub fn check_natives(&self, side: &Natives, stubs: impl Fn(&ferrotwin_dsl::Screen) -> Vec<(String, String)>) -> Result<(), String> {
        let root = self.dir.join(side.dir);
        let (app, shipped) = shipped_views(&root, side, &self.capabilities)?;
        let declares = side.declares;
        let missing: Vec<String> = self
            .screens
            .iter()
            .flat_map(|screen| stubs(screen).into_iter().map(move |stub| (screen.name.to_string(), stub)))
            .filter(|(_, (name, _))| app.find(declares, name) == Declared::No && !shipped.contains_key(name.as_str()))
            .map(|(screen, (name, stub))| {
                // A capability with it for the other platform only.
                let elsewhere = self
                    .capabilities
                    .iter()
                    .find(|c| c.meta.android_views.contains(&name) || c.meta.ios_views.contains(&name))
                    .map(|c| format!(" ({} ships it, but not in its {})", c.package, side.key))
                    .unwrap_or_default();
                format!(
                    "Native(\"{name}\") in {screen}: nothing in {} declares `{declares} {name}`, and no capability lists it in {}{elsewhere}; {screen} calls\n\n{stub}",
                    root.display(),
                    side.key
                )
            })
            .collect();
        if missing.is_empty() { Ok(()) } else { Err(missing.join("\n\n")) }
    }

    /// The views capabilities ship for Android, each with the Kotlin package it's in.
    pub fn android_views(&self) -> BTreeMap<String, String> {
        self.capabilities
            .iter()
            .flat_map(|c| c.meta.android_views.iter().map(move |view| (view.clone(), c.android_namespace())))
            .collect()
    }

    /// The app's icon (assets/icon.png in the crate): square, 1024 px, no transparency.
    pub fn icon(&self) -> Option<PathBuf> {
        Some(self.dir.join("assets/icon.png")).filter(|p| p.is_file())
    }

    /// A file in the app crate that a top-level key of ferrotwin.toml names (`value`): None when
    /// it's absent, an error when it names no file.
    pub fn app_file(&self, key: &str, value: Option<&str>) -> Result<Option<PathBuf>, String> {
        let Some(relative) = value else { return Ok(None) };
        let path = self.dir.join(relative);
        if !path.is_file() {
            return Err(format!("ferrotwin.toml {key} = \"{relative}\": no such file in {}", self.dir.display()));
        }
        Ok(Some(path))
    }

    /// The host build of the app's library, which the bindings are generated from.
    pub fn host_library(&self) -> PathBuf {
        let file = if cfg!(target_os = "macos") { format!("lib{}.dylib", self.lib) } else { format!("lib{}.so", self.lib) };
        self.target_dir.join("debug").join(file)
    }

    /// A value from a capability's section of ferrotwin.toml, required, in the source language. A
    /// list of names (`jobs = ["sync", "cleanup"]`: letters, digits, `-`, `_`, `.`) is its items, a
    /// space between each.
    pub fn setting(&self, capability: &Capability, key: &str, why: &str) -> Result<String, String> {
        let value = self.config.sections.get(&capability.meta.name).and_then(|section| section.get(key));
        if let Some(toml::Value::Array(items)) = value {
            let words: Option<Vec<&str>> = items.iter().map(|item| item.as_str().filter(|w| !w.is_empty() && w.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)))).collect();
            return words.map(|w| w.join(" ")).ok_or_else(|| {
                format!("ferrotwin.toml [{}] {key}: a list of names (letters, digits, `-`, `_`, `.`), or one string: {why}", capability.meta.name)
            });
        }
        let words = self.setting_words(capability, key, why)?;
        self.words(&words, None).map_err(|e| format!("ferrotwin.toml [{}] {key}: {e}", capability.meta.name))
    }

    /// A `true`/`false` from a capability's section of ferrotwin.toml, required.
    pub fn setting_bool(&self, capability: &Capability, key: &str, why: &str) -> Result<bool, String> {
        self.config
            .sections
            .get(&capability.meta.name)
            .and_then(|section| section.get(key))
            .and_then(|value| value.as_bool())
            .ok_or_else(|| format!("{} needs `{key} = true` or `false` under [{}] in ferrotwin.toml: {why}", capability.package, capability.meta.name))
    }

    /// A `true`/`false` from a capability's section of ferrotwin.toml, optional (absent is false).
    pub fn setting_switch(&self, capability: &Capability, key: &str, why: &str) -> Result<bool, String> {
        match self.config.sections.get(&capability.meta.name).and_then(|section| section.get(key)) {
            None => Ok(false),
            Some(value) => value.as_bool().ok_or_else(|| {
                format!("{}: `{key}` under [{}] in ferrotwin.toml must be `true` or `false`: {why}", capability.package, capability.meta.name)
            }),
        }
    }

    /// A file in the app crate that a capability's section of ferrotwin.toml names, optional: None
    /// when the key is absent, an error when it isn't a string or names no file.
    pub fn setting_file(&self, capability: &Capability, key: &str, why: &str) -> Result<Option<PathBuf>, String> {
        let Some(value) = self.config.sections.get(&capability.meta.name).and_then(|section| section.get(key)) else { return Ok(None) };
        let section = &capability.meta.name;
        let relative = value.as_str().ok_or_else(|| format!("ferrotwin.toml [{section}] {key}: a path in the app crate (\"assets/…\"): {why}"))?;
        let path = self.dir.join(relative);
        if !path.is_file() {
            return Err(format!("ferrotwin.toml [{section}] {key} = \"{relative}\": no such file in {}", self.dir.display()));
        }
        Ok(Some(path))
    }

    /// A value from a capability's section of ferrotwin.toml, required: words, or `{ t = "ns:key" }`.
    pub fn setting_words(&self, capability: &Capability, key: &str, why: &str) -> Result<Words, String> {
        self.config
            .sections
            .get(&capability.meta.name)
            .and_then(|section| section.get(key))
            .and_then(|value| value.clone().try_into::<Words>().ok())
            .ok_or_else(|| format!("{} needs `{key} = \"…\"` (or `{{ t = \"ns:key\" }}`) under [{}] in ferrotwin.toml: {why}", capability.package, capability.meta.name))
    }
}

impl Project {
    /// Before generating: the CLI and the app's proc macro emit from the same ferrotwin-dsl, and
    /// the app's ferrotwin crates are one release.
    /// `FERROTWIN_ALLOW_MISMATCH=1` goes on anyway, with a warning.
    pub fn check_versions(&self) -> Result<(), String> {
        let Some(message) = version_problem(&self.dsl).or_else(|| family_problem(&self.family)) else { return Ok(()) };
        if std::env::var_os("FERROTWIN_ALLOW_MISMATCH").is_some() {
            eprintln!("ferrotwin: warning: {message}");
            return Ok(());
        }
        Err(format!("{message}; FERROTWIN_ALLOW_MISMATCH=1 to go on anyway"))
    }
}

/// Whether the app's ferrotwin-dsl differs from the CLI's: another version; for a path dependency
/// (a checkout), another directory; for a git dependency, when this CLI was itself installed
/// from git (`cargo install --git`), another commit.
pub fn version_problem(dsl: &Resolved) -> Option<String> {
    let cli = env!("CARGO_PKG_VERSION");
    let own = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ferrotwin-dsl");
    let own = own.canonicalize().unwrap_or(own);
    let problem = if dsl.version != cli {
        Some(format!("the app uses ferrotwin {} and this is the ferrotwin {cli} CLI", dsl.version))
    } else if Path::new(&dsl.source).is_dir() && own.is_dir() && Path::new(&dsl.source).canonicalize().ok().as_deref() != Some(own.as_path()) {
        Some(format!("the app's ferrotwin is the checkout at {}, and this CLI was built from {}", dsl.source, own.display()))
    } else {
        match (git_commit(&dsl.source), checkout_commit(Path::new(env!("CARGO_MANIFEST_DIR")))) {
            (Some(app), Some(cli)) if !app.starts_with(cli) => {
                Some(format!("the app's ferrotwin is commit {} and this CLI was installed from commit {cli}", &app[..app.len().min(7)]))
            }
            _ => None,
        }
    };
    let problem = problem?;
    Some(format!(
        "{problem}: the screens' Rust (the proc macro) and their Kotlin and Swift (this CLI) would come from different emitters. \
         Run the CLI that matches the app ({})",
        matching_cli(dsl)
    ))
}

/// The commit of a git source as cargo metadata writes it: `git+https://…?tag=v0.2.0#<sha>`.
fn git_commit(source: &str) -> Option<&str> {
    source.strip_prefix("git+")?.rsplit_once('#').map(|(_, sha)| sha)
}

/// The short commit of a crate cargo checked out from git: its directory is
/// `$CARGO_HOME/git/checkouts/<repo>-<hash>/<short sha>/crates/<crate>`.
fn checkout_commit(crate_dir: &Path) -> Option<&str> {
    let commit = crate_dir.parent()?.parent()?;
    let checkouts = commit.parent()?.parent()?;
    (checkouts.file_name()? == "checkouts" && checkouts.parent()?.file_name()? == "git").then(|| commit.file_name()?.to_str())?
}

/// How to get the CLI of the app's ferrotwin, from where the app gets it.
fn matching_cli(dsl: &Resolved) -> String {
    if let Some(git) = dsl.source.strip_prefix("git+") {
        // git+https://github.com/…/ferrotwin?tag=v0.2.0#<sha>
        let (url, query) = git.split('#').next().unwrap_or(git).split_once('?').unwrap_or((git, ""));
        let pin = query.split('&').find_map(|kv| kv.split_once('=')).map(|(k, v)| format!(" --{k} {v}")).unwrap_or_default();
        format!("`cargo install --locked --git {url}{pin} ferrotwin-cli`")
    } else if Path::new(&dsl.source).is_dir() {
        "`cargo run -p ferrotwin-cli` in the app's ferrotwin checkout".into()
    } else {
        format!("`cargo install --locked ferrotwin-cli --version ={}`", dsl.version)
    }
}

/// Whether a `repository` is ferrotwin's.
fn is_ours(repository: &str) -> bool {
    let repository = repository.trim_end_matches('/').trim_end_matches(".git");
    repository.eq_ignore_ascii_case(crate::new::REPOSITORY)
}

/// Ferrotwin crates of more than one release in one app (a capability pinned to another tag than
/// ferrotwin, or taken from another checkout): their Rust and their Kotlin/Swift adapters, or the
/// runtime's, may not agree.
pub fn family_problem(family: &[Resolved]) -> Option<String> {
    let ferrotwin = family.iter().find(|r| r.name == "ferrotwin")?;
    // A path dependency's crate is <checkout>/crates/<name>.
    let checkout = |r: &Resolved| Path::new(&r.source).parent().map(Path::to_path_buf);
    let odd: Vec<String> = family
        .iter()
        .filter(|r| {
            r.version != ferrotwin.version
                // crates.io, or git: the same source (a registry, or a repository at one commit).
                || (!Path::new(&r.source).is_absolute() && r.source != ferrotwin.source)
                || (Path::new(&r.source).is_absolute() && Path::new(&ferrotwin.source).is_absolute() && checkout(r) != checkout(ferrotwin))
        })
        .map(|r| format!("{} {} ({})", r.name, r.version, r.source))
        .collect();
    (!odd.is_empty()).then(|| {
        format!(
            "ferrotwin crates from more than one release: ferrotwin {} ({}), but {}; take every ferrotwin crate from the same release, all from crates.io or all from the same tag (docs/versioning.md)",
            ferrotwin.version,
            ferrotwin.source,
            odd.join(", ")
        )
    })
}

/// More than one UniFFI in an app (its own code on another minor than ferrotwin's): one library
/// can't carry two sets of scaffolding, and its bindings come from one generator.
pub fn uniffi_problem(versions: &[String]) -> Option<String> {
    (versions.len() > 1).then(|| {
        format!("UniFFI {} in one app: put the app's uniffi on ferrotwin's minor version (`uniffi = \"0.33\"` for ferrotwin's 0.33.x)", versions.join(" and "))
    })
}

/// A git tag that names a release (`v0.2.0`) whose crates say another version: a tag put on the
/// wrong commit.
pub fn tag_problem(wanted: &Wanted, version: &str) -> Option<String> {
    let tag = wanted.tag.as_deref()?;
    let release = tag.strip_prefix('v')?;
    (release.split('.').count() == 3 && release != version)
        .then(|| format!("the app pins tag {tag}, but ferrotwin there is version {version}: the tag isn't a ferrotwin release"))
}

/// Every `screen!` in the crate's sources, parsed and checked the way the proc macro did (with
/// the crate's shaders, assets and theme).
fn find_screens(dir: &Path) -> Result<Vec<ferrotwin_dsl::Screen>, String> {
    let src = &dir.join("src");
    #[derive(Default)]
    struct Finder(Vec<proc_macro2::TokenStream>);
    impl<'ast> Visit<'ast> for Finder {
        fn visit_item_macro(&mut self, item: &'ast syn::ItemMacro) {
            if item.mac.path.segments.last().is_some_and(|s| s.ident == "screen") {
                self.0.push(item.mac.tokens.clone());
            }
        }
    }

    let mut files = Vec::new();
    crate::util::rust_files(src, &mut files).map_err(|e| format!("{}: {e}", src.display()))?;
    files.sort();
    let mut screens = Vec::new();
    for file in files {
        let source = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let syntax = syn::parse_file(&source).map_err(|e| format!("{}: {e}", file.display()))?;
        let mut finder = Finder::default();
        finder.visit_file(&syntax);
        for tokens in finder.0 {
            screens.push(ferrotwin_dsl::parse_screen(tokens, Some(dir)).map_err(|e| format!("{}: {e}", file.display()))?);
        }
    }
    if screens.is_empty() {
        return Err(format!("no screen! in {}", src.display()));
    }
    Ok(screens)
}

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
    resolve: Resolve,
    target_directory: String,
}

#[derive(Deserialize)]
struct Package {
    id: String,
    name: String,
    version: String,
    /// None for a path dependency; "registry+…" or "git+…" otherwise.
    source: Option<String>,
    /// Its manifest's `repository`.
    #[serde(default)]
    repository: Option<String>,
    manifest_path: String,
    targets: Vec<Target>,
    metadata: Option<serde_json::Value>,
    #[serde(default)]
    dependencies: Vec<DepSpec>,
}

/// `app` for `cargo build -p`: its name, unless another package has it too. Its ID only when nothing
/// shorter will do, as `cargo rustc` takes one with a `[` or `*` of the path in it for a glob.
fn package_spec(app: &Package, packages: &[Package]) -> String {
    let namesakes: Vec<_> = packages.iter().filter(|p| p.name == app.name && p.id != app.id).collect();
    if namesakes.is_empty() {
        app.name.clone()
    } else if namesakes.iter().all(|p| p.version != app.version) {
        format!("{}@{}", app.name, app.version)
    } else {
        app.id.clone()
    }
}

impl Package {
    /// One of ferrotwin's crates: named `ferrotwin` or `ferrotwin-…`, from ferrotwin's repository (a
    /// crate of that name from elsewhere, a capability someone else publishes, isn't). Releases
    /// before 0.6.0 name no repository.
    fn ours(&self) -> bool {
        (self.name == "ferrotwin" || self.name.starts_with("ferrotwin-")) && self.repository.as_deref().is_none_or(is_ours)
    }

    fn resolved(&self) -> Resolved {
        Resolved {
            name: self.name.clone(),
            version: self.version.clone(),
            source: self.source.clone().unwrap_or_else(|| Path::new(&self.manifest_path).parent().unwrap().display().to_string()),
        }
    }
}

/// A dependency as the app's Cargo.toml writes it.
#[derive(Deserialize)]
struct DepSpec {
    name: String,
    /// "git+https://…?tag=v0.2.0" for a git dependency.
    source: Option<String>,
    req: String,
    path: Option<String>,
}

/// What an app asks for as `ferrotwin`, from its Cargo.toml.
pub struct Wanted {
    /// "tag v0.2.0 of https://github.com/…/ferrotwin", "version ^0.2", "the checkout at …".
    pub describe: String,
    pub tag: Option<String>,
}

impl DepSpec {
    fn wanted(&self) -> Wanted {
        let mut tag = None;
        let describe = match (&self.source, &self.path) {
            (Some(git), _) if git.starts_with("git+") => {
                let git = &git["git+".len()..];
                match git.split_once('?') {
                    Some((url, pin)) => {
                        tag = pin.strip_prefix("tag=").map(str::to_owned);
                        format!("{} of {url}", pin.replacen('=', " ", 1))
                    }
                    None => format!("the default branch of {git} (pin a tag: docs/versioning.md)"),
                }
            }
            (_, Some(path)) => format!("the checkout at {}", Path::new(path).parent().and_then(Path::parent).unwrap_or(Path::new(path)).display()),
            _ => format!("version {}", self.req),
        };
        Wanted { describe, tag }
    }
}

#[derive(Deserialize)]
struct Target {
    name: String,
    kind: Vec<String>,
}

#[derive(Deserialize)]
struct Resolve {
    nodes: Vec<Node>,
}

#[derive(Deserialize)]
struct Node {
    id: String,
    deps: Vec<Dep>,
}

#[derive(Deserialize)]
struct Dep {
    pkg: String,
    #[serde(default)]
    dep_kinds: Vec<DepKind>,
}

/// `null` for a normal dependency, "dev" or "build".
#[derive(Deserialize)]
struct DepKind {
    kind: Option<String>,
}

/// The libraries (Rust crate names: a `[lib] name`, `-` as `_`) linked into the app's library: its
/// own and every normal dependency's, directly or not; on `platform` (a target triple) only those
/// cargo takes there (`[target.'cfg(…)'.dependencies]`), on every platform without one.
pub fn linked_libraries(dir: &Path, platform: Option<&str>) -> Result<HashSet<String>, String> {
    let mut command = std::process::Command::new("cargo");
    command.args(["metadata", "--format-version", "1", "--manifest-path"]).arg(dir.join("Cargo.toml"));
    if let Some(platform) = platform {
        command.args(["--filter-platform", platform]);
    }
    let output = command.output().map_err(|e| format!("cargo metadata: {e}"))?;
    if !output.status.success() {
        return Err(format!("cargo metadata failed:\n{}", String::from_utf8_lossy(&output.stderr)));
    }
    let metadata: Metadata = serde_json::from_slice(&output.stdout).map_err(|e| format!("cargo metadata: {e}"))?;
    let manifest = dir.join("Cargo.toml");
    let app = metadata.packages.iter().find(|p| Path::new(&p.manifest_path) == manifest).ok_or_else(|| format!("no package for {}", manifest.display()))?;
    let deps: HashMap<&str, Vec<&str>> = metadata
        .resolve
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), n.deps.iter().filter(|d| d.dep_kinds.iter().any(|k| k.kind.is_none())).map(|d| d.pkg.as_str()).collect()))
        .collect();
    let mut seen = HashSet::new();
    let mut queue = vec![app.id.as_str()];
    while let Some(id) = queue.pop() {
        if seen.insert(id) {
            queue.extend(deps.get(id).into_iter().flatten());
        }
    }
    Ok(metadata
        .packages
        .iter()
        .filter(|p| seen.contains(p.id.as_str()))
        .flat_map(|p| p.targets.iter().filter(|t| t.kind.iter().any(|k| k.contains("lib"))).map(|t| t.name.replace('-', "_")))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dep(source: Option<&str>, path: Option<&str>, req: &str) -> DepSpec {
        DepSpec { name: "ferrotwin".into(), source: source.map(Into::into), req: req.into(), path: path.map(Into::into) }
    }

    fn resolved(name: &str, version: &str, source: &str) -> Resolved {
        Resolved { name: name.into(), version: version.into(), source: source.into() }
    }

    #[test]
    fn what_the_app_asks_for() {
        let tag = dep(Some("git+https://github.com/o/ferrotwin?tag=v0.2.0"), None, "*").wanted();
        assert_eq!(tag.describe, "tag v0.2.0 of https://github.com/o/ferrotwin");
        assert_eq!(tag.tag.as_deref(), Some("v0.2.0"));
        let branch = dep(Some("git+https://github.com/o/ferrotwin"), None, "*").wanted();
        assert!(branch.describe.starts_with("the default branch of https://github.com/o/ferrotwin"), "{}", branch.describe);
        assert_eq!(dep(None, Some("/src/ferrotwin/crates/ferrotwin"), "*").wanted().describe, "the checkout at /src/ferrotwin");
        assert_eq!(dep(None, None, "^0.2").wanted().describe, "version ^0.2");
    }

    /// A capability's setting may be a list of names (ferrotwin-background's `jobs`): its items,
    /// a space between each, for an Android placeholder; anything else in the list is refused.
    #[test]
    fn a_list_setting_is_its_names() {
        let mut project = Project::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/capabilities")).unwrap();
        let at = project.capabilities.iter().position(|c| c.package == "ferrotwin-background").unwrap();
        assert_eq!(project.setting(&project.capabilities[at], "jobs", "why").unwrap(), "sync cleanup");
        for bad in [toml::Value::Array(vec!["two words".into()]), toml::Value::Array(vec![1.into()]), toml::Value::Array(vec!["a<b".into()])] {
            project.config.sections.get_mut("background").unwrap().insert("jobs".into(), bad.clone());
            let error = project.setting(&project.capabilities[at], "jobs", "why").unwrap_err();
            assert!(error.starts_with("ferrotwin.toml [background] jobs: a list of names"), "{bad}: {error}");
        }
    }

    /// `start-in-background` runs the app's start: without one it's a mistake, not a no-op.
    #[test]
    fn a_background_start_needs_a_start() {
        let dir = std::env::temp_dir().join(format!("ferrotwin-background-start-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ferrotwin.toml"), "[app]\nid = \"com.example.app\"\nname = \"App\"\nversion = \"1.0\"\nbuild = 1\nroot = \"Home\"\nstart-in-background = true\n").unwrap();
        let error = Project::load(&dir).err().unwrap();
        assert!(error.ends_with("start-in-background = true, but there's no start to run"), "{error}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_tag_on_the_wrong_commit() {
        let wanted = Wanted { describe: String::new(), tag: Some("v0.2.0".into()) };
        assert_eq!(tag_problem(&wanted, "0.2.0"), None);
        assert!(tag_problem(&wanted, "0.1.0").unwrap().contains("isn't a ferrotwin release"));
        let other = Wanted { describe: String::new(), tag: Some("before-the-rename".into()) };
        assert_eq!(tag_problem(&other, "0.1.0"), None);
    }

    #[test]
    fn the_crates_of_one_release() {
        let git = "git+https://github.com/o/ferrotwin?tag=v0.2.0#abc";
        let one = [resolved("ferrotwin", "0.2.0", git), resolved("ferrotwin-links", "0.2.0", git)];
        assert!(family_problem(&one).is_none());
        let mixed = [resolved("ferrotwin", "0.2.0", git), resolved("ferrotwin-links", "0.2.0", "git+https://github.com/o/ferrotwin?tag=v0.2.1#def")];
        assert!(family_problem(&mixed).unwrap().contains("ferrotwin-links 0.2.0"));
        let checkouts = [resolved("ferrotwin", "0.2.0", "/a/ferrotwin/crates/ferrotwin"), resolved("ferrotwin-links", "0.2.0", "/b/ferrotwin/crates/ferrotwin-links")];
        assert!(family_problem(&checkouts).is_some());
        let checkout = [resolved("ferrotwin", "0.2.0", "/a/ferrotwin/crates/ferrotwin"), resolved("ferrotwin-links", "0.2.0", "/a/ferrotwin/crates/ferrotwin-links")];
        assert!(family_problem(&checkout).is_none());
        let crates_io = "registry+https://github.com/rust-lang/crates.io-index";
        let registry = [resolved("ferrotwin", "0.6.0", crates_io), resolved("ferrotwin-links", "0.6.0", crates_io)];
        assert!(family_problem(&registry).is_none());
        let half = [resolved("ferrotwin", "0.6.0", crates_io), resolved("ferrotwin-links", "0.6.0", "git+https://github.com/o/ferrotwin?tag=v0.6.0#abc")];
        assert!(family_problem(&half).unwrap().contains("ferrotwin-links 0.6.0"));
        let other_half = [resolved("ferrotwin", "0.6.0", "git+https://github.com/o/ferrotwin?tag=v0.6.0#abc"), resolved("ferrotwin-links", "0.6.0", crates_io)];
        assert!(family_problem(&other_half).is_some());
    }

    /// An Android-only capability (an `android/`, no `ios/`) stops an iOS build with a
    /// `compile_error!`, and only those do: one that gets an iOS side drops it.
    #[test]
    fn android_only_crates_refuse_ios() {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut android_only = Vec::new();
        for entry in std::fs::read_dir(&crates).unwrap() {
            let dir = entry.unwrap().path();
            let Ok(lib) = std::fs::read_to_string(dir.join("src/lib.rs")) else { continue };
            let only = dir.join("android").is_dir() && !dir.join("ios").is_dir();
            let lines: Vec<&str> = lib.lines().map(str::trim).collect();
            let refuses = lines.windows(2).any(|w| w[0] == "#[cfg(target_os = \"ios\")]" && w[1].starts_with("compile_error!("));
            assert_eq!(only, refuses, "{}: android only {only}, refuses iOS {refuses}", dir.display());
            if only {
                android_only.push(dir.file_name().unwrap().to_string_lossy().into_owned());
            }
        }
        android_only.sort();
        // A new Android-only crate, or an iOS side for one of these: change the list (and
        // docs/using-ferrotwin.md's "Android-only capabilities").
        let expected = ["accessibility", "apps", "assistant", "installer", "microphone", "notification-listener", "sms", "speech"].map(|c| format!("ferrotwin-{c}"));
        assert_eq!(android_only, expected);
    }

    /// A `ferrotwin-…` crate from another repository (a capability someone else publishes) isn't one
    /// of ferrotwin's; one naming no repository (releases before 0.6.0) is.
    #[test]
    fn ferrotwin_crates_are_ferrotwins_repository() {
        let package = |name: &str, repository: Option<&str>| {
            serde_json::from_value::<super::Package>(serde_json::json!({
                "id": name, "name": name, "version": "0.6.0", "source": null, "repository": repository,
                "manifest_path": "/x/Cargo.toml", "targets": [], "metadata": null,
            }))
            .unwrap()
        };
        assert!(package("ferrotwin-links", Some("https://github.com/JacobBanghart/ferrotwin")).ours());
        assert!(package("ferrotwin", Some("https://github.com/jacobbanghart/ferrotwin.git")).ours());
        assert!(package("ferrotwin-links", None).ours());
        assert!(!package("ferrotwin-maps", Some("https://github.com/someone/ferrotwin-maps")).ours());
        assert!(!package("serde", None).ours());
    }

    #[test]
    fn cargo_is_told_the_app_by_its_name_if_that_will_do() {
        let package = |id: &str, name: &str, version: &str| {
            serde_json::from_value::<super::Package>(serde_json::json!({
                "id": id, "name": name, "version": version, "source": null, "manifest_path": "/x/Cargo.toml", "targets": [], "metadata": null,
            }))
            .unwrap()
        };
        let spec = |others: Vec<super::Package>| {
            let packages: Vec<_> = [package("app-id", "plain", "0.1.0")].into_iter().chain(others).collect();
            super::package_spec(&packages[0], &packages)
        };
        assert_eq!(spec(vec![package("a", "uniffi", "0.1.0")]), "plain");
        assert_eq!(spec(vec![package("a", "plain", "0.2.3")]), "plain@0.1.0");
        assert_eq!(spec(vec![package("a", "plain", "0.2.3"), package("b", "plain", "0.1.0")]), "app-id");
    }

    /// The Android project takes what a crate declares only for its features: without
    /// `platform-verifier`, nothing of the verifier's reaches the app.
    #[test]
    fn a_feature_brings_what_it_declares() {
        let meta: CapabilityMeta = serde_json::from_value(serde_json::json!({
            "name": "http",
            "android-dependencies": ["always:a:1"],
            "android-repositories": ["https://always"],
            "android-features": { "verifier": { "dependencies": ["only:b:1"], "repositories": ["https://only"], "network-security": true } },
        }))
        .unwrap();
        let mut capability = Capability { package: "x".into(), crate_name: "x".into(), dir: PathBuf::new(), meta, features: HashSet::new() };
        assert!(!capability.adds_network_security());
        assert_eq!(capability.android_dependencies().collect::<Vec<_>>(), ["always:a:1"]);
        assert_eq!(capability.android_repositories().collect::<Vec<_>>(), ["https://always"]);
        capability.features.insert("verifier".into());
        assert!(capability.adds_network_security());
        assert_eq!(capability.android_dependencies().collect::<Vec<_>>(), ["always:a:1", "only:b:1"]);
        assert_eq!(capability.android_repositories().collect::<Vec<_>>(), ["https://always", "https://only"]);
    }

    /// Each `ios-features` feature the app turns on is a Swift condition named for the capability
    /// and the feature; a feature not listed there isn't one. (ios.rs has the examples' project.yml
    /// line.)
    #[test]
    fn swift_conditions_are_the_ios_features_on() {
        let meta: CapabilityMeta = serde_json::from_value(serde_json::json!({
            "name": "web-view",
            "ios-features": { "address-book": {}, "x2": {}, "off": {} },
        }))
        .unwrap();
        let features = ["default", "address-book", "x2", "unlisted"].map(String::from).into_iter().collect();
        let capability = Capability { package: "x".into(), crate_name: "x".into(), dir: PathBuf::new(), meta, features };
        assert_eq!(capability.swift_conditions(), ["FERROTWIN_WEB_VIEW_ADDRESS_BOOK", "FERROTWIN_WEB_VIEW_X2"]);
    }

    /// A Swift package a feature brings is in the app only with the feature, after the capability's
    /// own.
    #[test]
    fn a_feature_brings_its_swift_packages() {
        let package = |name: &str| serde_json::json!({ "name": name, "url": "https://example.com/sdk", "exact": "1.0.0" });
        let meta: CapabilityMeta = serde_json::from_value(serde_json::json!({
            "name": "x",
            "ios-packages": [package("Always")],
            "ios-features": { "sdk": { "packages": [package("Only")] } },
        }))
        .unwrap();
        let mut capability = Capability { package: "x".into(), crate_name: "x".into(), dir: PathBuf::new(), meta, features: HashSet::new() };
        let names = |c: &Capability| c.ios_packages().map(|p| p.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&capability), ["Always"]);
        capability.features.insert("sdk".into());
        assert_eq!(names(&capability), ["Always", "Only"]);
    }

    /// A Swift package is pinned one way: `exact` or `from`, never both or neither.
    #[test]
    fn a_swift_package_has_one_version() {
        let package = |json: serde_json::Value| serde_json::from_value::<SwiftPackage>(json).unwrap();
        let base = |extra: serde_json::Value| {
            let mut json = serde_json::json!({ "name": "Sdk", "url": "https://example.com/sdk" });
            json.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            package(json)
        };
        assert_eq!(base(serde_json::json!({ "exact": "1.0.0" })).version(), Ok(SwiftVersion::Exact("1.0.0")));
        assert_eq!(base(serde_json::json!({ "from": "1.0.0" })).version(), Ok(SwiftVersion::From("1.0.0")));
        assert!(base(serde_json::json!({ "exact": "1.0.0", "from": "1.0.0" })).version().unwrap_err().contains("`exact` and `from`"));
        assert!(base(serde_json::json!({})).version().unwrap_err().contains("no version"));
        // A misspelled key is ignored, as before `exact`, and leaves no version.
        assert!(base(serde_json::json!({ "exactly": "1.0.0" })).version().unwrap_err().contains("no version"));
    }

    /// The check runs where a capability is loaded, and names its Cargo.toml.
    #[test]
    fn a_capability_with_two_versions_or_none_does_not_load() {
        let meta = |packages: serde_json::Value| capability_meta("/x/sdk/Cargo.toml", &serde_json::json!({ "name": "sdk", "ios-packages": packages }));
        assert!(meta(serde_json::json!([{ "name": "Sdk", "url": "https://example.com/sdk", "exact": "1.0.0" }])).is_ok());
        for packages in [
            serde_json::json!([{ "name": "Sdk", "url": "https://example.com/sdk", "exact": "1.0.0", "from": "1.0.0" }]),
            serde_json::json!([{ "name": "Sdk", "url": "https://example.com/sdk" }]),
        ] {
            let error = meta(packages).err().expect("refused");
            assert!(error.starts_with("/x/sdk/Cargo.toml: [package.metadata.ferrotwin] ios-packages Sdk:"), "{error}");
        }
        // A feature's too, on or not.
        let feature = serde_json::json!({ "name": "sdk", "ios-features": { "f": { "packages": [{ "name": "Sdk", "url": "https://example.com/sdk" }] } } });
        assert!(capability_meta("/x/sdk/Cargo.toml", &feature).err().expect("refused").contains("ios-features.f.packages Sdk: no version"));
    }

    #[test]
    fn features_as_cargo_tree_prints_them() {
        let tree = "feed v0.1.0 (/a/examples/feed)|default,http\nferrotwin-http v0.1.0 (/a/crates/ferrotwin-http)|platform-verifier,rust\nserde v1.0.0|\nferrotwin-http v0.1.0 (/a/crates/ferrotwin-http)|platform-verifier,rust (*)\nmacros v1.0.0 (proc-macro)|std\n";
        let features = parse_features(tree);
        assert_eq!(features["ferrotwin-http"], HashSet::from(["platform-verifier".to_string(), "rust".to_string()]));
        assert!(features["serde"].is_empty());
        assert!(features["macros"].contains("std"));
    }

    #[test]
    fn an_id_is_an_app_id() {
        for good in ["com.example.app", "dev.ferrotwin.notes", "a.b", "com.example.my_app2"] {
            assert_eq!(check_id(good), Ok(()), "{good}");
        }
        for bad in ["/home/me/project", "../../etc", "com/example/app", "com..app", ".com.example", "com.example.", "app", "", "com.1app", "com.example.my-app", "com.exa mple"] {
            assert!(check_id(bad).unwrap_err().contains("com.example.app"), "{bad}");
        }
    }

    #[test]
    fn a_sign_in_redirect_has_a_scheme_of_its_own() {
        let check = |auth: &str| {
            let app = "[app]\nid = \"com.example.app\"\nname = \"App\"\nversion = \"1.0\"\nbuild = 1\nroot = \"Home\"\nlinks = [\"com.example.links\"]\n";
            check_redirect_scheme(&toml::from_str(&format!("{app}{auth}")).unwrap())
        };
        assert_eq!(check(""), Ok(()));
        for good in ["com.example.app", "com.example.app-auth", "a1.b+c"] {
            assert_eq!(check(&format!("[auth]\nredirect-scheme = \"{good}\"\n")), Ok(()), "{good}");
        }
        for bad in ["\"\"", "\"Com.example.app\"", "\"com.example.app:\"", "\"com.example.app:/signed-in\"", "\"1app\"", "\"com.my_app\"", "\"myapp\"", "\"file\"", "\"https\"", "\"http\"", "7"] {
            let error = check(&format!("[auth]\nredirect-scheme = {bad}\n")).unwrap_err();
            assert!(error.contains("a URL scheme of the app's own") && error.contains(bad), "{bad}: {error}");
        }
        assert!(check("[auth]\nredirect-scheme = \"com.example.links\"\n").unwrap_err().contains("in `links` too"));
        assert!(check("[auth]\nredirect_scheme = \"com.example.app\"\n").unwrap_err().contains("[auth] has no `redirect_scheme`"));
    }

    /// A section is checked for the capability it belongs to: another crate's `auth` has its own keys.
    #[test]
    fn a_section_is_checked_only_for_its_capability() {
        let app = "[app]\nid = \"com.example.app\"\nname = \"App\"\nversion = \"1.0\"\nbuild = 1\nroot = \"Home\"\n";
        for (package, section) in [
            ("ferrotwin-auth", "[auth]\nclient-id = \"a\"\n"),
            ("ferrotwin-auth-google", "[auth-google]\nclient-id = \"a\"\n"),
            ("ferrotwin-push", "[push]\nios-firebase-app-id = \"a\"\n"),
        ] {
            let config = toml::from_str(&format!("{app}{section}")).unwrap();
            assert_eq!(check_sections(&config, &["ferrotwin", "acme-auth"]), Ok(()), "{package}");
            assert!(check_sections(&config, &["ferrotwin", package]).is_err(), "{package}");
        }
    }

    #[test]
    fn googles_scheme_is_its_client_backwards() {
        let check = |google: &str| {
            let app = "[app]\nid = \"com.example.app\"\nname = \"App\"\nversion = \"1.0\"\nbuild = 1\nroot = \"Home\"\nlinks = [\"com.googleusercontent.apps.9-link\"]\n";
            check_google_scheme(&toml::from_str(&format!("{app}{google}")).unwrap())
        };
        assert_eq!(check(""), Ok(()));
        assert_eq!(check("[auth-google]\nios-url-scheme = \"com.googleusercontent.apps.123-abc\"\n"), Ok(()));
        for bad in ["\"\"", "\"123-abc.apps.googleusercontent.com\"", "\"com.googleusercontent.apps.\"", "\"com.googleusercontent.apps.123-abc:/oauth2callback\"", "\"com.example.app\"", "7"] {
            let error = check(&format!("[auth-google]\nios-url-scheme = {bad}\n")).unwrap_err();
            assert!(error.contains("its ID backwards") && error.contains(bad), "{bad}: {error}");
        }
        assert!(check("[auth-google]\nios-url-scheme = \"com.googleusercontent.apps.9-link\"\n").unwrap_err().contains("in `links` too"));
        assert!(check("[auth-google]\nios_url_scheme = \"com.googleusercontent.apps.1\"\n").unwrap_err().contains("[auth-google] has no `ios_url_scheme`"));
    }

    #[test]
    fn firebases_ios_settings_are_ones_it_takes() {
        let check = |push: &str| {
            let app = "[app]\nid = \"com.example.app\"\nname = \"App\"\nversion = \"1.0\"\nbuild = 1\nroot = \"Home\"\n[push]\n";
            check_firebase_on_ios(&toml::from_str(&format!("{app}{push}")).unwrap())
        };
        // Android's own aren't this check's.
        assert_eq!(check("firebase-app-id = \"made-up\"\nfirebase-api-key = \"made-up\"\n"), Ok(()));
        let key = format!("A{}", "0".repeat(38));
        assert_eq!(check(&format!("firebase-project-id = \"p\"\nios-firebase-app-id = \"1:123456789012:ios:0123456789abcdef012345\"\nios-firebase-api-key = \"{key}\"\n")), Ok(()));
        for bad in ["", "made-up", "1:12:android:0f", "2:12:ios:0f", "1::ios:0f", "1:12:ios:", "1:12:ios:xyz", "1:12:ios:0f:1"] {
            assert!(check(&format!("ios-firebase-app-id = \"{bad}\"\n")).unwrap_err().contains("GOOGLE_APP_ID"), "{bad}");
        }
        for bad in ["", "made-up", &key[1..], &format!("B{}", &key[1..]), &format!("{}!", &key[1..])] {
            assert!(check(&format!("ios-firebase-api-key = \"{bad}\"\n")).unwrap_err().contains("39 characters"), "{bad}");
        }
        assert!(check("firebase-project-id = \"\"\nios-firebase-app-id = \"1:12:ios:0f\"\n").unwrap_err().contains("firebase-project-id"));
    }

    #[test]
    fn min_sdk_is_24_at_the_lowest() {
        assert_eq!(check_min_sdk(24), Ok(()));
        assert_eq!(check_min_sdk(default_min_sdk()), Ok(()));
        assert_eq!(check_min_sdk(23), Err("min-sdk = 23, and ferrotwin runs on API 24 and up: raise it".into()));
    }

    #[test]
    fn androids_icon_has_one_background() {
        let mut app: AppConfig = toml::from_str("id = \"com.example.app\"\nname = \"App\"\nversion = \"1.0\"\nbuild = 1\nroot = \"Home\"\n").unwrap();
        assert_eq!(check_icon_background(&app), Ok(()));
        app.icon_background = Some("#16574A".into());
        assert_eq!(check_icon_background(&app), Ok(()));
        app.android_icon_background = Some("assets/back.png".into());
        assert_eq!(
            check_icon_background(&app),
            Err("icon-background = \"#16574A\" and android-icon-background = \"assets/back.png\": the icon has one background, a color or an image: remove one".into())
        );
        app.icon_background = None;
        assert_eq!(check_icon_background(&app), Ok(()));
    }

    #[test]
    fn one_uniffi() {
        assert_eq!(uniffi_problem(&["0.33.0".into()]), None);
        assert!(uniffi_problem(&["0.32.2".into(), "0.33.0".into()]).unwrap().contains("0.32.2 and 0.33.0"));
    }

    #[test]
    fn the_commit_a_cli_was_installed_from() {
        assert_eq!(git_commit("git+https://github.com/o/ferrotwin?tag=v0.2.0#0123abcd"), Some("0123abcd"));
        assert_eq!(git_commit("registry+https://github.com/rust-lang/crates.io-index"), None);
        let installed = Path::new("/home/u/.cargo/git/checkouts/ferrotwin-6f17d22bba15001f/0123abc/crates/ferrotwin-cli");
        assert_eq!(checkout_commit(installed), Some("0123abc"));
        assert_eq!(checkout_commit(Path::new("/home/u/src/ferrotwin/crates/ferrotwin-cli")), None);
        let dsl = resolved("ferrotwin-dsl", "0.2.0", "git+https://github.com/o/ferrotwin?tag=v0.2.0#0123abcd");
        assert_eq!(matching_cli(&dsl), "`cargo install --locked --git https://github.com/o/ferrotwin --tag v0.2.0 ferrotwin-cli`");
    }

    /// An app still on twinui's file name is told to rename it, not that it has no config.
    #[test]
    fn twinui_toml_is_named() {
        let dir = std::env::temp_dir().join(format!("ferrotwin-old-config-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("twinui.toml"), "[app]\n").unwrap();
        let error = Project::load(&dir).err().unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(error.ends_with("twinui is ferrotwin now: rename twinui.toml to ferrotwin.toml (docs/upgrading.md, \"twinui is now ferrotwin\")"), "{error}");
    }
}

#[cfg(test)]
mod code_of_tests {
    #[test]
    fn a_comment_declares_nothing() {
        let code = super::code_of("// fun Old(\n/* fun Older(\n */ fun New(a: Int) {} // end\nfun Last(");
        assert!(!code.contains("Old"), "{code}");
        assert!(code.contains("fun New(a: Int)") && code.contains("fun Last("), "{code}");
    }
}

#[cfg(test)]
pub(crate) mod view_tests {
    use super::*;

    /// A capability at `root/<package>` shipping `views` (android-views and ios-views) in the
    /// namespace `test.<crate>`, with `kotlin` in its android/kotlin.
    pub(crate) fn capability(root: &Path, package: &str, views: &[&str], kotlin: &str) -> Capability {
        let dir = root.join(package);
        std::fs::create_dir_all(dir.join("android/kotlin")).unwrap();
        std::fs::write(dir.join("android/kotlin/Views.kt"), kotlin).unwrap();
        let crate_name = package.replace('-', "_");
        let meta = serde_json::json!({
            "name": package,
            "android-namespace": format!("test.{crate_name}"),
            "android-compose": true,
            "android-views": views,
            "ios-views": views,
        });
        Capability { package: package.into(), crate_name, dir, meta: capability_meta("Cargo.toml", &meta).unwrap(), features: HashSet::new() }
    }

    #[test]
    fn a_capability_ships_views_by_name_and_one_name_is_one_view() {
        let root = std::env::temp_dir().join(format!("ferrotwin-views-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let app = root.join("app/android/kotlin");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(app.join("Mine.kt"), "package app\n\n@Composable fun Chart(value: Double) {}\n").unwrap();
        let shipped = |capabilities: &[Capability]| {
            shipped_views(&app, &ANDROID_NATIVES, capabilities).map(|(_, views)| views.keys().map(|k| k.to_string()).collect::<Vec<_>>())
        };
        let error = |capability: Capability| shipped(&[capability]).unwrap_err();

        let map = capability(&root, "ferrotwin-map", &["TwinMap"], "package test.ferrotwin_map\n\n@Composable\nfun TwinMap(zoom: Double) {}\n");
        assert_eq!(shipped(std::slice::from_ref(&map)).unwrap(), ["TwinMap"]);
        // Generic, and public said out loud.
        let generic = capability(&root, "ferrotwin-list", &["TwinList"], "package test.ferrotwin_list\n@Composable public fun <T : Any> TwinList(items: List<T>) {}\n");
        assert_eq!(shipped(&[generic]).unwrap(), ["TwinList"]);

        let again = capability(&root, "ferrotwin-atlas", &["TwinMap"], "package test.ferrotwin_atlas\n@Composable fun TwinMap() {}\n");
        let e = shipped(&[map, again]).unwrap_err();
        assert!(e.contains("ferrotwin-map and ferrotwin-atlas both ship it (android-views)"), "{e}");
        let e = error(capability(&root, "ferrotwin-twice", &["TwinTwice", "TwinTwice"], "package test.ferrotwin_twice\nfun TwinTwice() {}\n"));
        assert!(e.contains("ferrotwin-twice: android-views lists TwinTwice twice"), "{e}");

        let e = error(capability(&root, "ferrotwin-chart", &["Chart"], "package test.ferrotwin_chart\n@Composable fun Chart() {}\n"));
        assert!(e.contains("the app declares `fun Chart`") && e.contains("ferrotwin-chart ships it"), "{e}");

        // Named, and declared nowhere: a comment isn't a declaration, nor a longer name.
        let e = error(capability(&root, "ferrotwin-ghost", &["TwinGhost"], "package test.ferrotwin_ghost\n// fun TwinGhost()\nfun TwinGhostly() {}\n"));
        assert!(e.contains("ferrotwin-ghost: android-views names TwinGhost, and nothing in"), "{e}");

        // Another module can't call it.
        // A member isn't a top-level view, and a function type's `->` doesn't end the generics.
        let e = error(capability(&root, "ferrotwin-member", &["TwinMember"], "package test.ferrotwin_member\nobject Maps {\n    fun TwinMember() {}\n}\n"));
        assert!(e.contains("nothing in"), "{e}");
        let arrow = capability(&root, "ferrotwin-arrow", &["TwinArrow"], "package test.ferrotwin_arrow\nfun <T : () -> Unit> TwinArrow(f: T) {}\n");
        assert_eq!(shipped(&[arrow]).unwrap(), ["TwinArrow"]);
        for hidden in ["internal fun TwinHidden() {}", "@Composable private fun TwinHidden() {}"] {
            let e = error(capability(&root, "ferrotwin-hidden", &["TwinHidden"], &format!("package test.ferrotwin_hidden\n{hidden}\n")));
            assert!(e.contains("is private or internal; make it public"), "{hidden}: {e}");
        }

        // Imported from the namespace, so it has to be there.
        let e = error(capability(&root, "ferrotwin-moved", &["TwinMoved"], "package test.elsewhere\nfun TwinMoved() {}\n"));
        assert!(e.contains("declared in package test.elsewhere and imported from test.ferrotwin_moved"), "{e}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn swift_views_are_found_with_their_generics_and_hidden_ones_are_not() {
        let root = std::env::temp_dir().join(format!("ferrotwin-swift-views-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let swift = |code: &str| {
            std::fs::write(root.join("Views.swift"), code).unwrap();
            Declarations::read(std::slice::from_ref(&root)).unwrap().find("struct", "TwinMap")
        };
        assert_eq!(swift("struct TwinMap<Content: View>: View {}"), Declared::Public { package: None });
        assert_eq!(swift("public struct TwinMap: View {}"), Declared::Public { package: None });
        assert_eq!(swift("fileprivate struct TwinMap: View {}"), Declared::Hidden);
        assert_eq!(swift("private struct TwinMap: View {}"), Declared::Hidden);
        assert_eq!(swift("struct TwinMapView: View {}\n/* struct TwinMap */"), Declared::No);
        assert_eq!(swift("enum Maps {\n    struct TwinMap: View {}\n}"), Declared::No, "nested");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn view_names_are_names_and_android_views_need_compose() {
        let meta = serde_json::json!({ "name": "map", "android-views": ["TwinMap"] });
        let error = capability_meta("crates/ferrotwin-map/Cargo.toml", &meta).err().unwrap();
        assert!(error.contains("android-views = [\"TwinMap\"]") && error.contains("add it") && error.contains("android-compose = true"), "{error}");
        let ios = serde_json::json!({ "name": "map", "ios-views": ["TwinMap"] });
        assert!(capability_meta("Cargo.toml", &ios).is_ok());
        let dashed = serde_json::json!({ "name": "map", "ios-views": ["Twin-Map"] });
        let error = capability_meta("Cargo.toml", &dashed).err().unwrap();
        assert!(error.contains("ios-views: \"Twin-Map\" isn't a name"), "{error}");
    }
}
