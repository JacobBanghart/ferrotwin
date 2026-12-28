//! In-app purchases: things used up (coins), things kept (an unlocked feature) and subscriptions,
//! sold by the phone's own store. StoreKit 2 on iOS, Google Play Billing on Android.
//!
//! ```ignore
//! // In ferrotwin.toml's `start`: what the app sells, and what to do with every purchase.
//! ferrotwin_store::start(
//!     vec![StoreProductQuery::consumable("coins"), StoreProductQuery::subscription("club")],
//!     |purchase| deliver(purchase),
//! );
//! // The shop's screen, with the store's own titles and prices:
//! ferrotwin_store::products(|result| …);
//! // Its button:
//! ferrotwin_store::purchase("coins", |result| match result {
//!     Ok(purchase) => deliver(purchase),
//!     Err(StoreError::Cancelled) => {}
//!     Err(StoreError::Pending) => …,        // not paid yet: `start`'s handler gets it when it is
//!     Err(e) => …,
//! });
//!
//! fn deliver(purchase: StorePurchase) {
//!     // Your server checks `purchase.proof` with the store and grants it. Then, and only then:
//!     ferrotwin_store::finish(&purchase, |result| …);
//! }
//! ```
//!
//! **A purchase isn't over until [`finish`].** The store gives back an unfinished one at every
//! launch, so one paid for just before the app was killed isn't lost. Google refunds what isn't
//! finished within three days.
//!
//! **Every purchase handed to the app is paid for.** One still waiting for a parent or a payment is
//! [`StoreError::Pending`], and reaches [`start`]'s handler once it's paid.
//!
//! Answers come on the UI thread and outside any action, never before the call returns.
//! docs/reference/ferrotwin-store.md has the store accounts' setup and what the server checks.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError, RwLock};

uniffi::setup_scaffolding!();

/// How a product is sold.
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreProductKind {
    /// Used up and bought again: coins, lives.
    Consumable,
    /// Bought once and kept: a feature, a level pack.
    NonConsumable,
    /// Paid for again each period, until it's cancelled.
    Subscription,
}

/// A product the app sells: its ID in App Store Connect and the Play Console, the same in both.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct StoreProductQuery {
    pub id: String,
    /// As it's set up in the stores. Google's doesn't tell what's used up from what's kept, so
    /// this decides whether [`finish`] lets it be bought again.
    pub kind: StoreProductKind,
}

impl StoreProductQuery {
    pub fn consumable(id: impl Into<String>) -> Self {
        StoreProductQuery { id: id.into(), kind: StoreProductKind::Consumable }
    }

    pub fn non_consumable(id: impl Into<String>) -> Self {
        StoreProductQuery { id: id.into(), kind: StoreProductKind::NonConsumable }
    }

    pub fn subscription(id: impl Into<String>) -> Self {
        StoreProductQuery { id: id.into(), kind: StoreProductKind::Subscription }
    }
}

/// A product as the store sells it to this person: their language, their currency.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct StoreProduct {
    pub id: String,
    pub kind: StoreProductKind,
    pub title: String,
    pub description: String,
    /// The price as the store writes it ("€0.99"). Show this one: it's what they pay. For a
    /// subscription, each period's, after any introductory offer.
    pub price: String,
    /// The price in millionths of the currency's unit, to compare or add up.
    pub price_micros: i64,
    /// ISO 4217 ("EUR").
    pub currency: String,
    /// A subscription's period, ISO 8601 ("P1M", "P1Y").
    pub period: Option<String>,
}

/// A purchase that's paid for.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct StorePurchase {
    pub product_id: String,
    pub kind: StoreProductKind,
    /// The App Store's transaction ID, or Google's order ID, which some test purchases don't have
    /// (empty).
    pub transaction_id: String,
    /// What the app's server checks with the store. iOS: the transaction, signed by Apple (a JWS).
    /// Android: the purchase token.
    pub proof: String,
    /// Milliseconds since 1970.
    pub purchased_at_ms: i64,
    /// How many, where the store lets people buy several at once. Otherwise 1.
    pub quantity: u32,
}

/// Why the store said no.
#[derive(uniffi::Enum, Clone, Debug, PartialEq, Eq)]
pub enum StoreError {
    /// They closed the store's sheet.
    Cancelled,
    /// Ordered, not paid for: a parent has to approve it (iOS), or they pay in a shop (Android), or
    /// it's a cheaper subscription that starts when the one they have runs out (iOS). [`start`]'s
    /// handler gets the purchase when it's paid, which may be days, or never.
    Pending,
    /// This phone may not buy: Screen Time, or one a company manages.
    Denied,
    /// No store here: no Google Play or no account in it, or no platform installed (a host test).
    Unavailable,
    /// The store doesn't sell this: not in [`start`]'s list, not set up, or not in this country.
    /// From [`finish`], Android: the store no longer has the purchase. It was refunded, or finished
    /// on another phone.
    NotFound { id: String },
    /// They have it already: a consumable whose last purchase isn't finished, and on Android
    /// anything they own (iOS answers with the purchase they have). A purchase the app never tried
    /// to finish goes to [`start`]'s handler again.
    AlreadyOwned,
    /// iOS: Apple's signature on the purchase isn't right. Deliver nothing.
    Unverified,
    /// The store didn't answer: no network, or its own trouble. Try again.
    Network { message: String },
    /// The store's sheet is up already.
    Busy,
    /// Something else, in the platform's words for the log.
    Failed { message: String },
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::Cancelled => f.write_str("cancelled"),
            StoreError::Pending => f.write_str("not paid for yet"),
            StoreError::Denied => f.write_str("this phone may not buy"),
            StoreError::Unavailable => f.write_str("no store on this phone"),
            StoreError::NotFound { id } => write!(f, "the store doesn't sell {id:?}"),
            StoreError::AlreadyOwned => f.write_str("they own it already"),
            StoreError::Unverified => f.write_str("the store's signature isn't right"),
            StoreError::Network { message } => write!(f, "the store didn't answer: {message}"),
            StoreError::Busy => f.write_str("a purchase is under way already"),
            StoreError::Failed { message } => write!(f, "the store failed: {message}"),
        }
    }
}

impl std::error::Error for StoreError {}

/// The native side: ferrotwin-store's Kotlin and Swift implement it, and install it at startup.
/// Each `id` is answered once, by [`store_failed`] or the call's own answer.
#[uniffi::export(with_foreign)]
pub trait StorePlatform: Send + Sync {
    /// Hand over every unfinished purchase of `products`, now and whenever one comes, through
    /// [`store_purchased`]. Called again, with the new list, if the app calls [`start`] again.
    fn watch(&self, products: Vec<StoreProductQuery>);
    /// Answered by [`store_products`], with those the store has.
    fn products(&self, id: u64, products: Vec<StoreProductQuery>);
    /// Shows the store's sheet. Answered by [`store_purchased`] with a purchase of `product`, and by
    /// [`store_failed`] in any case after that: a second answer is dropped, and none would leave
    /// every later purchase `Busy`.
    fn purchase(&self, id: u64, product: StoreProductQuery);
    /// Answered by [`store_finished`].
    fn finish_purchase(&self, id: u64, purchase: StorePurchase);
    /// Answered by [`store_owned`]; `sync` asks the App Store again first.
    fn owned(&self, id: u64, sync: bool);
}

type Purchases = Arc<dyn Fn(StorePurchase) + Send + Sync>;
type Answer<T> = Box<dyn FnOnce(Result<T, StoreError>) + Send>;

enum Waiting {
    /// What was asked about, which a later `start` may change.
    Products(Vec<StoreProductQuery>, Answer<Vec<StoreProduct>>),
    /// The one purchase whose sheet is up, and its product, which a later `start` may leave out.
    Purchase(StoreProductQuery, Answer<StorePurchase>),
    /// The purchase, and everyone who asked while it's under way: nobody when it's this crate,
    /// trying again.
    Finish(StorePurchase, Vec<Answer<()>>),
    Owned(Answer<Vec<StorePurchase>>),
}

impl Waiting {
    fn refuse(self, error: StoreError) {
        ferrotwin::task::on_main(move || match self {
            Waiting::Products(_, answer) => answer(Err(error)),
            Waiting::Purchase(_, answer) => answer(Err(error)),
            Waiting::Finish(_, answers) if answers.is_empty() => log::info!("ferrotwin-store: still not finished: {error}"),
            Waiting::Finish(_, answers) => answers.into_iter().for_each(|answer| answer(Err(error.clone()))),
            Waiting::Owned(answer) => answer(Err(error)),
        });
    }
}

/// How far a purchase got in this process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// The app has it.
    Told,
    /// The app delivered it, and the store is being told.
    Finishing,
    /// The app delivered it, and the store wasn't told, or didn't say.
    Unclear,
    Finished,
}

struct Known {
    product: String,
    stage: Stage,
}

#[derive(Default)]
struct Shop {
    /// What the app sells, and who hears of a purchase: [`start`]'s, None before it.
    open: Option<(Vec<StoreProductQuery>, Purchases)>,
    next: u64,
    waiting: HashMap<u64, Waiting>,
    /// The purchases the app has had in this process, by [`key`]. The store repeats itself, and may
    /// be behind: what it says is unfinished can be finished already.
    known: HashMap<String, Known>,
    /// New purchases of the product whose sheet is up, that didn't come from the sheet: the sheet's
    /// own, told early (iOS), or another one. The sheet's end says which.
    held: Vec<StorePurchase>,
    /// Products bought that the app doesn't sell, logged once each.
    strange: HashSet<String>,
}

impl Shop {
    fn kind(&self, id: &str) -> Option<StoreProductKind> {
        self.open.as_ref()?.0.iter().find(|p| p.id == id).map(|p| p.kind)
    }

    /// The purchase whose sheet is up.
    fn buying(&self) -> Option<(u64, &StoreProductQuery)> {
        self.waiting.iter().find_map(|(id, waiting)| match waiting {
            Waiting::Purchase(product, _) => Some((*id, product)),
            _ => None,
        })
    }

    fn wait(&mut self, waiting: Waiting) -> u64 {
        if let Waiting::Finish(purchase, _) = &waiting {
            // Unclear stays: what the store says next is about the try before, too.
            if self.stage(purchase) != Some(Stage::Unclear) {
                self.reached(&purchase.clone(), Stage::Finishing);
            }
        }
        self.next += 1;
        self.waiting.insert(self.next, waiting);
        self.next
    }

    fn stage(&self, purchase: &StorePurchase) -> Option<Stage> {
        self.known.get(&key(purchase)).map(|known| known.stage)
    }

    /// Who waits for `purchase` to be finished, if that's under way.
    fn finishing(&mut self, purchase: &StorePurchase) -> Option<&mut Vec<Answer<()>>> {
        self.waiting.values_mut().find_map(|waiting| match waiting {
            Waiting::Finish(p, answers) if key(p) == key(purchase) => Some(answers),
            _ => None,
        })
    }

    /// The sheet `id` gave `result`; what was held for it, if it was something else, is the handler's.
    /// On the UI thread's queue with the lock held, so that two arrive in order.
    fn sheet_ended(&mut self, id: u64, result: Result<StorePurchase, StoreError>) {
        let Some(Waiting::Purchase(_, answer)) = self.waiting.remove(&id) else { return };
        let given = result.as_ref().ok().map(key);
        if let Ok(purchase) = &result {
            // Not back to Told: one they own, given again.
            if self.stage(purchase).is_none() {
                self.reached(purchase, Stage::Told);
            }
        }
        ferrotwin::task::on_main(move || answer(result));
        for purchase in std::mem::take(&mut self.held) {
            if given.as_ref() != Some(&key(&purchase)) {
                self.hand_over(purchase);
            }
        }
    }

    fn hand_over(&mut self, purchase: StorePurchase) {
        if let Some((_, on_purchase)) = &self.open {
            let on_purchase = on_purchase.clone();
            self.reached(&purchase, Stage::Told);
            ferrotwin::task::on_main(move || on_purchase(purchase));
        }
    }

    /// `Finished` is for good.
    fn reached(&mut self, purchase: &StorePurchase, stage: Stage) {
        if self.stage(purchase) == Some(Stage::Finished) {
            return;
        }
        self.known.insert(key(purchase), Known { product: purchase.product_id.clone(), stage });
    }
}

static PLATFORM: RwLock<Option<Arc<dyn StorePlatform>>> = RwLock::new(None);
static SHOP: Mutex<Option<Shop>> = Mutex::new(None);

fn shop<T>(with: impl FnOnce(&mut Shop) -> T) -> T {
    with(SHOP.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(Shop::default))
}

/// Called by the native adapter at startup, and by tests with a fake.
#[uniffi::export]
pub fn install_store_platform(platform: Arc<dyn StorePlatform>) {
    *PLATFORM.write().unwrap_or_else(PoisonError::into_inner) = Some(platform.clone());
    if let Some(products) = shop(|shop| shop.open.as_ref().map(|(products, _)| products.clone())) {
        platform.watch(products);
    }
}

fn platform() -> Option<Arc<dyn StorePlatform>> {
    PLATFORM.read().unwrap_or_else(PoisonError::into_inner).clone()
}

/// What the app sells, and what it does with a purchase that didn't come as [`purchase`]'s answer:
/// one paid for just before the app was killed, one that was [`StoreError::Pending`], one made in
/// the store itself (a gift code), a subscription's renewal on iOS. Each comes at every launch until
/// it's [`finish`]ed, and once in a launch, on the UI thread.
///
/// Call it in ferrotwin.toml's `start`, before anything else here. Keep a product in the list for as
/// long as someone may own it: a purchase of any other is left alone (and logged). A second call
/// replaces both, for a list that comes from the server.
pub fn start(products: Vec<StoreProductQuery>, on_purchase: impl Fn(StorePurchase) + Send + Sync + 'static) {
    shop(|shop| shop.open = Some((products.clone(), Arc::new(on_purchase))));
    match platform() {
        Some(platform) => platform.watch(products),
        None => log::debug!("ferrotwin-store: no platform installed yet"),
    }
}

/// Asks the platform something, under an id of its own, or answers why not.
fn ask(waiting: Waiting, call: impl FnOnce(&dyn StorePlatform, u64)) {
    let Some(platform) = platform() else {
        log::warn!("ferrotwin-store: no platform installed");
        return waiting.refuse(StoreError::Unavailable);
    };
    let id = shop(|shop| {
        if shop.open.is_none() {
            waiting.refuse(StoreError::Failed { message: "ferrotwin_store::start wasn't called".into() });
            return None;
        }
        if matches!(waiting, Waiting::Purchase(..)) && shop.buying().is_some() {
            waiting.refuse(StoreError::Busy);
            return None;
        }
        Some(shop.wait(waiting))
    });
    if let Some(id) = id {
        call(&*platform, id);
    }
}

/// [`start`]'s products as the store has them, in that order. One it doesn't have (not set up, not
/// approved yet, not sold in this country) is missing from the answer, and logged.
pub fn products(answer: impl FnOnce(Result<Vec<StoreProduct>, StoreError>) + Send + 'static) {
    let products = shop(|shop| shop.open.as_ref().map(|(products, _)| products.clone())).unwrap_or_default();
    ask(Waiting::Products(products.clone(), Box::new(answer)), |platform, id| platform.products(id, products));
}

/// Shows the store's own sheet for one of [`start`]'s products, from the app's action, with the app
/// on screen. Have your server check the purchase, deliver it, then [`finish`] it. One at a time. If
/// the system ends the app under the sheet, nothing answers, and what was paid for comes to
/// [`start`]'s handler at the next launch.
pub fn purchase(product_id: impl Into<String>, answer: impl FnOnce(Result<StorePurchase, StoreError>) + Send + 'static) {
    let id = product_id.into();
    let answer: Answer<StorePurchase> = Box::new(answer);
    // Without `start`, `ask` says so.
    let kind = shop(|shop| if shop.open.is_some() { shop.kind(&id) } else { Some(StoreProductKind::Consumable) });
    let Some(kind) = kind else {
        return ferrotwin::task::on_main(move || answer(Err(StoreError::NotFound { id })));
    };
    let product = StoreProductQuery { id, kind };
    ask(Waiting::Purchase(product.clone(), answer), |platform, id| platform.purchase(id, product));
}

/// The purchase is delivered: the store stops handing it over, and a consumable can be bought again.
/// Deliver first, and note the purchase by its `transaction_id` (or `proof`, if that's empty):
/// killed between the two, the app is handed it again.
///
/// After an error, call it again, or leave it: it's tried again when the store next mentions the
/// purchase, without handing it to the app a second time in this launch. Finishing one twice is fine.
pub fn finish(purchase: &StorePurchase, answer: impl FnOnce(Result<(), StoreError>) + Send + 'static) {
    finishing(purchase.clone(), Some(Box::new(answer)));
}

fn finishing(purchase: StorePurchase, answer: Option<Answer<()>>) {
    let mut answers: Vec<_> = answer.into_iter().collect();
    // One lock for the look and the change: an earlier try may end meanwhile.
    let under_way = shop(|shop| {
        if shop.stage(&purchase) == Some(Stage::Finished) {
            for answer in answers.drain(..) {
                ferrotwin::task::on_main(move || answer(Ok(())));
            }
            return true;
        }
        match shop.finishing(&purchase) {
            Some(waiting) => {
                waiting.append(&mut answers);
                true
            }
            None => false,
        }
    });
    if under_way {
        return;
    }
    ask(Waiting::Finish(purchase.clone(), answers), |platform, id| platform.finish_purchase(id, purchase));
}

/// What this person owns now: non-consumables and running subscriptions, on this phone or another
/// with the same store account. Ask at launch and when the app comes back, not once and for all: a
/// refund or an ended subscription is gone from here. Never prompts.
pub fn entitlements(answer: impl FnOnce(Result<Vec<StorePurchase>, StoreError>) + Send + 'static) {
    ask(Waiting::Owned(Box::new(answer)), |platform, id| platform.owned(id, false));
}

/// "Restore purchases", a button the App Store wants in an app that sells what's kept: as
/// [`entitlements`], but iOS asks Apple first, and may ask the person to sign in. Only from the
/// button.
pub fn restore(answer: impl FnOnce(Result<Vec<StorePurchase>, StoreError>) + Send + 'static) {
    ask(Waiting::Owned(Box::new(answer)), |platform, id| platform.owned(id, true));
}

/// What makes a purchase this one and no other.
fn key(purchase: &StorePurchase) -> String {
    let id = if purchase.transaction_id.is_empty() { &purchase.proof } else { &purchase.transaction_id };
    format!("{} {id}", purchase.product_id)
}

/// The native adapter, with the store's products for `id`.
#[uniffi::export]
pub fn store_products(id: u64, products: Vec<StoreProduct>) {
    let answered = shop(|shop| {
        let Some(Waiting::Products(asked, answer)) = shop.waiting.remove(&id) else { return None };
        let mut found = Vec::new();
        for asked in asked {
            match products.iter().find(|p| p.id == asked.id) {
                Some(product) => found.push(StoreProduct { kind: asked.kind, ..product.clone() }),
                None => log::warn!("ferrotwin-store: the store has no {:?} ({:?})", asked.id, asked.kind),
            }
        }
        Some((answer, found))
    });
    if let Some((answer, found)) = answered {
        ferrotwin::task::on_main(move || answer(Ok(found)));
    }
}

/// The native adapter, with purchases paid for and not finished, as often as it hears of them.
/// `answers`: the [`purchase`] whose sheet gave these.
#[uniffi::export]
pub fn store_purchased(answers: Option<u64>, purchases: Vec<StorePurchase>) {
    for mut purchase in purchases {
        let again = shop(|shop| {
            // The sheet that's up for this product, if one is.
            let buying = shop.buying().filter(|(_, product)| product.id == purchase.product_id).map(|(id, product)| (id, product.kind));
            let Some(kind) = shop.kind(&purchase.product_id).or(buying.map(|(_, kind)| kind)) else {
                if shop.strange.insert(purchase.product_id.clone()) {
                    log::warn!("ferrotwin-store: a purchase of {:?}, which isn't in start's list", purchase.product_id);
                }
                return None;
            };
            purchase.kind = kind;
            let buying = buying.map(|(id, _)| id);
            let sheet = buying.filter(|id| answers == Some(*id));
            let stage = shop.stage(&purchase);
            let used_up = kind == StoreProductKind::Consumable;
            match (stage, sheet) {
                // The sheet's: a new one, or one the app has had (iOS): what they own, or coins the app
                // never tried to finish.
                (None | Some(Stage::Told), Some(id)) => shop.sheet_ended(id, Ok(purchase)),
                (Some(_), Some(id)) if !used_up => shop.sheet_ended(id, Ok(purchase)),
                (None, None) if buying.is_some() => {
                    if !shop.held.iter().any(|held| key(held) == key(&purchase)) {
                        shop.held.push(purchase);
                    }
                }
                (None, None) => shop.hand_over(purchase),
                // Delivered already: not another bag of coins.
                (Some(stage), sheet) => {
                    if let Some(id) = sheet {
                        shop.sheet_ended(id, Err(StoreError::AlreadyOwned));
                    }
                    return (stage == Stage::Unclear).then_some(purchase);
                }
            }
            None
        });
        // The app delivered it, and the store still has it.
        if let Some(purchase) = again {
            finishing(purchase, None);
        }
    }
}

/// The native adapter, when `id`'s purchase is finished.
#[uniffi::export]
pub fn store_finished(id: u64) {
    finished(id);
}

fn finished(id: u64) {
    let answers = shop(|shop| match shop.waiting.remove(&id) {
        Some(Waiting::Finish(purchase, answers)) => {
            shop.reached(&purchase, Stage::Finished);
            answers
        }
        _ => Vec::new(),
    });
    for answer in answers {
        ferrotwin::task::on_main(move || answer(Ok(())));
    }
}

/// The native adapter, with everything the store account owns, for `id`.
#[uniffi::export]
pub fn store_owned(id: u64, purchases: Vec<StorePurchase>) {
    let answered = shop(|shop| {
        let Some(Waiting::Owned(answer)) = shop.waiting.remove(&id) else { return None };
        // Google counts coins not finished yet among them; Apple doesn't.
        let owned: Vec<_> = purchases
            .into_iter()
            .filter_map(|p| Some(StorePurchase { kind: shop.kind(&p.product_id)?, ..p }))
            .filter(|p| p.kind != StoreProductKind::Consumable)
            .collect();
        Some((answer, owned))
    });
    if let Some((answer, owned)) = answered {
        ferrotwin::task::on_main(move || answer(Ok(owned)));
    }
}

/// The native adapter, when `id` came to nothing.
#[uniffi::export]
pub fn store_failed(id: u64, error: StoreError) {
    let gone = shop(|shop| match shop.waiting.get(&id) {
        // A second try, and the store no longer has the coins: the first one worked.
        Some(Waiting::Finish(purchase, _)) => match shop.stage(purchase) {
            Some(Stage::Finished) => true,
            Some(Stage::Unclear) => purchase.kind == StoreProductKind::Consumable && matches!(error, StoreError::NotFound { .. }),
            _ => false,
        },
        _ => false,
    });
    if gone {
        return finished(id);
    }
    let waiting = shop(|shop| {
        if let Some(Waiting::Purchase(product, _)) = shop.waiting.get(&id) {
            if error == StoreError::AlreadyOwned {
                // Theirs, and perhaps the app never got to deliver it: the next time the store hands it
                // over counts. Not one it did deliver: the store may be behind.
                let product = product.id.clone();
                shop.known.retain(|_, known| known.product != product || known.stage != Stage::Told);
            }
            shop.sheet_ended(id, Err(error.clone()));
            return None;
        }
        let waiting = shop.waiting.remove(&id)?;
        // Gone, whatever it's asked next, or perhaps finished: another try will tell.
        if let (Waiting::Finish(purchase, _), false) = (&waiting, matches!(error, StoreError::NotFound { .. })) {
            shop.reached(purchase, Stage::Unclear);
        }
        Some(waiting)
    });
    if let Some(waiting) = waiting {
        waiting.refuse(error);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The platform and the shop are global: one test at a time.
    static SERIAL: Mutex<()> = Mutex::new(());

    #[derive(Clone, Debug, PartialEq)]
    enum Asked {
        Watch(usize),
        Products(Vec<StoreProductQuery>),
        Purchase(StoreProductQuery),
        Finish(StorePurchase),
        Owned(bool),
    }

    /// A store that answers when the test says.
    #[derive(Default)]
    struct Phone(Mutex<Vec<(u64, Asked)>>);
    impl Phone {
        fn heard(&self, id: u64, asked: Asked) {
            self.0.lock().unwrap().push((id, asked));
        }
        /// What was asked since the last look.
        fn asked(&self) -> Vec<(u64, Asked)> {
            std::mem::take(&mut *self.0.lock().unwrap())
        }
        /// The one thing asked since the last look.
        fn one(&self) -> (u64, Asked) {
            let mut asked = self.asked();
            assert_eq!(asked.len(), 1, "{asked:?}");
            asked.remove(0)
        }
    }
    impl StorePlatform for Phone {
        fn watch(&self, products: Vec<StoreProductQuery>) {
            self.heard(0, Asked::Watch(products.len()));
        }
        fn products(&self, id: u64, products: Vec<StoreProductQuery>) {
            self.heard(id, Asked::Products(products));
        }
        fn purchase(&self, id: u64, product: StoreProductQuery) {
            self.heard(id, Asked::Purchase(product));
        }
        fn finish_purchase(&self, id: u64, purchase: StorePurchase) {
            self.heard(id, Asked::Finish(purchase));
        }
        fn owned(&self, id: u64, sync: bool) {
            self.heard(id, Asked::Owned(sync));
        }
    }

    type Seen<T> = Arc<Mutex<Vec<T>>>;

    fn sold() -> Vec<StoreProductQuery> {
        vec![StoreProductQuery::consumable("coins"), StoreProductQuery::non_consumable("pro"), StoreProductQuery::subscription("club")]
    }

    fn reset() {
        *PLATFORM.write().unwrap_or_else(PoisonError::into_inner) = None;
        *SHOP.lock().unwrap_or_else(PoisonError::into_inner) = None;
        ferrotwin::task::settle();
    }

    /// A phone with the shop open, and what the handler got.
    fn open() -> (Arc<Phone>, Seen<StorePurchase>) {
        reset();
        let (phone, seen) = (Arc::new(Phone::default()), Seen::default());
        install_store_platform(phone.clone());
        let handled = seen.clone();
        start(sold(), move |purchase| handled.lock().unwrap().push(purchase));
        assert_eq!(phone.one().1, Asked::Watch(3));
        (phone, seen)
    }

    /// As the platform tells it: Google's can't say what's used up.
    fn bought(product: &str, transaction: &str) -> StorePurchase {
        StorePurchase {
            product_id: product.into(),
            kind: StoreProductKind::NonConsumable,
            transaction_id: transaction.into(),
            proof: format!("proof of {product}"),
            purchased_at_ms: 1,
            quantity: 1,
        }
    }

    fn answer<T: Send + 'static>(seen: &Seen<T>) -> impl FnOnce(T) + Send + 'static {
        let seen = seen.clone();
        move |result| seen.lock().unwrap().push(result)
    }

    fn take<T>(seen: &Seen<T>) -> Vec<T> {
        ferrotwin::task::settle();
        std::mem::take(&mut *seen.lock().unwrap())
    }

    #[test]
    fn a_purchase_is_answered_finished_and_told_once() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let (phone, handled) = open();
        let seen = Seen::default();
        purchase("coins", answer(&seen));
        let (id, asked) = phone.one();
        assert_eq!(asked, Asked::Purchase(StoreProductQuery::consumable("coins")));

        store_purchased(Some(id), vec![bought("coins", "1")]);
        assert!(seen.lock().unwrap().is_empty(), "the answer waits for the action to end");
        let coins = StorePurchase { kind: StoreProductKind::Consumable, ..bought("coins", "1") };
        assert_eq!(take(&seen), [Ok(coins.clone())], "with the kind the app gave");
        // The store hands it over again until it's finished: at a launch, when the app comes back.
        store_purchased(None, vec![bought("coins", "1")]);
        assert_eq!(take(&handled), []);

        let finished = Seen::default();
        finish(&coins, answer(&finished));
        let (id, asked) = phone.one();
        assert_eq!(asked, Asked::Finish(coins.clone()));
        store_failed(id, StoreError::Network { message: "offline".into() });
        store_finished(id);
        assert_eq!(take(&finished), [Err(StoreError::Network { message: "offline".into() })], "one answer");
        finish(&coins, answer(&finished));
        store_finished(phone.one().0);
        assert_eq!(take(&finished), [Ok(())]);
        finish(&coins, answer(&finished));
        assert_eq!((take(&finished), phone.asked()), (vec![Ok(())], vec![]), "finished twice is fine");

        // The next bag is another purchase.
        purchase("coins", answer(&seen));
        store_purchased(Some(phone.one().0), vec![bought("coins", "2")]);
        assert_eq!(take(&seen).len(), 1);
    }

    #[test]
    fn what_was_paid_for_elsewhere_reaches_the_handler_once() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let (phone, handled) = open();
        // At a launch: two that were never finished, and one the app doesn't sell. A test purchase
        // of Google's has no order.
        store_purchased(None, vec![bought("coins", ""), bought("pro", "7"), bought("gone", "8")]);
        store_purchased(None, vec![bought("coins", "")]);
        let handed = take(&handled);
        assert_eq!(handed.iter().map(|p| (&*p.product_id, p.kind)).collect::<Vec<_>>(), [("coins", StoreProductKind::Consumable), ("pro", StoreProductKind::NonConsumable)]);

        // A sheet is up for coins when a pending club is paid.
        let seen = Seen::default();
        purchase("coins", answer(&seen));
        let (id, _) = phone.one();
        store_purchased(None, vec![bought("club", "9")]);
        assert_eq!((take(&seen).len(), take(&handled).len()), (0, 1));
        store_failed(id, StoreError::Cancelled);
        assert_eq!(take(&seen), [Err(StoreError::Cancelled)]);
    }

    /// The App Store tells of a purchase on its own too, before the sheet's answer or after it.
    #[test]
    fn a_purchase_told_twice_is_handed_over_once() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let (phone, handled) = open();
        let seen = Seen::default();
        for (n, told_first) in [(1, true), (2, false)] {
            purchase("coins", answer(&seen));
            let (id, _) = phone.one();
            let coins = vec![bought("coins", &n.to_string())];
            store_purchased(if told_first { None } else { Some(id) }, coins.clone());
            store_purchased(if told_first { Some(id) } else { None }, coins);
            assert_eq!((take(&seen).len(), take(&handled).len()), (1, 0));
        }
        // Another bag, paid for elsewhere, while the sheet is up: the sheet isn't over, and both count.
        purchase("coins", answer(&seen));
        let (id, _) = phone.one();
        store_purchased(None, vec![bought("coins", "3")]);
        purchase("pro", answer(&seen));
        assert_eq!((take(&seen), take(&handled)), (vec![Err(StoreError::Busy)], vec![]));
        store_purchased(Some(id), vec![bought("coins", "4")]);
        let of = |p: &StorePurchase| p.transaction_id.clone();
        assert_eq!((take(&seen).iter().map(|r| of(r.as_ref().unwrap())).collect(), take(&handled).iter().map(of).collect()), (vec!["4".to_owned()], vec!["3".to_owned()]));
        purchase("coins", answer(&seen));
        let (id, _) = phone.one();
        store_purchased(None, vec![bought("coins", "5")]);
        store_failed(id, StoreError::Cancelled);
        assert_eq!((take(&seen), take(&handled).len()), (vec![Err(StoreError::Cancelled)], 1));

        // What they own already, bought again: iOS answers with the purchase they have.
        store_purchased(None, vec![bought("pro", "7")]);
        assert_eq!(take(&handled).len(), 1);
        purchase("pro", answer(&seen));
        let (id, _) = phone.one();
        store_purchased(None, vec![bought("pro", "7")]);
        assert_eq!(take(&seen), [], "not from the sheet");
        store_purchased(Some(id), vec![bought("pro", "7")]);
        assert_eq!((take(&seen).len(), take(&handled).len()), (1, 0));
    }

    #[test]
    fn owned_already_and_never_finished_comes_again() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let (phone, handled) = open();
        store_purchased(None, vec![bought("coins", "1"), bought("pro", "7")]);
        assert_eq!(take(&handled).len(), 2);
        let seen = Seen::default();
        purchase("coins", answer(&seen));
        store_failed(phone.one().0, StoreError::AlreadyOwned);
        store_purchased(None, vec![bought("coins", "1"), bought("pro", "7")]);
        assert_eq!(take(&seen), [Err(StoreError::AlreadyOwned)]);
        assert_eq!(take(&handled).iter().map(|p| &*p.product_id).collect::<Vec<_>>(), ["coins"]);
    }

    /// One payment, one delivery: the store is behind, or the sheet gives an old purchase.
    #[test]
    fn what_the_app_delivered_never_comes_again_in_this_launch() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let (phone, handled) = open();
        let (seen, finished) = (Seen::default(), Seen::default());
        store_purchased(None, vec![bought("coins", "1")]);
        let coins = take(&handled).remove(0);
        finish(&coins, answer(&finished));
        let (finishing, _) = phone.one();

        // Android: tapped again while it's being finished, and after.
        for _ in 0..2 {
            purchase("coins", answer(&seen));
            store_failed(phone.one().0, StoreError::AlreadyOwned);
            store_purchased(None, vec![bought("coins", "1")]);
            assert_eq!((take(&seen), take(&handled)), (vec![Err(StoreError::AlreadyOwned)], vec![]));
            assert_eq!(phone.asked(), []);
            store_finished(finishing);
        }
        // iOS: the sheet gives the old transaction.
        purchase("coins", answer(&seen));
        store_purchased(Some(phone.one().0), vec![bought("coins", "1")]);
        assert_eq!((take(&seen), take(&handled)), (vec![Err(StoreError::AlreadyOwned)], vec![]));
        assert_eq!(take(&finished), [Ok(())]);
    }

    #[test]
    fn a_finish_that_failed_is_tried_again_by_itself() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let (phone, handled) = open();
        let finished = Seen::default();
        store_purchased(None, vec![bought("coins", "1"), bought("pro", "7")]);
        let (coins, pro) = (handled.clone(), StoreError::NotFound { id: "pro".into() });
        let coins = take(&coins);
        for purchase in &coins {
            finish(purchase, answer(&finished));
        }
        for (id, _) in phone.asked() {
            store_failed(id, StoreError::Network { message: "offline".into() });
        }
        assert_eq!(take(&finished).len(), 2);

        // The app comes back: Google still has both, and is told again, once.
        for _ in 0..2 {
            store_purchased(None, vec![bought("coins", "1"), bought("pro", "7")]);
        }
        let again = phone.asked();
        assert_eq!(again.iter().map(|(_, asked)| asked.clone()).collect::<Vec<_>>(), [Asked::Finish(coins[0].clone()), Asked::Finish(coins[1].clone())]);
        assert_eq!(take(&handled), []);
        // No coins there: the first try had worked. Not so for what's kept, which stays when it's
        // finished: that was refunded.
        store_failed(again[0].0, StoreError::NotFound { id: "coins".into() });
        store_failed(again[1].0, pro.clone());
        finish(&coins[0], answer(&finished));
        assert_eq!((take(&finished), phone.asked()), (vec![Ok(())], vec![]));
        finish(&coins[1], answer(&finished));
        store_failed(phone.one().0, pro.clone());
        assert_eq!(take(&finished), [Err(pro)]);

        // Refunded before the first try.
        store_purchased(None, vec![bought("coins", "2")]);
        finish(&take(&handled)[0], answer(&finished));
        store_failed(phone.one().0, StoreError::NotFound { id: "coins".into() });
        finish(&StorePurchase { kind: StoreProductKind::Consumable, ..bought("coins", "2") }, answer(&finished));
        store_failed(phone.one().0, StoreError::NotFound { id: "coins".into() });
        let gone = Err(StoreError::NotFound { id: "coins".into() });
        assert_eq!(take(&finished), [gone.clone(), gone]);
    }

    /// The app's own second try, while this crate's is under way: one question to the store.
    #[test]
    fn finishing_twice_at_once_asks_once_and_answers_both() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let (phone, handled) = open();
        let finished = Seen::default();
        store_purchased(None, vec![bought("coins", "1")]);
        let coins = take(&handled).remove(0);
        finish(&coins, answer(&finished));
        store_failed(phone.one().0, StoreError::Network { message: "offline".into() });
        assert!(matches!(&take(&finished)[..], [Err(StoreError::Network { .. })]));

        store_purchased(None, vec![bought("coins", "1")]);
        finish(&coins, answer(&finished));
        finish(&coins, answer(&finished));
        let (id, _) = phone.one();
        // The first try had worked after all.
        store_failed(id, StoreError::NotFound { id: "coins".into() });
        store_failed(id, StoreError::Network { message: "late".into() });
        assert_eq!(take(&finished), [Ok(()), Ok(())]);
        store_purchased(None, vec![bought("coins", "1")]);
        assert_eq!((phone.asked(), take(&handled)), (vec![], vec![]), "for good");
    }

    #[test]
    fn a_new_list_while_the_sheet_is_up_loses_nothing() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let (phone, handled) = open();
        let seen = Seen::default();
        purchase("coins", answer(&seen));
        let (id, _) = phone.one();
        start(vec![StoreProductQuery::non_consumable("pro")], |_| panic!("the sheet's, not the handler's"));
        assert_eq!(phone.one().1, Asked::Watch(1));
        store_purchased(Some(id), vec![bought("coins", "1")]);
        let coins = take(&seen).remove(0).unwrap();
        assert_eq!(coins.kind, StoreProductKind::Consumable);
        finish(&coins, |_| {});
        assert_eq!(phone.one().1, Asked::Finish(coins));
        purchase("pro", answer(&seen));
        assert_eq!((phone.asked().len(), take(&handled).len()), (1, 0), "not busy");
    }

    #[test]
    fn one_sheet_at_a_time_and_only_what_the_app_sells() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let (phone, _) = open();
        let seen = Seen::default();
        purchase("sword", answer(&seen));
        assert_eq!(take(&seen), [Err(StoreError::NotFound { id: "sword".into() })]);
        purchase("coins", answer(&seen));
        purchase("pro", answer(&seen));
        assert_eq!(take(&seen), [Err(StoreError::Busy)]);
        store_failed(phone.one().0, StoreError::Pending);
        purchase("pro", answer(&seen));
        assert_eq!(take(&seen), [Err(StoreError::Pending)]);
        assert_eq!(phone.one().1, Asked::Purchase(StoreProductQuery::non_consumable("pro")));
    }

    #[test]
    fn products_and_what_they_own() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let (phone, _) = open();
        let product = |id: &str| StoreProduct {
            id: id.into(),
            kind: StoreProductKind::NonConsumable,
            title: id.into(),
            description: String::new(),
            price: "€0.99".into(),
            price_micros: 990_000,
            currency: "EUR".into(),
            period: None,
        };
        let listed = Seen::default();
        products(answer(&listed));
        let (id, asked) = phone.one();
        assert_eq!(asked, Asked::Products(sold()));
        store_products(id, vec![product("club"), product("coins")]);
        let listed: Vec<_> = take(&listed).remove(0).unwrap().into_iter().map(|p| (p.id, p.kind)).collect();
        assert_eq!(listed, [("coins".to_owned(), StoreProductKind::Consumable), ("club".to_owned(), StoreProductKind::Subscription)], "the app's order and kinds");

        let owned = Seen::default();
        for (ask, sync) in [(true, true), (false, false)] {
            if ask { restore(answer(&owned)) } else { entitlements(answer(&owned)) }
            let (id, asked) = phone.one();
            assert_eq!(asked, Asked::Owned(sync));
            store_owned(id, vec![bought("coins", "1"), bought("pro", "7"), bought("gone", "8")]);
            let owned: Vec<_> = take(&owned).remove(0).unwrap().into_iter().map(|p| p.product_id).collect();
            assert_eq!(owned, ["pro"], "coins are used up, and gone isn't the app's");
        }
    }

    #[test]
    fn no_platform_no_start_and_a_platform_that_comes_after_start() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        reset();
        let seen = Seen::default();
        purchase("coins", answer(&seen));
        assert_eq!(take(&seen), [Err(StoreError::Unavailable)]);
        let phone = Arc::new(Phone::default());
        install_store_platform(phone.clone());
        purchase("coins", answer(&seen));
        assert!(matches!(&take(&seen)[..], [Err(StoreError::Failed { .. })]));
        assert_eq!(phone.asked(), []);

        reset();
        start(sold(), |_| {});
        install_store_platform(phone.clone());
        assert_eq!(phone.one().1, Asked::Watch(3));
    }
}
