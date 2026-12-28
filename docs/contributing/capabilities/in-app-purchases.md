# In-app purchases: `ferrotwin-store`

**Built** as ferrotwin-store (#25); docs/reference/ferrotwin-store.md is what it does. Where it
differs from this spec: `start(products, on_purchase)` takes the app's products once, in place of
`on_purchase` alone and `products(queries)`: a purchase that comes back at launch, before anything was
queried, still has its kind, without which Google's can't be finished. `Pending` is an error and not a
purchase's state, so an app can't deliver what isn't paid; there's no `StorePurchaseState`.
`Failed` says when `start` wasn't called. Rust drops a purchase the app has had in this process, and
gives a new one to the sheet that's up for its product. The Android adapter also asks for unfinished
purchases each time the app comes to the front, as Google recommends. On Android the base plan is sold,
not the first offer, so that the price shown is the one paid.

**Size:** L. **Depends on:** G8 (StoreKit testing, built); a server of the app's own for verification (not ferrotwin's);
a StoreKit configuration in the generated scheme, and signing (`[ios]`); store accounts
for anything beyond the fake and Xcode's StoreKit testing. **Last in the suggested order:** the
most account setup and the least testable without it.

## Goal

The app sells digital goods through the platform's store, as both stores require: consumables
(coins), non-consumables (unlock a feature) and auto-renewable subscriptions. The user sees the
store's localised prices, buys with the store's own sheet, and gets back what they own after a
reinstall or on a new phone (restore). A purchase is never lost: one that completes while the app
isn't running, or is pending (Ask to Buy, a slow payment method), arrives later.

## Proposed Rust API

```rust
#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq)]
pub enum StoreProductKind { Consumable, NonConsumable, Subscription }

#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct StoreProductQuery { pub id: String, pub kind: StoreProductKind }

#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct StoreProduct {
    pub id: String,
    pub kind: StoreProductKind,
    pub title: String,
    pub description: String,
    /// Formatted by the store, in the user's currency: show this, never a price of your own.
    pub price: String,
    pub price_micros: i64,
    /// ISO 4217.
    pub currency: String,
    /// ISO 8601 ("P1M"), for subscriptions.
    pub period: Option<String>,
}

#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq)]
pub enum StorePurchaseState { Purchased, Pending }

#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct StorePurchase {
    pub product_id: String,
    pub state: StorePurchaseState,
    /// iOS: the transaction id. Android: the order id (empty for some test purchases).
    pub transaction_id: String,
    /// What the app's server verifies with the store. iOS: the transaction's signed JWS
    /// (Transaction.jwsRepresentation). Android: the purchase token.
    pub proof: String,
    pub purchased_at_ms: i64,
    pub quantity: u32,
}

#[derive(uniffi::Enum, Clone, Debug, PartialEq)]
pub enum StoreError {
    Cancelled,
    /// Purchases turned off (parental controls, Screen Time, a managed phone).
    Denied,
    /// No store here: no Play Store or account, the billing service unreachable, no platform installed.
    Unavailable,
    NotFound { id: String },
    AlreadyOwned,
    /// iOS: the transaction's signature didn't verify on the phone (VerificationResult.unverified).
    Unverified,
    Network { message: String },
    Busy,
    Failed { message: String },
}

pub fn products(queries: Vec<StoreProductQuery>, answer: impl FnOnce(Result<Vec<StoreProduct>, StoreError>) + Send + 'static);
/// The store's purchase sheet. Purchased or Pending; deliver nothing yet: verify, then finish.
pub fn purchase(product_id: &str, answer: impl FnOnce(Result<StorePurchase, StoreError>) + Send + 'static);
/// Purchases that arrive outside `purchase`'s answer: a Pending one completing, a purchase made
/// outside the app (an offer code, Ask to Buy approved), a renewal, and every unfinished purchase
/// at each launch until it's finished. Set in ferrotwin.toml's `start`. Runs on the UI thread.
pub fn on_purchase(handler: impl Fn(StorePurchase) + Send + Sync + 'static);
/// After the app's server verified it and the app delivered: iOS finishes the transaction;
/// Android consumes a consumable or acknowledges anything else. Unfinished Android purchases are
/// refunded after three days.
pub fn finish(purchase: &StorePurchase, answer: impl FnOnce(Result<(), StoreError>) + Send + 'static);
/// What the user owns now (non-consumables and active subscriptions), from the store's cache.
pub fn entitlements(answer: impl FnOnce(Result<Vec<StorePurchase>, StoreError>) + Send + 'static);
/// "Restore purchases": iOS syncs with the App Store first (it may ask the user to sign in);
/// Android is the same as entitlements.
pub fn restore(answer: impl FnOnce(Result<Vec<StorePurchase>, StoreError>) + Send + 'static);

#[uniffi::export(with_foreign)]
pub trait StorePlatform: Send + Sync {
    fn products(&self, id: u64, queries: Vec<StoreProductQuery>);
    fn purchase(&self, id: u64, product_id: String);
    fn finish(&self, id: u64, purchase: StorePurchase, kind: StoreProductKind);
    fn entitlements(&self, id: u64, sync_first: bool);
}
// Answers: store_products(id, …), store_purchased(id, …), store_finished(id, …),
// store_entitlements(id, …), store_failed(id, error); event: store_purchase_update(purchase).
```

Rust remembers each queried product's kind, so `finish` knows whether to consume or acknowledge,
and `purchase` of a product never queried answers `NotFound`: Android needs its `ProductDetails`
to buy. Subscription offers and base plans (Android) and introductory offers (iOS) are left for
later: the first offer is used and the reference page says so.

### Server verification (the app's job, documented on the reference page)

1. The app sends `proof` to its server.
2. iOS: the server verifies the JWS's signature chain (Apple's App Store Server Library does
   it), or asks the App Store Server API (Get Transaction Info). Android: the server calls the
   Google Play Developer API (`purchases.products.get`, `purchases.subscriptionsv2.get`) with the
   token.
3. The server grants the goods, then the app calls `finish`.
4. Renewals, refunds and revocations reach the server through App Store Server Notifications V2
   and Play's Real-time developer notifications, not through the app.

An app without a server can trust StoreKit 2's on-device verification (`Unverified` is checked)
and Play's signed purchase, and the reference page shows that path. It's weaker, and the page
says so.

## Platform implementations

**iOS: StoreKit 2** (StoreKit framework, `ios-frameworks = ["StoreKit"]`)
- `Product.products(for:)`; `product.purchase()` → `.success(VerificationResult)` (`.verified(t)`
  → `Purchased`, `.unverified` → `Unverified`), `.userCancelled`, `.pending`. On iOS 17+ check
  `purchase(confirmIn:)` with the window scene, which may be preferred for presentation.
- `Transaction.updates`: a `Task` started in `install`, as Apple requires (else purchases
  completing outside the app are missed). Each verified transaction → `store_purchase_update`.
- `transaction.finish()`; `Transaction.currentEntitlements`; `AppStore.sync()` for restore.
- `AppStore.canMakePayments == false` → `Denied`.
- These are Swift concurrency APIs. Each call runs in a `Task`, maps its result and calls back
  into Rust; nothing here needs the main thread except the purchase sheet, which StoreKit
  presents itself.
- `Transaction.jwsRepresentation` is the proof.
- No entitlement as far as we know (In-App Purchase is on for App IDs by default); the products
  are set up in App Store Connect.

**Android: Google Play Billing Library** (`com.android.billingclient:billing`, pinned; Play
requires apps to move to a recent major version on a yearly schedule, so check the current one
and its deadline)
- One `BillingClient` from `install`: `BillingClient.newBuilder(app).setListener(purchasesUpdated)
  .enablePendingPurchases(PendingPurchasesParams.newBuilder().enableOneTimeProducts().build())`,
  plus automatic reconnection where the version has it. Connect lazily, and again on
  `onBillingServiceDisconnected`.
- `queryProductDetailsAsync` (`ProductType.INAPP` or `SUBS` by kind) → `StoreProduct`, keeping the
  `ProductDetails` for purchase.
- `launchBillingFlow(activity, BillingFlowParams)` from `TwinRuntime.activity` on the main thread.
  For a subscription, the first offer's `offerToken`. The result comes to `PurchasesUpdatedListener`:
  `OK` with purchases → `Purchased`/`Pending` (`Purchase.purchaseState`); `USER_CANCELED` →
  `Cancelled`; `ITEM_ALREADY_OWNED` → `AlreadyOwned`; `BILLING_UNAVAILABLE`,
  `SERVICE_UNAVAILABLE` → `Unavailable`.
- Purchases that arrive at the listener with no `purchase` waiting (a pending one completing) →
  `store_purchase_update`. At each launch `queryPurchasesAsync` (both types), and every
  unacknowledged one → `store_purchase_update`, so nothing is lost across process death.
- `finish`: `consumeAsync` for a consumable, `acknowledgePurchase` otherwise (if not acknowledged).
- `entitlements` / `restore`: `queryPurchasesAsync` for INAPP and SUBS, purchased ones only.

## Permissions, manifest, entitlements, store review

- Android: `com.android.vending.BILLING`, from the library's manifest. Nothing else.
- iOS: nothing in the app; products in App Store Connect; the Paid Applications agreement signed.
- **Both stores**: digital goods and features must use the store's billing (App Store 3.1.1; Play's
  Payments policy), with exceptions that vary by region and change. The reference page links the
  current text and doesn't summarise it.
- **App Store 3.1.1**: non-consumables need a restore mechanism. The example has a "Restore
  purchases" button, and the reference page says an app must too.
- **Subscriptions (App Store 3.1.2)**: price, period and terms shown before purchase, with links to
  terms and privacy.
- **Play**: acknowledge within three days or the purchase is refunded. That's `finish`.

## Threading and lifecycle

- Every call posts to the platform's threads and answers through `on_main`. `purchase` needs the
  activity (Android) and presents over the app (both).
- One purchase at a time (`Busy`); queries may overlap (answers keyed by id).
- **Process death in the middle of a purchase**: `purchase`'s answer is lost, but the purchase
  isn't. It comes back through `on_purchase` at the next launch (iOS: unfinished transactions
  through `Transaction.updates`; Android: `queryPurchasesAsync`). That's why `on_purchase` is set
  in `start` and why delivery happens on `finish`, not on `purchase`'s answer alone.
- Backgrounding during the sheet: both stores handle it; the answer comes when it's done.

## What differs between platforms, and how the API shows it

| | iOS | Android | API |
|---|---|---|---|
| Querying | by id | by id and type | `StoreProductQuery.kind` |
| Proof | signed JWS | purchase token | `proof`, documented per platform |
| Finishing | `finish()` for all | consume or acknowledge, 3-day limit | one `finish`; kind remembered |
| Restore | `AppStore.sync()` (may prompt) | a query | `restore` |
| Offers | introductory, promotional | base plans, offers | first offer only (v1) |

## Test plan

- **Unit tests** (fake `StorePlatform`): `purchase` of an unqueried id → `NotFound`; `finish` sends
  the queried kind; `on_purchase` receives updates (and waits for a handler at start); one purchase
  at a time; answers on the UI thread; an app-level test of "deliver only after finish succeeded".
- **Example screen**: products with prices, Buy buttons, "Restore purchases", the owned list, and a
  status line (`id: store-status`). The example's Rust plays the server: it finishes after the
  answer, and the reference page says a real app verifies first.
- **iOS without an account: StoreKit Testing.** A `.storekit` configuration file in the example
  (products, prices, a subscription with a short renewal period), set as the scheme's StoreKit
  configuration: ferrotwin.toml `[store] storekit-config = "store/Products.storekit"` (G8, done) sets it
  on the generated scheme's run action.
  The simulator then buys, renews, refunds and tests Ask to Buy with no App Store Connect. A
  Maestro flow runs it (unverified: Maestro launches with `simctl`, not the scheme, and the
  StoreKit configuration is the scheme's; check this on a Mac before relying on it): Buy → the
  StoreKit sheet → Confirm (or Subscribe) → `store-status` shows Purchased → owned list; Restore →
  the same list.
- **Android needs Play**: the app uploaded to an internal testing track, products created in Play
  Console, the tester's account added as a license tester (test cards that never charge). There's
  no local store. CI relies on the fake, and the flow runs manually against the track. The
  reference page has the checklist.
- **Process death**: on iOS with StoreKit Testing, buy, kill the app before `finish` (the example
  has a "don't finish" toggle), relaunch, and assert `on_purchase` delivered it.

## Acceptance criteria

- [x] Products, purchase (consumable, non-consumable, subscription), finish and restore work in
      Xcode's StoreKit Testing on the simulator, with a Maestro flow.
- [ ] The same on Android against an internal testing track (manual; listed in the PR).
- [ ] An unfinished purchase comes back through `on_purchase` after a relaunch, on both. (iOS: yes,
      in the flow. Android: needs Play.)
- [ ] Pending purchases: iOS's Ask to Buy in StoreKit Testing → `Pending`, then an update when
      approved.
- [ ] `Denied`, `Cancelled`, `AlreadyOwned` reached and shown.
- [x] The reference page covers server verification, store policies (linked), and the test setup
      for both stores.
- [x] Unit tests, example, flow, CHANGELOG per the definition of done.
