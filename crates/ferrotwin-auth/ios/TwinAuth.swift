// ferrotwin-auth on iOS: ASWebAuthenticationSession, over the window in front. It catches the
// redirect itself, so the scheme needs no place in Info.plist.

import AuthenticationServices
import UIKit

final class TwinAuth: AuthPlatform, @unchecked Sendable {
    static func install() {
        installAuthPlatform(platform: TwinAuth())
    }

    func browse(id: UInt64, url: String, callbackScheme: String, ephemeral: Bool) {
        DispatchQueue.main.async {
            MainActor.assumeIsolated { Browser.shared.show(id: id, url: url, scheme: callbackScheme, ephemeral: ephemeral) }
        }
    }
}

@MainActor
private final class Browser: NSObject, ASWebAuthenticationPresentationContextProviding {
    static let shared = Browser()

    /// The session that's up: it ends, unanswered, if nothing keeps it. Rust has one at a time.
    private var session: ASWebAuthenticationSession?
    private var id: UInt64 = 0
    private weak var window: UIWindow?

    func show(id: UInt64, url: String, scheme: String, ephemeral: Bool) {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        let front = scenes.filter { $0.activationState == .foregroundActive } + scenes.filter { $0.activationState == .foregroundInactive }
        guard let page = URL(string: url), let window = front.flatMap(\.windows).first(where: \.isKeyWindow) else {
            return authBrowseFailed(id: id, error: .unavailable)
        }
        // On whatever queue it likes.
        let session = ASWebAuthenticationSession(url: page, callbackURLScheme: scheme) { @Sendable redirect, error in
            if let redirect {
                authBrowsed(id: id, url: redirect.absoluteString)
            } else {
                authBrowseFailed(id: id, error: Self.reason(error))
            }
            DispatchQueue.main.async { MainActor.assumeIsolated { Browser.shared.ended(id) } }
        }
        session.presentationContextProvider = self
        session.prefersEphemeralWebBrowserSession = ephemeral
        self.window = window
        self.session = session
        self.id = id
        // Refused at once, the session doesn't call back.
        if !session.start() {
            ended(id)
            authBrowseFailed(id: id, error: .unavailable)
        }
    }

    private func ended(_ id: UInt64) {
        if self.id == id { session = nil }
    }

    func presentationAnchor(for session: ASWebAuthenticationSession) -> ASPresentationAnchor {
        window ?? ASPresentationAnchor()
    }

    nonisolated private static func reason(_ error: Error?) -> AuthError {
        // Closed, or "Cancel" where iOS asks whether the app may use the site to sign in.
        if let error = error as? ASWebAuthenticationSessionError, error.code == .canceledLogin { return .cancelled }
        return .failed(message: error.map { "\($0)" } ?? "no redirect and no reason")
    }
}
