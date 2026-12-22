package dev.ferrotwin.biometrics

import android.app.Activity
import android.app.Application
import android.content.pm.PackageManager
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.biometric.AuthenticationRequest.Biometric
import androidx.biometric.AuthenticationResult
import androidx.biometric.AuthenticationResultLauncher
import androidx.biometric.BiometricManager
import androidx.biometric.BiometricManager.Authenticators
import androidx.biometric.BiometricPrompt
import androidx.biometric.registerForAuthenticationResult
import androidx.lifecycle.Lifecycle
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
 */
object TwinBiometrics {
    private val launchers = WeakHashMap<Activity, AuthenticationResultLauncher>()

    /** The prompt that's up, on the main thread: its id in Rust, and its activity (null between the
     *  two of a rotation). */
    private class Asking(val id: ULong, var activity: Activity?)
    private var asking: Asking? = null

    fun install(application: Application) {
        application.registerActivityLifecycleCallbacks(object : Application.ActivityLifecycleCallbacks {
            override fun onActivityCreated(activity: Activity, state: Bundle?) {
                if (activity !is ComponentActivity) return
                launchers[activity] = activity.registerForAuthenticationResult { finished(it) }
                asking?.let { if (it.activity == null) it.activity = activity }
            }

            override fun onActivityStarted(activity: Activity) {}
            override fun onActivityResumed(activity: Activity) {}
            override fun onActivityPaused(activity: Activity) {}
            override fun onActivityStopped(activity: Activity) {}
            override fun onActivitySaveInstanceState(activity: Activity, state: Bundle) {}
            override fun onActivityDestroyed(activity: Activity) {
                launchers.remove(activity)
                val asked = asking?.takeIf { it.activity === activity } ?: return
                // The library cancelled the prompt when the activity left the screen, and its answer
                // is lost if the activity goes first.
                if (activity.isChangingConfigurations) asked.activity = null else finish(BiometricError.Cancelled)
            }
        })
        installBiometricsPlatform(Adapter(application))
    }

    private fun finish(error: BiometricError?) {
        val asked = asking ?: return
        asking = null
        biometricsFinished(asked.id, error)
    }

    private fun finished(result: AuthenticationResult) = finish(
        when (result) {
            is AuthenticationResult.Success -> null
            // The cancel button, in the app's words.
            is AuthenticationResult.CustomFallbackSelected -> BiometricError.Cancelled
            is AuthenticationResult.Error -> when (result.errorCode) {
                BiometricPrompt.ERROR_USER_CANCELED, BiometricPrompt.ERROR_NEGATIVE_BUTTON, BiometricPrompt.ERROR_CANCELED,
                BiometricPrompt.ERROR_TIMEOUT -> BiometricError.Cancelled
                BiometricPrompt.ERROR_LOCKOUT, BiometricPrompt.ERROR_LOCKOUT_PERMANENT -> BiometricError.LockedOut
                BiometricPrompt.ERROR_NO_BIOMETRICS, BiometricPrompt.ERROR_NO_DEVICE_CREDENTIAL -> BiometricError.NotEnrolled
                BiometricPrompt.ERROR_HW_NOT_PRESENT, BiometricPrompt.ERROR_HW_UNAVAILABLE,
                BiometricPrompt.ERROR_SECURITY_UPDATE_REQUIRED -> BiometricError.Unavailable
                else -> BiometricError.Failed("${result.errString} (${result.errorCode})")
            }
        },
    )

    private class Adapter(private val application: Application) : BiometricsPlatform {
        override fun availability(allowDeviceCredential: Boolean): BiometricAvailability {
            val accepted = Authenticators.BIOMETRIC_WEAK or (if (allowDeviceCredential) Authenticators.DEVICE_CREDENTIAL else 0)
            return when (BiometricManager.from(application).canAuthenticate(accepted)) {
                // Unknown: an older Android that can't tell. The prompt will.
                BiometricManager.BIOMETRIC_SUCCESS, BiometricManager.BIOMETRIC_STATUS_UNKNOWN -> BiometricAvailability.READY
                BiometricManager.BIOMETRIC_ERROR_NONE_ENROLLED -> BiometricAvailability.NOT_ENROLLED
                else -> BiometricAvailability.UNAVAILABLE
            }
        }

        /** Android doesn't say which one its prompt will use: known only when there's one. */
        override fun kind(): BiometricKind? = listOf(
            PackageManager.FEATURE_FINGERPRINT to BiometricKind.FINGERPRINT,
            PackageManager.FEATURE_FACE to BiometricKind.FACE,
            PackageManager.FEATURE_IRIS to BiometricKind.IRIS,
        ).filter { application.packageManager.hasSystemFeature(it.first) }.singleOrNull()?.second

        override fun authenticate(id: ULong, request: BiometricRequest) = TwinStart.post {
            val activity = TwinRuntime.activity as? ComponentActivity
            val launcher = activity?.let { launchers[it] }
            // Not on screen: the library would hold the prompt back, and forget it in a rotation.
            if (activity == null || launcher == null || !activity.lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)) {
                return@post biometricsFinished(id, BiometricError.Cancelled)
            }
            val title = request.title ?: application.applicationInfo.loadLabel(application.packageManager).toString()
            val other = when {
                request.allowDeviceCredential -> listOf(Biometric.Fallback.DeviceCredential)
                // None: the library's own "Cancel".
                else -> listOfNotNull(request.cancelLabel?.let { Biometric.Fallback.CustomOption(it) })
            }
            asking = Asking(id, activity)
            try {
                launcher.launch(Biometric.Builder(title, *other.toTypedArray()).setSubtitle(request.reason).build())
            } catch (e: IllegalArgumentException) {
                finish(BiometricError.Failed(e.toString()))
            }
        }
    }
}
