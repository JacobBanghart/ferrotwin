# ferrotwin-store

Sell digital goods through the phone's own store: things used up (coins), things kept (an unlocked
feature) and subscriptions. iOS: StoreKit 2. Android: Google Play Billing. The store shows its own
sheet and takes the money; the app learns what was bought.

**The App Store side runs against Xcode's StoreKit Testing. Nothing has been bought from Google Play
yet**: that needs an app in a Play Console testing track.

## Setting it up

```toml
# Cargo.toml
ferrotwin-store = "=0.6.1"
```

Nothing goes in ferrotwin.toml, and nobody is asked for a permission. The products are set up in the
stores, **with the same IDs in both**:

- **App Store Connect:** the app › In-App Purchases, or Subscriptions. The Paid Applications
  agreement has to be signed (Business), or the store answers with no products.
- **Play Console:** the app › Monetize › One-time products, or Subscriptions, with a merchant
  account. Google answers only for an app that has been uploaded to a track with this library in it.

## The API

```rust
use ferrotwin_store::{StoreError, StoreProductQuery, StorePurchase};

// ferrotwin.toml's `start`, before any screen.
pub fn start() {
    ferrotwin_store::start(
        vec![
            StoreProductQuery::consumable("coins"),
            StoreProductQuery::non_consumable("pro"),
            StoreProductQuery::subscription("club"),
        ],
        deliver,
    );
}

// The shop's button.
ferrotwin_store::purchase("coins", |result| match result {
    Ok(purchase) => deliver(purchase),
    Err(StoreError::Cancelled) => {}                    // they changed their mind
    Err(StoreError::Pending) => say("Waiting for the payment"),
    Err(e) => say(&e.to_string()),
});

fn deliver(purchase: StorePurchase) {
    my_server::grant(&purchase, move |granted| {        // checks purchase.proof with the store
        if granted {
            ferrotwin_store::finish(&purchase, |_| {});
        }
    });
}
```

| | |
|---|---|
| `start(products, on_purchase)` | what the app sells, and what to do with a purchase that came to no button |
| `products(answer)` | those products with the store's titles and prices, in that order; one the store doesn't have is missing, and logged |
| `purchase(id, answer)` | the store's sheet; `answer` gets the purchase, or why there's none |
| `finish(purchase, answer)` | it's delivered: the store lets go of it, and a consumable can be bought again |
| `entitlements(answer)` | what they own now: non-consumables and running subscriptions |
| `restore(answer)` | the same, for a "Restore purchases" button: iOS asks Apple first |

Everything is answered on the UI thread, outside any action, never before the call returns. One
purchase at a time: a second is `Busy`.

**Show `StoreProduct::price`**, never a price of your own: it's what they'll pay, in their currency.
`price_micros` and `currency` are for sums, `period` (`"P1M"`) for a subscription.

**Keep a product in `start`'s list for as long as anyone may own it**, also when it's no longer for
sale. A purchase of anything else is left alone and logged. A list from your server is a second call
to `start`, which replaces the first.

## A purchase isn't over until `finish`

`purchase`'s answer says that it's paid. Between that and your server's yes the app can be killed, or
the network can go. So the store keeps a purchase until `finish`, and hands it to `start`'s
`on_purchase` again at every launch. Deliver there exactly as you do from the button.

- **Google refunds a purchase that isn't finished within three days.**
- `on_purchase` gets a purchase once in a launch, however often the store repeats it. When your server
  was unreachable, keep the `StorePurchase` and try again, or wait for the next launch.
- **Grant each purchase once**, by its `transaction_id` (or `proof`, if that's empty), on your server or
  in the app: a purchase can be handed over in more than one launch.
- Deliver first, then `finish`: killed between the two, the app gets the purchase again and sees that
  it has it. The other way round, they paid and have nothing.
- `finish` that answers an error can be called again. If it isn't, ferrotwin-store tries again itself when
  the store next mentions the purchase, and doesn't hand it to the app a second time in that launch.
  Finishing twice is fine.

**Every purchase the app gets is paid for.** One that waits for a parent (Ask to Buy) or for cash in a
shop answers `StoreError::Pending`, and comes to `on_purchase` when it's paid: days later, or never.

`on_purchase` also hears of purchases made outside the app (an offer code), and on iOS of a
subscription's renewals, each a transaction to finish.

## What your server checks

A modified app can claim any purchase, so goods that matter are granted by a server:

1. The app sends `purchase.product_id` and `purchase.proof`.
2. **iOS:** `proof` is the transaction as Apple signed it (a JWS). Verify its signature with
   [Apple's App Store Server Library](https://developer.apple.com/documentation/appstoreserverapi/simplifying-your-implementation-by-using-the-app-store-server-library),
   or ask the App Store Server API. **Android:** `proof` is the purchase token. Ask the Google Play
   Developer API (`purchases.products.get`, or `purchases.subscriptionsv2.get`).
3. The server grants the goods, and the app calls `finish`.
4. Renewals, refunds and cancellations reach your server through
   [App Store Server Notifications](https://developer.apple.com/documentation/appstoreservernotifications) and Play's
   [real-time developer notifications](https://developer.android.com/google/play/billing/getting-ready#configure-rtdn), not through the app.

**Without a server**, deliver and `finish` on the phone. On iOS, StoreKit has checked Apple's
signature by then (`Unverified` if it's wrong). On Android the app has only Google Play's word on that
phone. A person who has changed their phone or the app gets around either.

For what's kept, ask `entitlements` at launch and when the app comes back: a refunded purchase or an
ended subscription is no longer in it. Two cautions on iOS, where the list is the phone's own copy:

- Right after a purchase go by the purchase itself: the list can be a moment behind it (seen on the
  iOS 26.5 simulator).
- **Don't lock someone out the first time the list comes back without what they had.** Developers
  [report](https://developer.apple.com/forums/thread/823454) that on iOS 26.4 it's empty for a few people
  who did pay. Remember what they owned, go on allowing it for some days, and offer `restore`, which asks
  the App Store itself. A server that has the proof can ask Apple, and needn't guess.

## How it ends

| `StoreError` | When | What the app can do |
|---|---|---|
| `Cancelled` | they closed the sheet | nothing |
| `Pending` | ordered, not paid; iOS: a cheaper subscription that starts when the one they have runs out | say so; `on_purchase` gets it when it's paid |
| `Denied` | iOS: Screen Time, or a phone a company manages | hide the shop |
| `Unavailable` | no Google Play or no account in it; no platform (a host test) | say so |
| `NotFound { id }` | not in `start`'s list, not set up in the store, or not sold in this country. From `finish`, Android: refunded, or finished on another phone | log it |
| `AlreadyOwned` | a consumable whose last purchase isn't finished; on Android, anything they own. One the app never tried to finish goes to `on_purchase` again | show what they own |
| `Unverified` | iOS: Apple's signature isn't right | deliver nothing |
| `Network { message }` | the store didn't answer | let them try again |
| `Busy` | a sheet is up | nothing |
| `Failed { message }` | anything else; `start` wasn't called | log it |

## What differs between platforms

- **Buying what's kept, and theirs.** iOS says so in its sheet and answers with the purchase they have.
  Android answers `AlreadyOwned`.
- **Offers.** iOS applies a subscription's introductory offer by itself. On Android the product is sold
  at its own price, or a subscription at its base plan's, without offers. With several base plans in one subscription, the first is used: make
  each period (monthly, yearly) a subscription of its own. `price` is the regular one on both.
- **`transaction_id`** is Google's order ID on Android, which some test purchases don't have (empty).
- **Google Play is asked again each time the app comes to the front**, which is how a pending purchase
  that was paid meanwhile gets there.

Apple's non-renewing subscriptions, changing from one subscription to another in Android, offer codes in the app and refunds from the app
aren't here. iOS changes between subscriptions of one group by itself.

## Store review

- Digital goods have to be sold through the store, with exceptions that depend on the country and
  change: [App Store Review Guidelines, 3.1](https://developer.apple.com/app-store/review/guidelines/#in-app-purchase),
  [Google Play's payments policy](https://support.google.com/googleplay/android-developer/answer/9858738).
- **An app that sells what's kept needs a "Restore purchases" button** on iOS: `restore`. Call it from
  the button only, as it can ask them to sign in.
- A subscription's price, period and terms are shown before it's bought, with links to the terms and the
  privacy policy.
- Google stops accepting updates with an old billing library, a major version each year. This crate has
  9.2.1, and `ferrotwin doctor` shows it.

**Privacy:** ferrotwin-store sends nothing anywhere: the stores have the payment. An app that sends
purchases to its server says so: "Purchases" on App Store Connect's privacy labels, "Purchase history"
in Play's Data safety form.

## Testing an app that uses it

Install a fake, and answer for the store:

```rust
#[derive(Default)]
struct Phone(Mutex<Vec<u64>>);

impl StorePlatform for Phone {
    fn watch(&self, _: Vec<StoreProductQuery>) {}
    fn products(&self, _: u64, _: Vec<StoreProductQuery>) {}
    fn purchase(&self, id: u64, _: StoreProductQuery) { self.0.lock().unwrap().push(id) }
    fn finish_purchase(&self, id: u64, _: StorePurchase) { ferrotwin_store::store_finished(id) }
    fn owned(&self, _: u64, _: bool) {}
}

let phone = Arc::new(Phone::default());
ferrotwin_store::install_store_platform(phone.clone());
my_app::start();
model.buy_coins();                                                       // the sheet is up
let id = phone.0.lock().unwrap()[0];
ferrotwin_store::store_purchased(Some(id), vec![coins]);                 // paid
ferrotwin::task::settle();                                               // the answer has run
```

`store_purchased(None, …)` is a purchase from an earlier launch, and `store_failed(id, error)` any
other end.

**iOS simulator:** a StoreKit configuration sells test products with no account and no charge.
Xcode › File › New › StoreKit Configuration File makes one, and ferrotwin.toml names it:

```toml
[store]
storekit-config = "store/Products.storekit"
```

`ferrotwin run ios` then has the simulator's App Store sell those. docs/using-ferrotwin.md ("StoreKit
Testing") has the rest, Ask to Buy included. **Use an iOS 26.2 simulator to test
unfinished purchases:** 26.5's store often forgets one, and doesn't hand it over at the next launch (tried
with plain StoreKit, without ferrotwin). examples/capabilities has a Shop screen, and its
`flows/shop.yaml` buys there.

**Android:** Google has no store to test against on the phone alone. Upload the app to an internal
testing track, set up the products, and add the tester's account under Setup › License testing: it
gets test cards that are never charged. Check on a phone: each kind of product bought and finished; a
purchase not finished handed over at the next launch (be quick: Google refunds a test purchase that
isn't finished in three minutes, not days); "Slow test card, approves after a few minutes"
(`Pending`, then `on_purchase`); `entitlements` after a reinstall.
