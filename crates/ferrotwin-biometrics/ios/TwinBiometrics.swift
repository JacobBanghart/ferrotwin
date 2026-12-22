// ferrotwin-biometrics on iOS: LocalAuthentication. A context per question, so that one pass is
// never taken for the next.

import Foundation
import LocalAuthentication

final class TwinBiometrics: BiometricsPlatform, @unchecked Sendable {
    static func install() {
        installBiometricsPlatform(platform: TwinBiometrics())
    }

    private static func policy(_ allowDeviceCredential: Bool) -> LAPolicy {
        allowDeviceCredential ? .deviceOwnerAuthentication : .deviceOwnerAuthenticationWithBiometrics
    }

    func availability(allowDeviceCredential: Bool) -> BiometricAvailability {
        let context = LAContext()
        var error: NSError?
        if context.canEvaluatePolicy(Self.policy(allowDeviceCredential), error: &error) { return .ready }
        switch Self.reason(error, context) {
        case .notEnrolled: return .notEnrolled
        case .lockedOut: return .lockedOut
        case .denied: return .denied
        default: return .unavailable
        }
    }

    func kind() -> BiometricKind? {
        let context = LAContext()
        // biometryType is set by asking, whatever the answer.
        _ = context.canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: nil)
        switch context.biometryType {
        case .faceID: return .face
        case .touchID: return .fingerprint
        case .opticID: return .optic
        default: return nil
        }
    }

    func authenticate(id: UInt64, request: BiometricRequest) {
        DispatchQueue.main.async {
            let context = LAContext()
            if let label = request.cancelLabel { context.localizedCancelTitle = label }
            // Without this, a failed try offers "Enter Password", for the app to ask for its own.
            if !request.allowDeviceCredential { context.localizedFallbackTitle = "" }
            // The reply holds the context, which cancels its prompt when it goes.
            context.evaluatePolicy(Self.policy(request.allowDeviceCredential), localizedReason: request.reason) { passed, error in
                biometricsFinished(id: id, error: passed ? nil : Self.reason(error as NSError?, context))
            }
        }
    }

    private static func reason(_ error: NSError?, _ context: LAContext) -> BiometricError {
        guard let error, error.domain == LAError.errorDomain, let code = LAError.Code(rawValue: error.code) else {
            return .failed(message: error.map { "\($0)" } ?? "no reason given")
        }
        switch code {
        // notInteractive: asked with the app not in front.
        case .userCancel, .systemCancel, .appCancel, .userFallback, .notInteractive: return .cancelled
        case .authenticationFailed: return .notRecognized
        // Without a passcode, no face or finger can be set up either.
        case .biometryNotEnrolled, .passcodeNotSet: return .notEnrolled
        case .biometryLockout: return .lockedOut
        // What a phone says without a sensor, and with one the person refused the app.
        case .biometryNotAvailable:
            // biometryType is set by this question alone, which a prompt that failed may not have asked.
            _ = context.canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: nil)
            return context.biometryType == .none ? .unavailable : .denied
        default: return .failed(message: "\(error.localizedDescription) (\(error.code))")
        }
    }
}
