package dev.ferrotwin.biometrics

import android.app.Activity
import android.app.Application
import android.app.KeyguardManager
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import androidx.activity.ComponentActivity
import androidx.activity.result.ActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.biometric.AuthenticationRequest.Biometric
import androidx.biometric.AuthenticationResult
import androidx.biometric.AuthenticationResultLauncher
import androidx.biometric.BiometricManager
import androidx.biometric.BiometricManager.Authenticators
import androidx.biometric.BiometricPrompt
import androidx.biometric.registerForAuthenticationResult
import androidx.lifecycle.Lifecycle
import dev.ferrotwin.runtime.TwinResult
import dev.ferrotwin.runtime.TwinRuntime
import dev.ferrotwin.runtime.TwinStart
import uniffi.ferrotwin_biometrics.BiometricAvailability
import uniffi.ferrotwin_biometrics.BiometricError
import uniffi.ferrotwin_biometrics.BiometricKind
import uniffi.ferrotwin_biometrics.BiometricRequest
import uniffi.ferrotwin_biometrics.BiometricsPlatform
import uniffi.ferrotwin_biometrics.biometricsFinished
import uniffi.ferrotwin_biometrics.installBiometricsPlatform
import java.util.WeakHashMap

/**
 * ferrotwin-biometrics on Android: androidx.biometric's prompt. Each activity registers for the
 * answer as it's created, so a prompt that's up through a rotation answers the new activity.
 * Class 2 biometrics are enough (many phones' face unlock is no more): this says who's there, and
 * unlocks no key.
 *
 * Before Android 11 the phone's PIN is a screen of the system's, and opening it is up to this
 * adapter, not the library: the library (1.4.0) loses its answer when the activity is made again
 * under it, and opens it in a task of its own.
 */
object TwinBiometrics {
    private val main = Handler(Looper.getMainLooper())
    private val launchers = WeakHashMap<Activity, AuthenticationResultLauncher>()
    private lateinit var pin: TwinResult<Intent, ActivityResult>

    /** The prompt that's up. Everything here is on the main thread. */
    private class Asking(val id: ULong, val request: BiometricRequest, var activity: Activity?) {
        /** The activities it has been up over: one, and one more for each rotation. */
        val over = mutableListOf(activity)
        /** The system's PIN screen is up, not the library's prompt. */
        var pin = false
        /** Its activity was paused, or made again, since it was asked for. */
        var left = false
    }
    private var asking: Asking? = null

    /** [giveUpIfGone]'s next look, on [main]: one at a time, and none with the activity paused. */
    private val looks = Any()

    /** When the last prompt was answered, by [SystemClock.uptimeMillis]. */
    private var answeredAt = 0L

    fun install(application: Application) {
        val adapter = Adapter(application)
        application.registerActivityLifecycleCallbacks(object : Application.ActivityLifecycleCallbacks {
            override fun onActivityCreated(activity: Activity, state: Bundle?) {
                if (activity !is ComponentActivity) return
                launchers[activity] = activity.registerForAuthenticationResult { result ->
                    // Not a late answer to a prompt that went with another activity.
                    asking?.takeIf { activity in it.over && !it.pin }?.let { adapter.finished(it, result) }
                }
                // Made again, so with a state: without one it's a second activity, over the PIN screen.
                asking?.takeIf { state != null && it.activity == null && it.over.last()?.javaClass == activity.javaClass }?.let {
                    it.activity = activity
                    it.over += activity
                }
            }

            override fun onActivityStarted(activity: Activity) {}

            override fun onActivityResumed(activity: Activity) {
                asking?.takeIf { it.left || it.activity !== activity }?.let { giveUpIfGone(it, activity) }
            }

            override fun onActivityPaused(activity: Activity) {
                main.removeCallbacksAndMessages(looks)
                asking?.takeIf { it.activity === activity }?.left = true
            }

            override fun onActivityStopped(activity: Activity) {}
            override fun onActivitySaveInstanceState(activity: Activity, state: Bundle) {}
            override fun onActivityDestroyed(activity: Activity) {
                launchers.remove(activity)
                val asked = asking?.takeIf { it.activity === activity } ?: return
                // Made again: the new one gets the answer. So it does after the system took the
                // activity from under the PIN screen.
                if (activity.isChangingConfigurations || (asked.pin && !activity.isFinishing)) {
                    asked.activity = null
                    asked.left = true
                } else {
                    // The library cancelled the prompt when the activity left the screen, and its
                    // answer is lost if the activity goes first.
                    finish(BiometricError.Cancelled)
                }
            }
        })
        // After the callbacks above, which say whose prompt a new activity's answer is for.
        pin = TwinResult(application, "ferrotwin-biometrics-pin", ActivityResultContracts.StartActivityForResult()) { activity, result ->
            asking?.takeIf { it.pin && activity in it.over } ?: return@TwinResult
            finish(if (result.resultCode == Activity.RESULT_OK) null else BiometricError.Cancelled)
        }
        installBiometricsPlatform(adapter)
    }

    /**
     * [activity] came to the front, and [asked] has no answer: either the prompt is still over it,
     * and has the window focus, or there won't be one (the library drops one that comes while the
     * activity is made again; and Android may open the app's activity a second time, over the one
     * the PIN screen would answer). Two looks a second apart with the focus here, and it's
     * cancelled: an unanswered prompt would refuse every later one.
     */
    private fun giveUpIfGone(asked: Asking, activity: Activity, focused: Int = 0) {
        main.removeCallbacksAndMessages(looks)
        main.postAtTime({
            if (asking !== asked) return@postAtTime
            when {
                !activity.hasWindowFocus() -> giveUpIfGone(asked, activity)
                focused == 0 -> giveUpIfGone(asked, activity, 1)
                else -> {
                    finish(BiometricError.Cancelled)
                    asked.activity?.let { runCatching { launchers[it]?.cancel() } }
                }
            }
        }, looks, SystemClock.uptimeMillis() + 1000)
    }

    private fun finish(error: BiometricError?) {
        val asked = asking ?: return
        asking = null
        answeredAt = SystemClock.uptimeMillis()
        biometricsFinished(asked.id, error)
    }

    private class Adapter(private val application: Application) : BiometricsPlatform {
        private fun can(accepted: Int): BiometricAvailability =
            when (runCatching { BiometricManager.from(application).canAuthenticate(accepted) }.getOrNull()) {
                // Unknown: an older Android that can't tell. The prompt will.
                BiometricManager.BIOMETRIC_SUCCESS, BiometricManager.BIOMETRIC_STATUS_UNKNOWN -> BiometricAvailability.READY
                BiometricManager.BIOMETRIC_ERROR_NONE_ENROLLED -> BiometricAvailability.NOT_ENROLLED
                else -> BiometricAvailability.UNAVAILABLE
            }

        override fun availability(allowDeviceCredential: Boolean): BiometricAvailability =
            can(Authenticators.BIOMETRIC_WEAK or (if (allowDeviceCredential) Authenticators.DEVICE_CREDENTIAL else 0))

        /** Android doesn't say which one its prompt will use: known only when there's one. */
        override fun kind(): BiometricKind? = listOf(
            PackageManager.FEATURE_FINGERPRINT to BiometricKind.FINGERPRINT,
            PackageManager.FEATURE_FACE to BiometricKind.FACE,
            PackageManager.FEATURE_IRIS to BiometricKind.IRIS,
        ).filter { application.packageManager.hasSystemFeature(it.first) }.singleOrNull()?.second

        override fun authenticate(id: ULong, request: BiometricRequest) = TwinStart.post {
            // On Android 10 the library holds a prompt back on some phones for 600 ms after the last
            // one, and never answers it if the app is left, or the activity made again, meanwhile:
            // wait here instead.
            val wait = if (Build.VERSION.SDK_INT == Build.VERSION_CODES.Q) answeredAt + 700 - SystemClock.uptimeMillis() else 0
            if (answeredAt > 0 && wait > 0) main.postDelayed({ show(id, request) }, wait) else show(id, request)
        }

        private fun show(id: ULong, request: BiometricRequest) {
            val activity = TwinRuntime.activity as? ComponentActivity
            val launcher = activity?.let { launchers[it] }
            // Not on screen: the library would hold the prompt back, and forget it in a rotation.
            if (activity == null || launcher == null || activity.isFinishing ||
                !activity.lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)
            ) {
                return biometricsFinished(id, BiometricError.Cancelled)
            }
            val asked = Asking(id, request, activity)
            asking = asked
            // Android 10's PIN screen asks for the finger or the face first, itself.
            if (request.ownPin && (Build.VERSION.SDK_INT == Build.VERSION_CODES.Q || can(Authenticators.BIOMETRIC_WEAK) != BiometricAvailability.READY)) {
                return askPin(asked)
            }
            try {
                val other = when {
                    request.ownPin -> Biometric.Fallback.CustomOption(
                        application.getString(androidx.biometric.R.string.confirm_device_credential_password),
                    )
                    request.allowDeviceCredential -> Biometric.Fallback.DeviceCredential
                    // None: the library's own "Cancel".
                    else -> request.cancelLabel?.let { Biometric.Fallback.CustomOption(it) }
                }
                val prompt = Biometric.Builder(title(request), *listOfNotNull(other).toTypedArray())
                launcher.launch(prompt.setSubtitle(request.reason).build())
            } catch (e: RuntimeException) {
                finish(BiometricError.Failed(e.toString()))
            }
        }

        private fun title(request: BiometricRequest) =
            request.title ?: application.applicationInfo.loadLabel(application.packageManager).toString()

        /** The PIN is accepted, and asking for it is this adapter's: before Android 11. */
        private val BiometricRequest.ownPin get() = allowDeviceCredential && Build.VERSION.SDK_INT < Build.VERSION_CODES.R

        private fun askPin(asked: Asking) {
            asked.pin = true
            // The activity has the focus until the PIN screen starts, which can take a while.
            main.removeCallbacksAndMessages(looks)
            asked.left = false
            try {
                @Suppress("DEPRECATION") // What there is before Android 11.
                val screen = application.getSystemService(KeyguardManager::class.java)
                    ?.createConfirmDeviceCredentialIntent(title(asked.request), asked.request.reason)
                when {
                    // The phone has no PIN.
                    screen == null -> finish(BiometricError.NotEnrolled)
                    !pin.launch(screen, asked.activity) -> finish(BiometricError.Cancelled)
                }
            } catch (e: RuntimeException) {
                finish(BiometricError.Failed(e.toString()))
            }
        }

        /** How the library's prompt ended. */
        fun finished(asked: Asking, result: AuthenticationResult) {
            val error = when (result) {
                is AuthenticationResult.Success -> null
                // The prompt's button: the PIN, or giving up in the app's words.
                is AuthenticationResult.CustomFallbackSelected ->
                    if (asked.request.ownPin) return askPin(asked) else BiometricError.Cancelled
                is AuthenticationResult.Error -> when (result.errorCode) {
                    BiometricPrompt.ERROR_USER_CANCELED, BiometricPrompt.ERROR_NEGATIVE_BUTTON, BiometricPrompt.ERROR_CANCELED,
                    BiometricPrompt.ERROR_TIMEOUT -> BiometricError.Cancelled
                    BiometricPrompt.ERROR_LOCKOUT, BiometricPrompt.ERROR_LOCKOUT_PERMANENT -> BiometricError.LockedOut
                    BiometricPrompt.ERROR_NO_BIOMETRICS, BiometricPrompt.ERROR_NO_DEVICE_CREDENTIAL -> BiometricError.NotEnrolled
                    BiometricPrompt.ERROR_HW_NOT_PRESENT, BiometricPrompt.ERROR_HW_UNAVAILABLE,
                    BiometricPrompt.ERROR_SECURITY_UPDATE_REQUIRED -> BiometricError.Unavailable
                    else -> BiometricError.Failed("${result.errString} (${result.errorCode})")
                }
            }
            // No face or finger will do now (Android 9 can't tell before the prompt that none is set
            // up), but the PIN will, and it ends a lockout.
            val pinWill = error == BiometricError.LockedOut || error == BiometricError.NotEnrolled || error == BiometricError.Unavailable
            if (asked.request.ownPin && pinWill) askPin(asked) else finish(error)
        }
    }
}
