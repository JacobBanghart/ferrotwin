//! Words in the user's language, from the app's catalog: i18next JSON v4 files named by
//! ferrotwin.toml's `[i18n]`, compiled in with [`crate::catalog!`] and installed once at start.
//!
//! ```ignore
//! ferrotwin::i18n::install(ferrotwin::catalog!());
//! ferrotwin::i18n::default_arg("phone", || ferrotwin::t!("support:phone"));
//!
//! // a view: checked against the catalog when the screen compiles
//! Text(t("home:welcome"))
//! Text(t("common:nItems", count: items.len()))
//!
//! // Rust: the same checks
//! let message = ferrotwin::t!("notes:deleteModal.message", title = note.title);
//! // a key made at runtime: not checked
//! let tag = ferrotwin::i18n::format(&format!("notes:tags.{tag}"), &[]);
//! ```
//!
//! A message is i18next's: `{{name}}` placeholders; `key_one`, `key_other`… picked by `count`
//! with CLDR's plural rules for the language (and `key_zero` for a count of 0 in any
//! language); `key_<context>` picked by `context`; and the source language's text where the
//! language has none (or an empty string). A key found nowhere shows as itself.
//!
//! **Which language.** The phone's (the per-app language where the OS has one: Android 13's
//! per-app language, iOS's Settings › the app › Language), or the one the app chose with
//! [`set_language`], if the catalog has it and the build offers it: release builds offer the
//! `shipped` languages only, debug builds every locale in the catalog. Debug builds also show
//! Android's pseudo-locales: `en-XA` (accented, for clipped or untranslated text) and `ar-XB`
//! (right to left). Otherwise, the source language.
//!
//! A change of language bumps [`revision`]: every screen re-reads what it shows, and the
//! platforms re-render the static `t()` text.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock};

/// A catalog compiled into the app ([`crate::catalog!`] makes one from ferrotwin.toml's `[i18n]`).
/// Its words are a few long strings with offsets into them, not a pointer per message: an
/// Android library pays a relocation (and 16 bytes) for every pointer.
pub struct Catalog {
    /// The language every key is checked against, and the fallback.
    pub source: &'static str,
    /// What release builds offer.
    pub shipped: &'static [&'static str],
    /// Every key any locale has (`ns:key`, nested keys joined by dots, each plural or context
    /// variant its own key), sorted and joined: key `i` ends at `key_ends[i]`.
    #[doc(hidden)]
    pub keys: &'static str,
    #[doc(hidden)]
    pub key_ends: &'static [u32],
    #[doc(hidden)]
    pub locales: &'static [Locale],
}

/// One locale's words: key `i`'s text ends at `ends[i]` in `text` (empty: it has none).
#[doc(hidden)]
pub struct Locale {
    pub tag: &'static str,
    pub text: &'static str,
    pub ends: &'static [u32],
}

fn slice(text: &'static str, ends: &[u32], i: usize) -> &'static str {
    let start = if i == 0 { 0 } else { ends[i - 1] as usize };
    &text[start..ends[i] as usize]
}

impl Catalog {
    /// A catalog made at runtime (tests, or words from elsewhere): `locales` as (tag, entries).
    /// It lives as long as the process.
    pub fn build(source: &str, shipped: &[&str], locales: &[(&str, &[(&str, &str)])]) -> &'static Catalog {
        let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
        let mut keys: Vec<&str> = locales.iter().flat_map(|(_, entries)| entries.iter().map(|(k, _)| *k)).collect();
        keys.sort_unstable();
        keys.dedup();
        let mut ends = Vec::new();
        for key in &keys {
            ends.push(ends.last().copied().unwrap_or(0) + key.len() as u32);
        }
        let built: Vec<Locale> = locales
            .iter()
            .map(|(tag, entries)| {
                // A key's first entry wins.
                let mut found: HashMap<&str, &str> = HashMap::with_capacity(entries.len());
                for (k, t) in entries.iter() {
                    found.entry(k).or_insert(t);
                }
                let (mut text, mut text_ends) = (String::new(), Vec::with_capacity(keys.len()));
                for key in &keys {
                    text.push_str(found.get(key).copied().unwrap_or(""));
                    text_ends.push(text.len() as u32);
                }
                Locale { tag: leak(tag.to_string()), text: leak(text), ends: Box::leak(text_ends.into_boxed_slice()) }
            })
            .collect();
        Box::leak(Box::new(Catalog {
            source: leak(source.to_owned()),
            shipped: Box::leak(shipped.iter().map(|s| leak(s.to_string())).collect::<Vec<_>>().into_boxed_slice()),
            keys: leak(keys.concat()),
            key_ends: Box::leak(ends.into_boxed_slice()),
            locales: Box::leak(built.into_boxed_slice()),
        }))
    }

    /// The locales it has.
    pub fn locales(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.locales.iter().map(|l| l.tag)
    }

    /// A locale's entries (key, text), sorted by key; none for a locale it doesn't have.
    pub fn entries(&self, locale: &str) -> impl Iterator<Item = (&'static str, &'static str)> + '_ {
        let found = self.locales.iter().find(|l| same_tag(l.tag, locale));
        (0..self.key_ends.len()).filter_map(move |i| {
            let locale = found?;
            let text = slice(locale.text, locale.ends, i);
            (!text.is_empty()).then(|| (slice(self.keys, self.key_ends, i), text))
        })
    }

    fn get(&self, locale: &str, key: &str) -> Option<&'static str> {
        let found = self.locales.iter().find(|l| same_tag(l.tag, locale))?;
        let (mut low, mut high) = (0, self.key_ends.len());
        while low < high {
            let mid = (low + high) / 2;
            match slice(self.keys, self.key_ends, mid).cmp(key) {
                std::cmp::Ordering::Less => low = mid + 1,
                std::cmp::Ordering::Greater => high = mid,
                std::cmp::Ordering::Equal => return Some(slice(found.text, found.ends, mid)).filter(|t| !t.is_empty()),
            }
        }
        None
    }

    fn has(&self, locale: &str) -> bool {
        self.locales.iter().any(|l| same_tag(l.tag, locale))
    }

    fn tag(&self, locale: &str) -> Option<&'static str> {
        self.locales().find(|tag| same_tag(tag, locale))
    }
}

static CATALOG: RwLock<Option<&'static Catalog>> = RwLock::new(None);

/// Makes `catalog` the app's (at start, before any screen shows).
pub fn install(catalog: &'static Catalog) {
    *CATALOG.write().unwrap_or_else(PoisonError::into_inner) = Some(catalog);
    refresh();
}

fn catalog() -> Option<&'static Catalog> {
    *CATALOG.read().unwrap_or_else(PoisonError::into_inner)
}

/// A value for a message's placeholder.
#[derive(Clone, Debug, PartialEq)]
pub enum Arg {
    Text(String),
    /// Shown without a fraction when it has none (`3`, not `3.0`); `count` picks a plural form.
    Number(f64),
}

impl Arg {
    fn number(&self) -> Option<f64> {
        match self {
            Arg::Number(n) => Some(*n),
            Arg::Text(text) => text.trim().parse().ok(),
        }
    }
}

impl std::fmt::Display for Arg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Arg::Text(text) => f.write_str(text),
            Arg::Number(n) if n.fract() == 0.0 && n.abs() < 1e15 => write!(f, "{}", *n as i64),
            Arg::Number(n) => write!(f, "{n}"),
        }
    }
}

/// What a `t()` / `t!` argument may be: words or a number (or an Option of one; None is
/// nothing).
#[diagnostic::on_unimplemented(
    message = "a translation's argument can't be `{Self}`",
    label = "a placeholder takes a String, &str, char, number, or an Option of one",
    note = "make words of it first: `format!(\"…\", …)`, `.to_string()`, or one of its fields"
)]
pub trait IntoArg {
    // By reference, so a translation never takes its arguments: the name is the public API's.
    #[allow(clippy::wrong_self_convention)]
    fn into_arg(&self) -> Arg;
}

macro_rules! arg_text {
    ($($ty:ty),*) => {$(
        impl IntoArg for $ty {
            fn into_arg(&self) -> Arg {
                Arg::Text(::std::string::ToString::to_string(self))
            }
        }
    )*};
}
arg_text!(String, str, char, std::borrow::Cow<'_, str>);

macro_rules! arg_number {
    ($($ty:ty),*) => {$(
        impl IntoArg for $ty {
            fn into_arg(&self) -> Arg {
                Arg::Number(*self as f64)
            }
        }
    )*};
}
arg_number!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize, f32, f64);

impl<T: IntoArg + ?Sized> IntoArg for &T {
    fn into_arg(&self) -> Arg {
        (**self).into_arg()
    }
}

impl<T: IntoArg> IntoArg for Option<T> {
    fn into_arg(&self) -> Arg {
        self.as_ref().map_or(Arg::Text(String::new()), IntoArg::into_arg)
    }
}

/// The generated code's and `t!`'s conversion of an argument.
#[doc(hidden)]
pub fn arg<T: IntoArg + ?Sized>(value: &T) -> Arg {
    value.into_arg()
}

type DefaultArg = Arc<dyn Fn() -> String + Send + Sync>;
static DEFAULTS: Mutex<Vec<(&'static str, DefaultArg)>> = Mutex::new(Vec::new());

/// What `{{name}}` shows when a message isn't given `name`: asked each time, so it can follow
/// the language (`|| t!("support:phone")`). ferrotwin.toml `[i18n] defaults` lists the
/// names, so the checks let a view or `t!` leave them out.
pub fn default_arg(name: &'static str, value: impl Fn() -> String + Send + Sync + 'static) {
    let mut defaults = DEFAULTS.lock().unwrap_or_else(PoisonError::into_inner);
    defaults.retain(|(n, _)| *n != name);
    defaults.push((name, Arc::new(value)));
}

fn default_value(name: &str) -> Option<String> {
    let value = DEFAULTS.lock().unwrap_or_else(PoisonError::into_inner).iter().find(|(n, _)| *n == name).map(|(_, v)| v.clone())?;
    Some(value())
}

/// `key` (`ns:key`) in the app's language, with `args` in its placeholders. `t()` in a view and
/// `t!` in Rust come here after the compiler checked the key and the arguments; a key made at
/// runtime (`&format!("notes:tags.{tag}")`) isn't checked.
pub fn format(key: &str, args: &[(&str, Arg)]) -> String {
    let current = current();
    let Some(catalog) = catalog() else { return key.to_owned() };
    let arg = |name: &str| args.iter().find(|(n, _)| *n == name).map(|(_, v)| v);
    let count = arg("count").and_then(Arg::number);
    let context = arg("context").map(ToString::to_string).filter(|c| !c.is_empty());
    let mut chain = vec![current.language.as_str()];
    if !same_tag(&current.language, catalog.source) {
        chain.push(catalog.source);
    }
    let template = chain.iter().find_map(|locale| lookup(catalog, locale, key, context.as_deref(), count)).unwrap_or(key);
    let text = interpolate(template, |name| arg(name).map(ToString::to_string).or_else(|| default_value(name)));
    pseudo(text, current.pseudo)
}

/// The variant of `key` for this context and count in `locale`: i18next's order.
fn lookup(catalog: &Catalog, locale: &str, key: &str, context: Option<&str>, count: Option<f64>) -> Option<&'static str> {
    let bases = context.map(|c| format!("{key}_{c}")).into_iter().chain(std::iter::once(key.to_owned()));
    for base in bases {
        if let Some(n) = count {
            if n == 0.0
                && let Some(text) = catalog.get(locale, &format!("{base}_zero"))
            {
                return Some(text);
            }
            if let Some(text) = catalog.get(locale, &format!("{base}_{}", plural_category(locale, n))) {
                return Some(text);
            }
            if let Some(text) = catalog.get(locale, &format!("{base}_other")) {
                return Some(text);
            }
        }
        if let Some(text) = catalog.get(locale, &base) {
            return Some(text);
        }
    }
    None
}

/// CLDR's cardinal plural category of `n` in `locale`'s language: `one`, `few`, `other`…
pub fn plural_category(locale: &str, n: f64) -> &'static str {
    use intl_pluralrules::{PluralCategory, PluralRuleType, PluralRules};
    static RULES: OnceLock<Mutex<HashMap<String, Option<PluralRules>>>> = OnceLock::new();
    let language = language_of(locale);
    let mut rules = RULES.get_or_init(Default::default).lock().unwrap_or_else(PoisonError::into_inner);
    let rule = rules.entry(language.clone()).or_insert_with(|| {
        let id: unic_langid::LanguageIdentifier = language.parse().ok()?;
        PluralRules::create(id, PluralRuleType::CARDINAL).ok()
    });
    let Some(rule) = rule else { return "other" };
    let category = if n.fract() == 0.0 && n.abs() < 1e15 { rule.select(n as i64) } else { rule.select(n) };
    match category {
        Ok(PluralCategory::ZERO) => "zero",
        Ok(PluralCategory::ONE) => "one",
        Ok(PluralCategory::TWO) => "two",
        Ok(PluralCategory::FEW) => "few",
        Ok(PluralCategory::MANY) => "many",
        _ => "other",
    }
}

/// `{{ name }}` (and i18next's `{{name, format}}`) filled from `value`; a name it has no value
/// for is left as written, so it shows.
fn interpolate(template: &str, mut value: impl FnMut(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find("{{") {
        out.push_str(&rest[..open]);
        let after = &rest[open + 2..];
        let Some(close) = after.find("}}") else {
            out.push_str(&rest[open..]);
            return out;
        };
        let name = after[..close].split(',').next().unwrap_or("").trim();
        let valid = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        match valid.then(|| value(name)).flatten() {
            Some(v) => out.push_str(&v),
            None => out.push_str(&rest[open..open + 2 + close + 2]),
        }
        rest = &after[close + 2..];
    }
    out.push_str(rest);
    out
}

/// Android's pseudo-locales, in debug builds.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Pseudo {
    /// `en-XA`: accented and bracketed, to find untranslated and clipped text.
    Accented,
    /// `ar-XB`: right to left.
    Bidi,
}

fn pseudo(text: String, pseudo: Option<Pseudo>) -> String {
    match pseudo {
        None => text,
        Some(Pseudo::Accented) => {
            let accented: String = text
                .chars()
                .map(|c| match c {
                    'a' => 'á', 'e' => 'é', 'i' => 'î', 'o' => 'ö', 'u' => 'ü', 'c' => 'ç', 'n' => 'ñ', 'y' => 'ý', 's' => 'š', 'z' => 'ž',
                    'A' => 'Å', 'E' => 'É', 'I' => 'Î', 'O' => 'Ö', 'U' => 'Ü', 'C' => 'Ç', 'N' => 'Ñ', 'Y' => 'Ý', 'S' => 'Š', 'Z' => 'Ž',
                    other => other,
                })
                .collect();
            format!("[{accented}]")
        }
        // Right-to-left mark and override, as Android's ar-XB does to its resources: per line,
        // since a line break ends an override.
        Some(Pseudo::Bidi) => text.split('\n').map(|line| format!("\u{200F}\u{202E}{line}\u{202C}\u{200F}")).collect::<Vec<_>>().join("\n"),
    }
}

/// The language in effect, worked out from the catalog, the build and the platform.
#[derive(Clone, PartialEq, Debug)]
struct Current {
    /// A locale of the catalog (or the platform's language before one is installed).
    language: String,
    pseudo: Option<Pseudo>,
    /// The locale dates are written in: the platform's when it's the same language.
    locale: String,
}

static CURRENT: RwLock<Option<Current>> = RwLock::new(None);
/// The app's choice for this run, where the platform can't hold it ([`set_language`]).
static CHOSEN: Mutex<Option<String>> = Mutex::new(None);
static REVISION: AtomicU32 = AtomicU32::new(0);

fn current() -> Current {
    if let Some(current) = CURRENT.read().unwrap_or_else(PoisonError::into_inner).clone() {
        return current;
    }
    resolve()
}

fn resolve() -> Current {
    let platform = crate::platform::locale();
    let wanted = CHOSEN.lock().unwrap_or_else(PoisonError::into_inner).clone().unwrap_or_else(|| platform.clone());
    let Some(catalog) = catalog() else {
        return Current { language: language_of(&wanted), pseudo: None, locale: wanted };
    };
    let debug = crate::platform::debuggable();
    let pseudo = match debug {
        true if same_tag(&wanted, "en-XA") => Some(Pseudo::Accented),
        true if same_tag(&wanted, "ar-XB") => Some(Pseudo::Bidi),
        _ => None,
    };
    if pseudo.is_some() {
        return Current { language: catalog.source.to_owned(), pseudo, locale: platform };
    }
    let offered = |tag: &str| catalog.has(tag) && (debug || same_tag(tag, catalog.source) || catalog.shipped.iter().any(|s| same_tag(s, tag)));
    let language = [wanted.as_str(), &language_of(&wanted)]
        .into_iter()
        .find(|tag| offered(tag))
        .and_then(|tag| catalog.tag(tag))
        .unwrap_or(catalog.source)
        .to_owned();
    let locale = if language_of(&platform) == language_of(&language) { platform } else { language.clone() };
    Current { language, pseudo, locale }
}

/// The language words are in now: one of the catalog's locales (`"es"`), or before a catalog
/// is installed, the platform's language.
pub fn language() -> String {
    current().language
}

/// The locale for formatting dates and numbers: the platform's (`"en-US"`) when the app shows
/// its language, else the app's language.
pub fn locale() -> String {
    current().locale
}

/// What a language picker offers: the shipped languages in a release build, every locale of
/// the catalog in a debug build.
pub fn languages() -> Vec<String> {
    let Some(catalog) = catalog() else { return Vec::new() };
    let debug = crate::platform::debuggable();
    catalog.locales().filter(|tag| debug || same_tag(tag, catalog.source) || catalog.shipped.iter().any(|s| same_tag(s, tag))).map(str::to_owned).collect()
}

/// The app's language from now on (None: the phone's). Where the OS keeps a per-app language
/// (Android 13 and up), it's asked to, so its Settings show the choice and it lasts; the app
/// follows when the OS applies it. Elsewhere ferrotwin holds it for this run (an app that keeps
/// it sets it again at start; on iOS the OS applies it from the next launch).
pub fn set_language(language: Option<&str>) {
    let platform = PLATFORM.read().unwrap_or_else(PoisonError::into_inner).clone();
    let held = platform.is_some_and(|p| p.set_app_language(language.map(str::to_owned)));
    *CHOSEN.lock().unwrap_or_else(PoisonError::into_inner) = if held { None } else { language.map(str::to_owned) };
    refresh();
}

/// Bumped by each change of language (the platforms re-render static text when it moves).
pub fn revision() -> u32 {
    REVISION.load(Ordering::Relaxed)
}

type Listener = Arc<dyn Fn() + Send + Sync>;
static LISTENERS: Mutex<Vec<Listener>> = Mutex::new(Vec::new());

/// Runs `listener` now, and again after each change of language (to rename a notification
/// channel, say).
pub fn on_change(listener: impl Fn() + Send + Sync + 'static) {
    let listener: Listener = Arc::new(listener);
    LISTENERS.lock().unwrap_or_else(PoisonError::into_inner).push(listener.clone());
    listener();
}

/// A screen's model, told to re-read everything when the language changes.
#[doc(hidden)]
pub trait Refresh: Send + Sync {
    fn refresh(&self);
}

static SCREENS: Mutex<Vec<Arc<dyn Refresh>>> = Mutex::new(Vec::new());

/// The generated code, for each screen's shared model.
#[doc(hidden)]
pub fn refresh_on_language(screen: Arc<dyn Refresh>) {
    SCREENS.lock().unwrap_or_else(PoisonError::into_inner).push(screen);
}

/// Works the language out again (the catalog, the choice or the platform's locale changed);
/// if it's another, bumps the revision and tells the screens, the listeners and the platform.
pub(crate) fn refresh() {
    let next = resolve();
    {
        let mut current = CURRENT.write().unwrap_or_else(PoisonError::into_inner);
        if current.as_ref() == Some(&next) {
            return;
        }
        *current = Some(next);
    }
    let revision = REVISION.fetch_add(1, Ordering::Relaxed) + 1;
    let screens = SCREENS.lock().unwrap_or_else(PoisonError::into_inner).clone();
    for screen in screens {
        screen.refresh();
    }
    let listeners = LISTENERS.lock().unwrap_or_else(PoisonError::into_inner).clone();
    for listener in listeners {
        listener();
    }
    let platform = PLATFORM.read().unwrap_or_else(PoisonError::into_inner).clone();
    if let Some(platform) = platform {
        platform.changed(revision);
    }
}

/// The runtime's side of the app's language.
#[uniffi::export(with_foreign)]
pub trait LanguagePlatform: Send + Sync {
    /// Makes `language` the app's own language in the OS (None: the system's). False if the
    /// OS can't (Rust holds it then).
    fn set_app_language(&self, language: Option<String>) -> bool;
    /// The language changed: re-render what shows static words.
    fn changed(&self, revision: u32);
}

static PLATFORM: RwLock<Option<Arc<dyn LanguagePlatform>>> = RwLock::new(None);

/// The runtime, at startup.
#[uniffi::export]
pub fn language_platform(platform: Arc<dyn LanguagePlatform>) {
    *PLATFORM.write().unwrap_or_else(PoisonError::into_inner) = Some(platform);
}

/// The runtime, at startup where the app's choice is kept by the runtime itself (Android
/// before 13): the choice for this run.
#[uniffi::export]
pub fn language_restore(language: Option<String>) {
    *CHOSEN.lock().unwrap_or_else(PoisonError::into_inner) = language;
    refresh();
}

type Translator = Box<dyn Fn(&str) -> String + Send + Sync>;
static TRANSLATOR: RwLock<Option<Translator>> = RwLock::new(None);

/// Replaces the catalog for views' static `t("…")` with the app's own function.
pub fn set_translator(translate: impl Fn(&str) -> String + Send + Sync + 'static) {
    *TRANSLATOR.write().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(translate));
}

/// What a view shows for a static `t("ns:key")`; the generated SwiftUI and Compose call it.
#[uniffi::export]
pub fn translate(key: String) -> String {
    if let Some(translate) = TRANSLATOR.read().unwrap_or_else(PoisonError::into_inner).as_ref() {
        return translate(&key);
    }
    format(&key, &[])
}

/// "es-419" is "es_419"; tags compare without case.
fn same_tag(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.chars().zip(b.chars()).all(|(x, y)| x.eq_ignore_ascii_case(&y) || matches!((x, y), ('-', '_') | ('_', '-')))
}

fn language_of(tag: &str) -> String {
    tag.split(['-', '_']).next().unwrap_or("").to_ascii_lowercase()
}
