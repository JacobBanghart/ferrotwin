// ferrotwin-push on iOS with the crate's `ios-fcm` feature: Apple's device token goes to Firebase
// Cloud Messaging, and the app's token is the Firebase installation ID, as on Android. Messages come
// through Apple's push service either way, to TwinPush.

#if FERROTWIN_PUSH_IOS_FCM
import FirebaseCore
import FirebaseInstallations
import FirebaseMessaging
import Foundation

@MainActor
final class TwinPushFirebase: NSObject {
    static let shared = TwinPushFirebase()

    /// Registering and unregistering, one after the other as the app asked: Firebase runs both at
    /// once, and an unregister still on its way would undo the register after it.
    private var last: Task<Void, Never>?
    /// Which was the last: what an earlier one comes to is no news.
    private var asked = 0
    /// The last register that has its answer.
    private var answered = 0
    /// The last was a register, and it's done.
    private var registered = false
    /// The installation ID that's registered, forgotten with the app.
    private static let known = "dev.ferrotwin.push.firebase"
    /// Firebase tries again for a quarter of an hour without a network, and what comes of that is
    /// on_token's to hear: the app has its answer by then.
    private static let answerS = 30.0

    /// Runs `step` after the ones before it, unless a later one has been asked for by then.
    private func next(_ step: @escaping @MainActor (_ ask: Int) async -> Void) {
        asked += 1
        registered = false
        let (ask, before) = (asked, last)
        last = Task {
            await before?.value
            if ask == self.asked { await step(ask) }
        }
    }

    /// Apple's token, at each launch and each register.
    func register(deviceToken: Data, sandbox: Bool) {
        configure()
        next { ask in
            do {
                var id = try await self.register(deviceToken, sandbox)
                // Replaced meanwhile: the new one isn't registered.
                if try await Installations.installations().installationID() != id { id = try await self.register(deviceToken, sandbox) }
                guard ask == self.asked else { return }
                (self.answered, self.registered) = (ask, true)
                pushRegistered(token: PushToken(service: .fcm, token: id, sandbox: false))
            } catch {
                guard ask == self.asked else { return }
                self.answered = ask
                pushFailed(error: .failed(message: "\(error)"))
            }
        }
        let ask = asked
        Task {
            try? await Task.sleep(for: .seconds(Self.answerS))
            guard ask == self.asked, self.answered < ask else { return }
            pushFailed(error: .failed(message: "no answer from Firebase in \(Int(Self.answerS)) s; it goes on trying"))
        }
    }

    /// The installation ID, registered.
    private func register(_ deviceToken: Data, _ sandbox: Bool) async throws -> String {
        let id = try await Installations.installations().installationID()
        // Firebase takes the registration it finds in the keychain for a good one, also from before the
        // app was deleted and installed again, or for an ID it has since replaced.
        if id != UserDefaults.standard.string(forKey: Self.known) { try await Messaging.messaging().deleteData() }
        // Here, not before the steps ahead are done: it has Firebase register by itself, too.
        Messaging.messaging().setAPNSToken(deviceToken, type: sandbox ? .sandbox : .prod)
        try await Messaging.messaging().register()
        UserDefaults.standard.set(id, forKey: Self.known)
        return id
    }

    func unregister() {
        configure()
        next { _ in
            UserDefaults.standard.removeObject(forKey: Self.known)
            do {
                try await Messaging.messaging().unregister()
            } catch {
                NSLog("ferrotwin-push: Firebase didn't hear of unregistering: %@", "\(error)")
            }
            // The registration setAPNSToken began may have ended since, and be in the keychain: the next
            // register would take it for a good one.
            try? await Messaging.messaging().deleteData()
        }
    }

    /// Firebase replaced the ID by itself, and has registered the new one.
    fileprivate func replaced(_ id: String) async {
        guard let current = try? await Installations.installations().installationID(), current == id, registered else { return }
        UserDefaults.standard.set(id, forKey: Self.known)
        pushRegistered(token: PushToken(service: .fcm, token: id, sandbox: false))
    }

    /// At the first need, not at launch: an app that never registers has none of Firebase running. The
    /// CLI has checked the settings, which Firebase ends the app for when they're malformed.
    private func configure() {
        // The app's own Swift may have done it, and twice ends the app. Asking logs an error when nobody has.
        if FirebaseApp.app() == nil {
            func setting(_ name: String) -> String { Bundle.main.object(forInfoDictionaryKey: "FerrotwinPushFirebase\(name)") as? String ?? "" }
            let app = setting("App")
            // 1:<sender>:ios:<id>
            let options = FirebaseOptions(googleAppID: app, gcmSenderID: app.split(separator: ":").dropFirst().first.map(String.init) ?? "")
            options.projectID = setting("Project")
            options.apiKey = setting("Key")
            FirebaseApp.configure(options: options)
        }
        Messaging.messaging().delegate = self
    }
}

extension TwinPushFirebase: MessagingDelegate {
    /// On the main thread. A register hears of its own by itself.
    nonisolated func messaging(_: Messaging, didReceiveRegistration installationId: String?) {
        guard let installationId else { return }
        Task { @MainActor in await self.replaced(installationId) }
    }
}
#endif
