package dev.ferrotwin.auth.apple

import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier

/**
 * `Native("TwinAppleButton", tap: sign_in_with_apple)` shows nothing here, and takes no room: Apple
 * has no sign-in for Android apps (ferrotwin_auth_apple::sign_in answers Unavailable).
 */
@Suppress("UNUSED_PARAMETER")
@Composable
fun TwinAppleButton(
    tap: () -> Unit,
    words: String = "sign-in",
    height: Double = 44.0,
    radius: Double = 8.0,
    color: String = "auto",
    enabled: Boolean = true,
    modifier: Modifier = Modifier,
) {
}
