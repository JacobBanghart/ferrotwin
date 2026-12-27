//! Pick a person from the address book with the platform's own picker. The answer comes back to a
//! closure, on the UI thread and outside any action, never before the call returns, so it may
//! update a screen.
//!
//! - [`pick_phone`]: the person picks one phone number, in the system's picker, and the app
//!   gets it and their name with no permission on either platform (Android's phone picker
//!   grants the app that one entry; iOS's CNContactPickerViewController runs outside the app).
//! - [`pick`]: a person and their first number. Android asks for the contacts permission first
//!   and shows its contact list; iOS shows the same picker as `pick_phone`, without a permission.
//!
//! **Permissions are opt-in.** Reading the address book (`pick` on Android, [`find`],
//! [`permission`], [`request_permission`]) is the `address-book` feature, on by default: it adds
//! READ_CONTACTS and WRITE_CONTACTS to the Android manifest and needs `[contacts]
//! contacts-reason` for iOS. An app that only calls `pick_phone` turns it off
//! (`default-features = false`): its manifest and Info.plist ask for nothing, and neither app has the
//! code that reads the address book (App Store Connect would want a usage string for iOS's
//! CNContactStore, called or not).
//!
//! One picker at a time: a `pick` while one is showing (a double tap) shows nothing and answers
//! [`Pick::Cancelled`] at once; the picker that's up keeps its answer.
//!
//! [`find`] looks people up by name without any UI (for an assistant: "text Ada"), with their
//! phone numbers. It reads the address book, so it needs the contacts permission, which
//! [`request_permission`] asks for from the app's action; `find` never prompts.
//!
//! ```ignore
//! ferrotwin_contacts::pick_phone(|pick| match pick {
//!     Pick::Picked { name, phone } => …,   // the number they chose
//!     Pick::Cancelled | Pick::Failed | Pick::Denied => {}
//! });
//! ferrotwin_contacts::pick(|pick| match pick {
//!     Pick::Picked { name, phone } => …,
//!     Pick::Denied => …,
//!     Pick::Cancelled | Pick::Failed => {}
//! });
//! ferrotwin_contacts::find("ada", |found| match found {
//!     Ok(people) => …,                     // best match first
//!     Err(ContactsError::Denied) => …,
//!     Err(_) => {}
//! });
//! ```

use std::collections::HashMap;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex, PoisonError, RwLock};

uniffi::setup_scaffolding!();

/// How a pick ended.
#[derive(uniffi::Enum, Clone, Debug, PartialEq)]
pub enum Pick {
    /// The person's name and a phone number: the one they chose ([`pick_phone`]), or their first
    /// ([`pick`]). Either may be empty.
    Picked { name: String, phone: String },
    /// The app may not read the address book ([`pick`] on Android; never from [`pick_phone`]).
    Denied,
    Cancelled,
    /// Something went wrong reading the person.
    Failed,
}

/// A person [`find`] found.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct ContactMatch {
    /// Their name as the address book shows it.
    pub name: String,
    /// Their numbers, the primary one first, without repeats.
    pub phones: Vec<ContactPhone>,
}

/// A phone number of a [`ContactMatch`].
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct ContactPhone {
    /// As it's written in the address book.
    pub number: String,
    /// What kind: "mobile", "home", "work", "other", or the person's own label.
    pub label: String,
}

/// Whether the app may read the address book.
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContactsPermission {
    Granted,
    /// Asked and refused (or refused by policy).
    Denied,
    /// Not asked yet.
    Undetermined,
}

/// Why [`find`] couldn't look.
#[derive(uniffi::Enum, Clone, Debug, PartialEq, Eq)]
pub enum ContactsError {
    /// The app may not read the address book ([`permission`] isn't Granted).
    Denied,
    /// No platform installed (a host test).
    Unavailable,
    /// The platform failed, with its words for the log.
    Failed { message: String },
}

impl std::fmt::Display for ContactsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ContactsError::Denied => f.write_str("the app may not read contacts"),
            ContactsError::Unavailable => f.write_str("there's no address book"),
            ContactsError::Failed { message } => write!(f, "reading contacts failed: {message}"),
        }
    }
}

impl std::error::Error for ContactsError {}

/// The native side: ferrotwin-contacts' Kotlin and Swift implement it, and install it at startup.
#[uniffi::export(with_foreign)]
pub trait ContactsPlatform: Send + Sync {
    /// Shows the picker; the answer comes back through [`contacts_picked`].
    fn pick(&self);
    /// Shows the phone-number picker, without a permission; the answer comes back through
    /// [`contacts_picked`].
    fn pick_phone(&self);
    /// The address book permission now; never prompts.
    fn permission(&self) -> ContactsPermission;
    /// The system's prompt; the answer comes back through [`contacts_permission_answered`].
    fn request_permission(&self);
    /// Looks up people whose name matches `name` (the platform's own matching: any word's
    /// start), off the main thread; the answer comes back through [`contacts_found`] with `id`.
    fn find(&self, id: u64, name: String);
}

static PLATFORM: RwLock<Option<Arc<dyn ContactsPlatform>>> = RwLock::new(None);
/// The answer of the picker that's showing.
static ANSWER: Mutex<Option<Box<dyn FnOnce(Pick) + Send>>> = Mutex::new(None);
type PermissionAnswer = Box<dyn FnOnce(ContactsPermission) + Send>;
static PERMISSION_ANSWER: Mutex<Option<PermissionAnswer>> = Mutex::new(None);
type Found = Box<dyn FnOnce(Result<Vec<ContactMatch>, ContactsError>) + Send>;
/// What's waiting for a lookup, by id, with the name it asked for (to rank the answer).
static FINDING: Mutex<Option<HashMap<u64, (String, Found)>>> = Mutex::new(None);
#[cfg_attr(not(feature = "address-book"), allow(dead_code))]
static NEXT_FIND: AtomicU64 = AtomicU64::new(1);

/// Called by the native adapter at startup, and by tests with a fake.
#[uniffi::export]
pub fn install_contacts_platform(platform: Arc<dyn ContactsPlatform>) {
    *PLATFORM.write().unwrap_or_else(PoisonError::into_inner) = Some(platform);
}

/// Shows the picker; `answer` gets how it ended. While one is showing, shows nothing and answers
/// [`Pick::Cancelled`].
#[cfg(feature = "address-book")]
pub fn pick(answer: impl FnOnce(Pick) + Send + 'static) {
    show(answer, |platform| platform.pick());
}

/// Shows the system's picker of phone numbers: the person picks a contact's number, and `answer`
/// gets it and the contact's name, with no permission on either platform: Android's picker
/// (`ACTION_PICK` on the phone numbers) grants the app that one entry, iOS's
/// CNContactPickerViewController runs outside the app. People without a number can't be
/// picked. One picker at a time, shared with [`pick`]: while one is showing, shows nothing and
/// answers [`Pick::Cancelled`].
pub fn pick_phone(answer: impl FnOnce(Pick) + Send + 'static) {
    show(answer, |platform| platform.pick_phone());
}

/// One picker at a time: `answer` waits for the picker `open` shows.
fn show(answer: impl FnOnce(Pick) + Send + 'static, open: impl FnOnce(&dyn ContactsPlatform)) {
    {
        let mut waiting = ANSWER.lock().unwrap_or_else(PoisonError::into_inner);
        if waiting.is_some() {
            log::warn!("ferrotwin-contacts: a picker is showing already; this pick answers Cancelled");
            return ferrotwin::task::on_main(move || answer(Pick::Cancelled));
        }
        *waiting = Some(Box::new(answer));
    }
    let platform = PLATFORM.read().unwrap_or_else(PoisonError::into_inner).clone();
    match platform {
        Some(platform) => open(platform.as_ref()),
        None => {
            log::warn!("ferrotwin-contacts: no platform installed");
            contacts_picked(Pick::Failed);
        }
    }
}

/// The native adapter, when the picker is done.
#[uniffi::export]
pub fn contacts_picked(pick: Pick) {
    let answer = ANSWER.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(answer) = answer {
        ferrotwin::task::on_main(move || answer(pick));
    }
}

#[cfg_attr(not(feature = "address-book"), allow(dead_code))]
fn platform() -> Option<Arc<dyn ContactsPlatform>> {
    PLATFORM.read().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Whether the app may read the address book now. Never prompts. Undetermined with no platform.
/// (Android's; iOS's picker needs none, so `pick` works whatever this says.)
#[cfg(feature = "address-book")]
pub fn permission() -> ContactsPermission {
    platform().map_or(ContactsPermission::Undetermined, |p| p.permission())
}

/// Asks to read the address book (the system's prompt) when it hasn't been answered; `answer`
/// gets the permission after, on the UI thread and outside any action, never before this
/// returns. Granted already, or the system won't prompt again: that, without a prompt. One
/// prompt at a time.
#[cfg(feature = "address-book")]
pub fn request_permission(answer: impl FnOnce(ContactsPermission) + Send + 'static) {
    let Some(platform) = platform() else {
        return ferrotwin::task::on_main(move || answer(ContactsPermission::Denied));
    };
    let now = platform.permission();
    if now == ContactsPermission::Granted {
        return ferrotwin::task::on_main(move || answer(now));
    }
    {
        let mut waiting = PERMISSION_ANSWER.lock().unwrap_or_else(PoisonError::into_inner);
        if waiting.is_some() {
            return ferrotwin::task::on_main(move || answer(now));
        }
        *waiting = Some(Box::new(answer));
    }
    platform.request_permission();
}

/// The native adapter, with the permission after the prompt.
#[uniffi::export]
pub fn contacts_permission_answered(permission: ContactsPermission) {
    let answer = PERMISSION_ANSWER.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(answer) = answer {
        ferrotwin::task::on_main(move || answer(permission));
    }
}

/// The people whose name matches `name`, with their phone numbers, best match first (see
/// [`rank`]); empty when there's none. `answer` runs on the UI thread and outside any action,
/// never before this returns. Never prompts: without the permission it answers
/// `Err(ContactsError::Denied)`.
#[cfg(feature = "address-book")]
pub fn find(name: &str, answer: impl FnOnce(Result<Vec<ContactMatch>, ContactsError>) + Send + 'static) {
    let Some(platform) = platform() else {
        log::warn!("ferrotwin-contacts: no platform installed");
        return ferrotwin::task::on_main(move || answer(Err(ContactsError::Unavailable)));
    };
    let name = name.trim().to_owned();
    if name.is_empty() {
        return ferrotwin::task::on_main(move || answer(Ok(Vec::new())));
    }
    if platform.permission() != ContactsPermission::Granted {
        return ferrotwin::task::on_main(move || answer(Err(ContactsError::Denied)));
    }
    let id = NEXT_FIND.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    FINDING.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default().insert(id, (name.clone(), Box::new(answer)));
    platform.find(id, name);
}

/// The native adapter, with what the lookup `id` found, or why it couldn't look.
#[uniffi::export]
pub fn contacts_found(id: u64, matches: Vec<ContactMatch>, error: Option<ContactsError>) {
    let waiting = FINDING.lock().unwrap_or_else(PoisonError::into_inner).as_mut().and_then(|f| f.remove(&id));
    if let Some((name, answer)) = waiting {
        let result = match error {
            Some(error) => Err(error),
            None => Ok(rank(&name, matches)),
        };
        ferrotwin::task::on_main(move || answer(result));
    }
}

/// `matches` best first for `query`: the whole name, then the name's start, then a word's start,
/// then anywhere in it, then the rest (the platform's own fuzzier matches); alphabetical within
/// each, ignoring case. People without a number go last, and each person's numbers lose repeats
/// (the same digits written twice).
pub fn rank(query: &str, matches: Vec<ContactMatch>) -> Vec<ContactMatch> {
    let query = fold(query);
    let score = |name: &str| {
        let name = fold(name);
        if name == query {
            0
        } else if name.starts_with(&query) {
            1
        } else if name.split(' ').any(|word| word.starts_with(&query)) {
            2
        } else if name.contains(&query) {
            3
        } else {
            4
        }
    };
    let mut matches: Vec<ContactMatch> = matches
        .into_iter()
        .map(|mut m| {
            let mut seen = std::collections::HashSet::new();
            m.phones.retain(|p| {
                let digits: String = p.number.chars().filter(char::is_ascii_digit).collect();
                !digits.is_empty() && seen.insert(digits)
            });
            m
        })
        .collect();
    matches.sort_by_cached_key(|m| (m.phones.is_empty(), score(&m.name), fold(&m.name)));
    matches
}

/// Lowercase, words separated by one space.
fn fold(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake;
    impl ContactsPlatform for Fake {
        fn pick(&self) {
            contacts_picked(Pick::Picked { name: "Ada Lovelace".into(), phone: "+15550100100".into() });
        }
        fn pick_phone(&self) {
            contacts_picked(Pick::Picked { name: "Ada Lovelace".into(), phone: "+44 20 7946 0000".into() });
        }
        fn permission(&self) -> ContactsPermission {
            ContactsPermission::Granted
        }
        fn request_permission(&self) {}
        fn find(&self, id: u64, _name: String) {
            let person = |name: &str, numbers: &[&str]| ContactMatch {
                name: name.into(),
                phones: numbers.iter().map(|n| ContactPhone { number: (*n).into(), label: "mobile".into() }).collect(),
            };
            // From another thread, after returning, as the adapter does.
            std::thread::spawn(move || {
                let found = vec![person("Adam Ant", &["555 0101"]), person("Grace Ada", &["555 0102"]), person("Ada", &[]), person("Ada Lovelace", &["+1 555 0100", "+15550100"])];
                contacts_found(id, found, None);
            });
        }
    }

    /// The platform is global: one test at a time.
    static SERIAL: Mutex<()> = Mutex::new(());

    /// The fake answers at once, inside the call, as no device does: the answer still waits for
    /// the action that asked to end, and comes on the UI thread (`settle` runs its queue here).
    #[test]
    fn answers_wait_for_the_action_to_end() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        install_contacts_platform(Arc::new(Fake));
        let got = Arc::new(Mutex::new(None));
        let seen = got.clone();
        pick(move |p| *seen.lock().unwrap() = Some((p, std::thread::current().id())));
        assert_eq!(*got.lock().unwrap(), None, "the platform answered at once; the answer waits");
        ferrotwin::task::settle();
        assert_eq!(*got.lock().unwrap(), Some((Pick::Picked { name: "Ada Lovelace".into(), phone: "+15550100100".into() }, std::thread::current().id())));
    }

    /// Shows the picker and leaves it up, as a person choosing does: the test answers.
    #[derive(Default)]
    struct Showing(Mutex<u32>);
    impl ContactsPlatform for Showing {
        fn pick(&self) {
            *self.0.lock().unwrap() += 1;
        }
        fn pick_phone(&self) {
            *self.0.lock().unwrap() += 1;
        }
        fn permission(&self) -> ContactsPermission {
            ContactsPermission::Denied
        }
        fn request_permission(&self) {
            contacts_permission_answered(ContactsPermission::Denied);
        }
        fn find(&self, _id: u64, _name: String) {
            unreachable!("never without the permission")
        }
    }

    /// A double tap: the second pick shows no second picker and answers Cancelled; the first
    /// gets what the person picks.
    #[test]
    fn a_second_pick_while_one_shows_is_cancelled() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let showing = Arc::new(Showing::default());
        install_contacts_platform(showing.clone());
        let got = Arc::new(Mutex::new(Vec::new()));
        let (first, second) = (got.clone(), got.clone());
        pick(move |p| first.lock().unwrap().push(("first", p)));
        pick(move |p| second.lock().unwrap().push(("second", p)));
        assert_eq!(*showing.0.lock().unwrap(), 1, "one picker");
        assert!(got.lock().unwrap().is_empty(), "never before pick returns");
        ferrotwin::task::settle();
        assert_eq!(*got.lock().unwrap(), [("second", Pick::Cancelled)]);

        let ada = Pick::Picked { name: "Ada Lovelace".into(), phone: "+15550100100".into() };
        contacts_picked(ada.clone());
        ferrotwin::task::settle();
        assert_eq!(*got.lock().unwrap(), [("second", Pick::Cancelled), ("first", ada)]);

        // Answered: the next pick shows the picker again.
        let third = got.clone();
        pick(move |p| third.lock().unwrap().push(("third", p)));
        assert_eq!(*showing.0.lock().unwrap(), 2);
        contacts_picked(Pick::Cancelled);
        ferrotwin::task::settle();
        assert_eq!(got.lock().unwrap().last(), Some(&("third", Pick::Cancelled)));
    }

    /// The number picker answers like the contact picker, and shares its one-at-a-time: a phone
    /// pick while a contact pick shows is Cancelled.
    #[test]
    fn a_picked_number_comes_back_and_shares_the_one_picker() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        install_contacts_platform(Arc::new(Fake));
        let got = Arc::new(Mutex::new(None));
        let seen = got.clone();
        pick_phone(move |p| *seen.lock().unwrap() = Some(p));
        assert_eq!(*got.lock().unwrap(), None, "never before pick_phone returns");
        ferrotwin::task::settle();
        assert_eq!(*got.lock().unwrap(), Some(Pick::Picked { name: "Ada Lovelace".into(), phone: "+44 20 7946 0000".into() }));

        let showing = Arc::new(Showing::default());
        install_contacts_platform(showing.clone());
        let got = Arc::new(Mutex::new(Vec::new()));
        let (first, second) = (got.clone(), got.clone());
        pick(move |p| first.lock().unwrap().push(("contact", p)));
        pick_phone(move |p| second.lock().unwrap().push(("phone", p)));
        assert_eq!(*showing.0.lock().unwrap(), 1, "one picker");
        contacts_picked(Pick::Cancelled);
        ferrotwin::task::settle();
        assert_eq!(*got.lock().unwrap(), [("phone", Pick::Cancelled), ("contact", Pick::Cancelled)]);
    }

    #[test]
    fn no_platform_answers_failed() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        *PLATFORM.write().unwrap() = None;
        let got = Arc::new(Mutex::new(None));
        let seen = got.clone();
        pick(move |p| *seen.lock().unwrap() = Some(p));
        assert_eq!(*got.lock().unwrap(), None, "never before pick returns");
        ferrotwin::task::settle();
        assert_eq!(*got.lock().unwrap(), Some(Pick::Failed));
    }

    fn wait_for<T: Clone>(got: &Mutex<Option<T>>) -> T {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            ferrotwin::task::settle();
            if let Some(value) = got.lock().unwrap().clone() {
                return value;
            }
            assert!(std::time::Instant::now() < deadline, "no answer");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn find_ranks_people_and_their_numbers() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        install_contacts_platform(Arc::new(Fake));
        let got = Arc::new(Mutex::new(None));
        let seen = got.clone();
        find(" ada ", move |found| *seen.lock().unwrap() = Some(found));
        assert_eq!(*got.lock().unwrap(), None, "never before find returns");
        let found = wait_for(&got).unwrap();
        let names: Vec<&str> = found.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["Ada Lovelace", "Adam Ant", "Grace Ada", "Ada"], "starts, then a word's start, then no number");
        assert_eq!(found[0].phones, [ContactPhone { number: "+1 555 0100".into(), label: "mobile".into() }], "the same digits once");
    }

    #[test]
    fn find_without_the_permission_doesnt_look_or_prompt() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        install_contacts_platform(Arc::new(Showing::default()));
        let got = Arc::new(Mutex::new(None));
        let seen = got.clone();
        find("ada", move |found| *seen.lock().unwrap() = Some(found));
        assert_eq!(wait_for(&got), Err(ContactsError::Denied));
        let asked = Arc::new(Mutex::new(None));
        let seen = asked.clone();
        request_permission(move |p| *seen.lock().unwrap() = Some(p));
        assert_eq!(wait_for(&asked), ContactsPermission::Denied);

        *PLATFORM.write().unwrap() = None;
        let got = Arc::new(Mutex::new(None));
        let seen = got.clone();
        find("ada", move |found| *seen.lock().unwrap() = Some(found));
        assert_eq!(wait_for(&got), Err(ContactsError::Unavailable));
    }
}
