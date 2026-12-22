import UIKit
import UserNotifications

/// ferrotwin-notifications on iOS. The notification center keeps scheduled alerts itself, across
/// restarts, so there's nothing to persist or re-arm. There's no ongoing notification without
/// Live Activities: show_ongoing returns false.
enum TwinNotifications {
    private static let adapter = Adapter()

    // ferrotwin-push's, set in its install, for the notifications the app's server sent: this has
    // the notification center's one delegate. Both on the main thread.
    /// One came with the app in front (it shows, as the app's own do).
    nonisolated(unsafe) static var remotePresented: ((UNNotification) -> Void)?
    /// The user tapped one. Without it, the tap is a legacy one (on_legacy_opened).
    nonisolated(unsafe) static var remoteOpened: ((UNNotificationResponse) -> Void)?

    static func install() {
        UNUserNotificationCenter.current().delegate = adapter
        adapter.refresh()
        // The user may change it in Settings while the app is in the background.
        NotificationCenter.default.addObserver(forName: UIApplication.didBecomeActiveNotification, object: nil, queue: .main) { _ in
            adapter.refresh()
        }
        installNotificationsPlatform(platform: adapter)
    }

    private final class Adapter: NSObject, NotificationsPlatform, UNUserNotificationCenterDelegate, @unchecked Sendable {
        private let center = UNUserNotificationCenter.current()
        /// The center's last answer: enabled() is synchronous and the center isn't.
        private var authorized = false
        /// What's been scheduled since the last cancelAll: its removal, which runs once the center
        /// has listed what's pending, leaves these alone.
        private var scheduled = Set<String>()
        /// Alerts not yet given to the center. One added before the user has answered the
        /// permission prompt is dropped ("notifications are not allowed"), where Android posts it
        /// once allowed, so each waits here until there's an answer.
        private var waiting: [UInt32: Alert] = [:]
        private let lock = NSLock()

        func refresh() {
            center.getNotificationSettings { settings in
                let allowed = [.authorized, .provisional, .ephemeral].contains(settings.authorizationStatus)
                DispatchQueue.main.async { self.authorized = allowed }
                self.settle(settings.authorizationStatus)
            }
        }

        /// Gives the waiting alerts to the center once the user has allowed alerts; drops them if
        /// not (as the center would); keeps them while there's no answer.
        private func settle(_ status: UNAuthorizationStatus) {
            guard status != .notDetermined else { return }
            lock.lock()
            let alerts = waiting.values
            waiting.removeAll()
            lock.unlock()
            if status != .denied { alerts.forEach(add) }
        }

        func enabled() -> Bool {
            authorized
        }

        /// iOS has no exact-alarm setting.
        func exactAlarms() -> Bool? {
            nil
        }

        func openExactAlarmSettings() -> Bool {
            false
        }

        func requestPermission() {
            center.requestAuthorization(options: [.alert, .sound, .badge]) { granted, _ in
                self.refresh()
                DispatchQueue.main.async {
                    self.authorized = granted
                    notificationsPermissionAnswered(granted: granted)
                }
            }
        }

        /// iOS has no channels: sound and banners are per notification and per the user's settings.
        func createChannel(channel _: Channel) {}

        func schedule(alert: Alert) {
            lock.lock()
            scheduled.insert(Self.identifier(alert.id))
            waiting[alert.id] = alert
            lock.unlock()
            center.getNotificationSettings { self.settle($0.authorizationStatus) }
        }

        /// The request, its delay counted from now: an alert that waited for the answer may be due.
        private func add(_ alert: Alert) {
            let content = UNMutableNotificationContent()
            content.title = alert.title
            content.body = alert.body
            content.sound = .default
            content.userInfo = [Self.idKey: NSNumber(value: alert.id)]
            // Breaks through Focus; needs the time-sensitive entitlement, which the CLI adds.
            if alert.timeSensitive { content.interruptionLevel = .timeSensitive }
            let seconds = max(1, Double(alert.atMs) / 1000 - Date().timeIntervalSince1970)
            let trigger = UNTimeIntervalNotificationTrigger(timeInterval: seconds, repeats: false)
            center.add(UNNotificationRequest(identifier: Self.identifier(alert.id), content: content, trigger: trigger))
        }

        func cancel(id: UInt32) {
            lock.lock()
            waiting[id] = nil
            lock.unlock()
            center.removePendingNotificationRequests(withIdentifiers: [Self.identifier(id)])
            center.removeDeliveredNotifications(withIdentifiers: [Self.identifier(id)])
        }

        func cancelAll() {
            lock.lock()
            scheduled.removeAll()
            waiting.removeAll()
            lock.unlock()
            center.getPendingNotificationRequests { requests in
                self.lock.lock()
                let since = self.scheduled
                self.lock.unlock()
                let ours = requests.map(\.identifier).filter { $0.hasPrefix(Self.prefix) && !since.contains($0) }
                self.center.removePendingNotificationRequests(withIdentifiers: ours)
            }
            center.getDeliveredNotifications { delivered in
                let ours = delivered.map(\.request.identifier).filter { $0.hasPrefix(Self.prefix) }
                self.center.removeDeliveredNotifications(withIdentifiers: ours)
            }
        }

        func showOngoing(ongoing _: Ongoing) -> Bool {
            false
        }

        func hideOngoing() {}

        /// The app's page in Settings › Notifications (iOS 16 and up).
        func openSettings() -> Bool {
            guard let page = URL(string: UIApplication.openNotificationSettingsURLString) else { return false }
            DispatchQueue.main.async { UIApplication.shared.open(page) }
            return true
        }

        func cancelLegacy(ids: LegacyIds) {
            center.removePendingNotificationRequests(withIdentifiers: ids.ios)
            center.removeDeliveredNotifications(withIdentifiers: ids.ios)
        }

        /// iOS has no channels.
        func deleteChannel(id _: String) {}

        /// iOS knows which notification was tapped: Rust keeps the named keys of each one's userInfo.
        func watchExtras(names _: [String]) {}

        // The completion handlers, not the `async` forms: this class isn't on the main actor, so
        // an `async` one returns on another thread, and UIKit finishes a tapped notification's
        // response there: "Call must be made on main thread", and the app is gone. The center
        // calls these on the main thread.

        /// Shown while the app is open too, as on Android.
        func userNotificationCenter(_: UNUserNotificationCenter, willPresent notification: UNNotification,
                                    withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void) {
            if notification.request.trigger is UNPushNotificationTrigger, let presented = TwinNotifications.remotePresented {
                MainActor.assumeIsolated { TwinStart.afterStart { presented(notification) } }
            }
            completionHandler([.banner, .list, .sound])
        }

        func userNotificationCenter(_: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
                                    withCompletionHandler completionHandler: @escaping () -> Void) {
            let request = response.notification.request
            if let id = request.content.userInfo[Self.idKey] as? NSNumber {
                // After the app's start, which registers what a tap opens.
                let id = id.uint32Value
                MainActor.assumeIsolated { TwinStart.afterStart { notificationOpened(id: id) } }
            } else if request.trigger is UNPushNotificationTrigger, let opened = TwinNotifications.remoteOpened {
                MainActor.assumeIsolated { TwinStart.afterStart { opened(response) } }
            } else {
                // One ferrotwin didn't post: an earlier version of the app's (on_legacy_opened).
                var extras: [String: String] = [:]
                for case let (key as String, value) in request.content.userInfo {
                    extras[key] = Self.text(value)
                }
                let tap = LegacyTap(identifier: request.identifier, extras: extras)
                MainActor.assumeIsolated { TwinStart.afterStart { notificationLegacyOpened(tap: tap) } }
            }
            completionHandler()
        }

        /// A userInfo value as Android writes an extra: `true`, `42`, the string itself.
        private static func text(_ value: Any) -> String {
            if let number = value as? NSNumber {
                if CFGetTypeID(number) == CFBooleanGetTypeID() { return number.boolValue ? "true" : "false" }
                return number.stringValue
            }
            return "\(value)"
        }

        // Stored on devices (or held by the OS) since before the rename to ferrotwin: keep the old name.
        private static let prefix = "twinui.alert."
        private static let idKey = "twinui.alert"

        private static func identifier(_ id: UInt32) -> String {
            "\(prefix)\(id)"
        }
    }
}
