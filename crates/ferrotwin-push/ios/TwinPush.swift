// ferrotwin-push on iOS: Apple's push service. The token, its failure and background pushes come to
// the application's delegate (TwinApplicationDelegate); a push shown in front and a tapped one come
// to the notification center's, which is TwinNotifications', through its remotePresented and
// remoteOpened. With the `ios-fcm` feature the token is Firebase's (TwinPushFirebase.swift).

import UIKit
import UserNotifications

enum TwinPush {
    @MainActor static let delegate = Delegate()
    private static let adapter = Adapter()

    static func install() {
        installPushPlatform(platform: adapter)
        TwinNotifications.remotePresented = { notification in
            // With content-available too, the application's delegate gets it as well: not twice.
            guard !contentAvailable(notification.request.content.userInfo) else { return }
            pushReceived(message: message(notification.request.content.userInfo), wakeId: adapter.wake(nil))
        }
        TwinNotifications.remoteOpened = { response in
            pushOpened(message: message(response.notification.request.content.userInfo))
        }
        // The app registered at an earlier launch: again now, as Apple asks at every launch.
        if UserDefaults.standard.bool(forKey: Adapter.wanted) { adapter.registerDevice() }
    }

    @MainActor
    final class Delegate: TwinApplicationDelegate {
        func didRegisterForRemoteNotifications(deviceToken: Data) {
            #if FERROTWIN_PUSH_IOS_FCM
            // Unregistered since: Firebase shouldn't hear of it.
            guard UserDefaults.standard.bool(forKey: Adapter.wanted) else { return }
            TwinPushFirebase.shared.register(deviceToken: deviceToken, sandbox: TwinPush.sandbox())
            #else
            let token = deviceToken.map { String(format: "%02x", $0) }.joined()
            pushRegistered(token: PushToken(service: .apns, token: token, sandbox: TwinPush.sandbox()))
            #endif
        }

        func didFailToRegisterForRemoteNotifications(error: Error) {
            let error = error as NSError
            // 3000: no valid aps-environment entitlement. 3010: a simulator that can't.
            switch (error.domain, error.code) {
            case (NSCocoaErrorDomain, 3000): pushFailed(error: .notConfigured(message: error.localizedDescription))
            case (NSCocoaErrorDomain, 3010): pushFailed(error: .unavailable)
            default: pushFailed(error: .failed(message: error.localizedDescription))
            }
        }

        func didReceiveRemoteNotification(_ userInfo: [AnyHashable: Any], completion: @escaping (UIBackgroundFetchResult) -> Void) -> Bool {
            // iOS's time runs from now; Rust hears after the app's start, which says who listens.
            let id = TwinPush.adapter.wake(completion)
            TwinStart.afterStart { pushReceived(message: TwinPush.message(userInfo), wakeId: id) }
            return true
        }
    }

    private final class Adapter: PushPlatform, @unchecked Sendable {
        /// The app has registered, and not unregistered since.
        static let wanted = "dev.ferrotwin.push.registered"
        /// iOS ends an app that hasn't answered in about 30 seconds.
        private static let waitS = 25.0

        private let lock = NSLock()
        private var wakes: [UInt64: (UIBackgroundFetchResult) -> Void] = [:]
        private var nextWake: UInt64 = 1

        func registerDevice() {
            UserDefaults.standard.set(true, forKey: Self.wanted)
            DispatchQueue.main.async { UIApplication.shared.registerForRemoteNotifications() }
        }

        func unregisterDevice() {
            #if FERROTWIN_PUSH_IOS_FCM
            let was = UserDefaults.standard.bool(forKey: Self.wanted)
            #endif
            UserDefaults.standard.set(false, forKey: Self.wanted)
            DispatchQueue.main.async {
                UIApplication.shared.unregisterForRemoteNotifications()
                #if FERROTWIN_PUSH_IOS_FCM
                if was { TwinPushFirebase.shared.unregister() }
                #endif
            }
        }

        /// The id a message goes to Rust with; `completion` hears when it's done, or when the time is up.
        func wake(_ completion: ((UIBackgroundFetchResult) -> Void)?) -> UInt64 {
            lock.lock()
            let id = nextWake
            nextWake += 1
            wakes[id] = completion
            lock.unlock()
            if completion != nil {
                DispatchQueue.main.asyncAfter(deadline: .now() + Self.waitS) { self.finished(wakeId: id, newData: false) }
            }
            return id
        }

        func finished(wakeId: UInt64, newData: Bool) {
            lock.lock()
            let completion = wakes.removeValue(forKey: wakeId)
            lock.unlock()
            guard let completion else { return }
            DispatchQueue.main.async { completion(newData ? .newData : .noData) }
        }
    }

    private static func contentAvailable(_ userInfo: [AnyHashable: Any]) -> Bool {
        ((userInfo["aps"] as? [String: Any])?["content-available"] as? NSNumber)?.intValue == 1
    }

    /// The payload as Rust has it: `aps`' alert, and the app's own keys as text.
    private static func message(_ userInfo: [AnyHashable: Any]) -> PushMessage {
        var data: [String: String] = [:]
        for case let (key as String, value) in userInfo where key != "aps" && !firebases(key) {
            data[key] = text(value)
        }
        let alert = (userInfo["aps"] as? [String: Any])?["alert"]
        let parts = alert as? [String: Any]
        return PushMessage(id: id(userInfo), data: data, title: parts?["title"] as? String, body: parts?["body"] as? String ?? alert as? String)
    }

    #if FERROTWIN_PUSH_IOS_FCM
    private static func id(_ userInfo: [AnyHashable: Any]) -> String? { userInfo["gcm.message_id"] as? String }

    /// Firebase's own keys, which a message's `data` can't have: Android's leaves them out as well.
    private static func firebases(_ key: String) -> Bool {
        key.hasPrefix("google.") || key.hasPrefix("gcm.") || ["from", "message_type", "collapse_key", "fcm_options"].contains(key)
    }
    #else
    private static func id(_: [AnyHashable: Any]) -> String? { nil }
    private static func firebases(_: String) -> Bool { false }
    #endif

    /// Text as it is, anything else as JSON (`42`, `true`, `{"a":1}`).
    private static func text(_ value: Any) -> String {
        if let text = value as? String { return text }
        guard JSONSerialization.isValidJSONObject([value]),
              let json = try? JSONSerialization.data(withJSONObject: value, options: [.fragmentsAllowed, .sortedKeys]) else { return "\(value)" }
        return String(decoding: json, as: UTF8.self)
    }

    /// Whether this build registers with APNs' sandbox: its provisioning profile says, whose value
    /// the signature has. The App Store takes the profile out, and its builds are production's.
    private static func sandbox() -> Bool {
        #if targetEnvironment(simulator)
        return true
        #else
        guard let url = Bundle.main.url(forResource: "embedded", withExtension: "mobileprovision"),
              let profile = try? Data(contentsOf: url),
              // A signed container around a property list.
              let start = profile.range(of: Data("<?xml".utf8)),
              let end = profile.range(of: Data("</plist>".utf8), in: start.lowerBound..<profile.endIndex),
              let plist = try? PropertyListSerialization.propertyList(from: profile[start.lowerBound..<end.upperBound], format: nil),
              let entitlements = (plist as? [String: Any])?["Entitlements"] as? [String: Any]
        else { return false }
        return entitlements["aps-environment"] as? String == "development"
        #endif
    }
}
