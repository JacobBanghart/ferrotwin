// ferrotwin-auth-apple on iOS: AuthenticationServices' sheet for the person's Apple Account, over
// the window in front.

import AuthenticationServices
import UIKit

final class TwinAuthApple: ApplePlatform, @unchecked Sendable {
    static func install() {
        installApplePlatform(platform: TwinAuthApple())
        // Kept by the center, for as long as the app runs.
        NotificationCenter.default.addObserver(forName: ASAuthorizationAppleIDProvider.credentialRevokedNotification, object: nil, queue: nil) { _ in
            appleRevoked()
        }
    }

    func signIn(id: UInt64, email: Bool, fullName: Bool, hashedNonce: String?) {
        DispatchQueue.main.async {
            MainActor.assumeIsolated { Sheet.shared.show(id: id, email: email, fullName: fullName, hashedNonce: hashedNonce) }
        }
    }

    func state(id: UInt64, user: String) {
        // From the phone, not the network. On whatever queue it likes.
        ASAuthorizationAppleIDProvider().getCredentialState(forUserID: user) { @Sendable state, error in
            // With an error the state is 0, which reads as `revoked`: nobody is signed out for that.
            if let error {
                NSLog("ferrotwin-auth-apple: no state for the account: %@", "\(error)")
                return appleStateIs(id: id, state: .unavailable)
            }
            let known: AppleState = switch state {
            case .authorized: .authorized
            case .revoked: .revoked
            case .notFound: .notFound
            case .transferred: .transferred
            @unknown default: .unavailable
            }
            appleStateIs(id: id, state: known)
        }
    }
}

@MainActor
private final class Sheet: NSObject, ASAuthorizationControllerDelegate, ASAuthorizationControllerPresentationContextProviding {
    static let shared = Sheet()

    /// What's up, kept until it ends. Rust has one at a time. iOS answers every end seen so far (26.5):
    /// closed, and left for Settings when there's no Apple Account on the phone.
    private var controller: ASAuthorizationController?
    private var id: UInt64 = 0
    private weak var window: UIWindow?

    func show(id: UInt64, email: Bool, fullName: Bool, hashedNonce: String?) {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        let front = scenes.filter { $0.activationState == .foregroundActive } + scenes.filter { $0.activationState == .foregroundInactive }
        guard let window = front.flatMap(\.windows).first(where: \.isKeyWindow) else {
            return appleFailed(id: id, error: .unavailable)
        }
        let request = ASAuthorizationAppleIDProvider().createRequest()
        request.requestedScopes = (email ? [.email] : []) + (fullName ? [.fullName] : [])
        request.nonce = hashedNonce
        let controller = ASAuthorizationController(authorizationRequests: [request])
        controller.delegate = self
        controller.presentationContextProvider = self
        self.window = window
        self.controller = controller
        self.id = id
        controller.performRequests()
    }

    func presentationAnchor(for controller: ASAuthorizationController) -> ASPresentationAnchor {
        window ?? ASPresentationAnchor()
    }

    func authorizationController(controller: ASAuthorizationController, didCompleteWithAuthorization authorization: ASAuthorization) {
        guard let id = ended(controller) else { return }
        guard let who = authorization.credential as? ASAuthorizationAppleIDCredential,
              let token = who.identityToken.flatMap({ String(data: $0, encoding: .utf8) }),
              let code = who.authorizationCode.flatMap({ String(data: $0, encoding: .utf8) })
        else {
            return appleFailed(id: id, error: .failed(message: "Apple's answer has no identity token or no authorization code"))
        }
        appleSignedIn(id: id, credential: AppleCredential(
            user: who.user,
            identityToken: token,
            authorizationCode: code,
            email: who.email,
            givenName: who.fullName?.givenName,
            familyName: who.fullName?.familyName,
            fullName: who.fullName.map { PersonNameComponentsFormatter.localizedString(from: $0, style: .long) }
        ))
    }

    func authorizationController(controller: ASAuthorizationController, didCompleteWithError error: Error) {
        guard let id = ended(controller) else { return }
        if let error = error as? ASAuthorizationError, error.code == .canceled {
            appleFailed(id: id, error: .cancelled)
        } else {
            appleFailed(id: id, error: .failed(message: "\(error)"))
        }
    }

    /// The sign-in this was for, once.
    private func ended(_ controller: ASAuthorizationController) -> UInt64? {
        guard controller === self.controller else { return nil }
        self.controller = nil
        return id
    }
}
