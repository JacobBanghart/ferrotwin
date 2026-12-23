// ferrotwin-auth-google on iOS: Google's own SDK, only with the crate's `ios-sdk` feature. Without it
// there's nothing here: the sign-in is Rust's, over ferrotwin-auth.

#if FERROTWIN_AUTH_GOOGLE_IOS_SDK
import GoogleSignIn
import UIKit

final class TwinAuthGoogle: GooglePlatform, @unchecked Sendable {
    static func install() {
        installGooglePlatform(platform: TwinAuthGoogle())
    }

    func signIn(id: UInt64, request: GoogleRequest) {
        DispatchQueue.main.async {
            MainActor.assumeIsolated { Self.show(id, request) }
        }
    }

    /// Each sign-in is forgotten as it ends (below): this is for one the app ended under.
    func signOut() {
        DispatchQueue.main.async { GIDSignIn.sharedInstance.signOut() }
    }

    // Rust has one at a time: the SDK drops the first one's answer for a second.
    @MainActor
    private static func show(_ id: UInt64, _ request: GoogleRequest) {
        // The SDK raises an exception, which ends the app, for a client the app has no URL scheme of.
        let scheme = request.iosClientId.split(separator: ".").reversed().joined(separator: ".").lowercased()
        let types = Bundle.main.object(forInfoDictionaryKey: "CFBundleURLTypes") as? [[String: Any]] ?? []
        guard types.flatMap({ $0["CFBundleURLSchemes"] as? [String] ?? [] }).contains(where: { $0.lowercased() == scheme }) else {
            return googleFailed(id: id, failure: .failed(message: "ios_client_id isn't the client of ferrotwin.toml's [auth-google] ios-url-scheme, which would be \"\(scheme)\""))
        }
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        let front = scenes.filter { $0.activationState == .foregroundActive } + scenes.filter { $0.activationState == .foregroundInactive }
        // The browser takes its window and nothing else, so what's presented over it doesn't matter.
        // Guided Access has no sign-in browser, and the SDK's error for it says little.
        guard let root = front.flatMap(\.windows).first(where: \.isKeyWindow)?.rootViewController,
              !UIAccessibility.isGuidedAccessEnabled
        else { return googleFailed(id: id, failure: .unavailable) }

        let google = GIDSignIn.sharedInstance
        google.configuration = GIDConfiguration(clientID: request.iosClientId, serverClientID: request.serverClientId)
        google.signIn(withPresenting: root, hint: nil, additionalScopes: nil, nonce: request.nonce) { result, error in
            let token = result?.user.idToken?.tokenString
            // It keeps Google's own tokens in the keychain, which outlives the app. Nothing here uses
            // them.
            GIDSignIn.sharedInstance.signOut()
            if let token {
                googleSignedIn(id: id, idToken: token)
            } else {
                googleFailed(id: id, failure: reason(error))
            }
        }
    }

    private static func reason(_ error: Error?) -> GoogleFailure {
        guard let error = error as NSError? else { return .failed(message: "no ID token and no reason") }
        if error.domain == kGIDSignInErrorDomain, error.code == GIDSignInError.canceled.rawValue { return .cancelled }
        // The connection's own error is inside AppAuth's, when it's that.
        var inner: NSError? = error
        while let each = inner {
            if each.domain == NSURLErrorDomain { return .interrupted(message: each.localizedDescription) }
            inner = each.userInfo[NSUnderlyingErrorKey] as? NSError
        }
        return .failed(message: "\(error)")
    }
}
#else
enum TwinAuthGoogle {
    static func install() {}
}
#endif
