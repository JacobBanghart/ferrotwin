// Apple's own button, which App Review knows: its words are in the app's language, its logo and
// proportions are Apple's.

import AuthenticationServices
import SwiftUI

/// `Native("TwinAppleButton", tap: sign_in_with_apple, words: "continue", height: 50, radius: 12,
/// color: "white")`: all but `tap` may be left out.
struct TwinAppleButton: View {
    let tap: () -> Void
    /// "sign-in", "sign-up" or "continue".
    var words: String = "sign-in"
    /// From 30 to 64: Apple's isn't made to be lower or higher.
    var height: Double = 44
    var radius: Double = 8
    /// "auto" (black on a light screen, white on a dark one), "black", "white" or "outline".
    var color: String = "auto"
    var enabled: Bool = true

    @Environment(\.colorScheme) private var scheme

    init(tap: @escaping () -> Void, words: String = "sign-in", height: Double = 44, radius: Double = 8, color: String = "auto", enabled: Bool = true) {
        self.tap = tap
        self.words = words
        self.height = height
        self.radius = radius
        self.color = color
        self.enabled = enabled
    }

    var body: some View {
        AppleButton(tap: tap, words: words, style: style, radius: radius)
            // Its words and colors are for good: other ones are another button.
            .id("\(words) \(style.rawValue)")
            // It isn't made to be wider.
            .frame(maxWidth: 375, minHeight: tall, maxHeight: tall)
            // It looks the same either way.
            .opacity(enabled ? 1 : 0.4)
            .disabled(!enabled)
    }

    private var tall: Double { min(max(height, 30), 64) }

    private var automatic: ASAuthorizationAppleIDButton.Style { scheme == .dark ? .white : .black }

    private var style: ASAuthorizationAppleIDButton.Style {
        switch color {
        case "black": .black
        case "white": .white
        case "outline": .whiteOutline
        case "auto": automatic
        default: unknown("color", color, use: automatic)
        }
    }
}

private struct AppleButton: UIViewRepresentable {
    let tap: () -> Void
    let words: String
    let style: ASAuthorizationAppleIDButton.Style
    let radius: Double

    @MainActor
    final class Target: NSObject {
        var tap: () -> Void

        init(tap: @escaping () -> Void) { self.tap = tap }

        @objc func tapped() { tap() }
    }

    func makeCoordinator() -> Target { Target(tap: tap) }

    func makeUIView(context: Context) -> ASAuthorizationAppleIDButton {
        let type: ASAuthorizationAppleIDButton.ButtonType
        switch words {
        case "sign-in": type = .signIn
        case "sign-up": type = .signUp
        case "continue": type = .continue
        default:
            type = unknown("words", words, use: .signIn)
        }
        let button = ASAuthorizationAppleIDButton(authorizationButtonType: type, authorizationButtonStyle: style)
        button.addTarget(context.coordinator, action: #selector(Target.tapped), for: .touchUpInside)
        return button
    }

    func updateUIView(_ button: ASAuthorizationAppleIDButton, context: Context) {
        context.coordinator.tap = tap
        button.cornerRadius = radius
        button.isEnabled = context.environment.isEnabled
    }
}

/// A misspelled one shows the button all the same, and says so in the log.
private func unknown<Value>(_ what: String, _ said: String, use value: Value) -> Value {
    NSLog("ferrotwin-auth-apple: TwinAppleButton has no %@ \"%@\"", what, said)
    return value
}
