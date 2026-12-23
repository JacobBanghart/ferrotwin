package dev.ferrotwin.auth.google

import android.app.Activity
import android.app.Application
import android.os.Bundle
import android.os.CancellationSignal
import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.activity.ComponentActivity
import androidx.credentials.ClearCredentialStateRequest
import androidx.credentials.CredentialManager
import androidx.credentials.CredentialManagerCallback
import androidx.credentials.CustomCredential
import androidx.credentials.GetCredentialRequest
import androidx.credentials.GetCredentialResponse
import androidx.credentials.exceptions.ClearCredentialException
import androidx.credentials.exceptions.GetCredentialCancellationException
import androidx.credentials.exceptions.GetCredentialException
import androidx.credentials.exceptions.GetCredentialInterruptedException
import androidx.credentials.exceptions.GetCredentialProviderConfigurationException
import androidx.credentials.exceptions.GetCredentialUnsupportedException
import androidx.credentials.exceptions.NoCredentialException
import androidx.lifecycle.Lifecycle
import com.google.android.gms.common.ConnectionResult
import com.google.android.gms.common.GoogleApiAvailability
import com.google.android.libraries.identity.googleid.GetSignInWithGoogleOption
import com.google.android.libraries.identity.googleid.GoogleIdTokenCredential
import dev.ferrotwin.runtime.TwinRuntime
import dev.ferrotwin.runtime.TwinStart
import uniffi.ferrotwin_auth_google.GoogleFailure
import uniffi.ferrotwin_auth_google.GooglePlatform
import uniffi.ferrotwin_auth_google.GoogleRequest
import uniffi.ferrotwin_auth_google.googleFailed
import uniffi.ferrotwin_auth_google.googleSignedIn
import uniffi.ferrotwin_auth_google.installGooglePlatform
import java.util.concurrent.Executor

/**
 * ferrotwin-auth-google on Android: Credential Manager's "Sign in with Google" sheet. Its answer comes
 * to this process, not to an activity, so one that's made again under the sheet loses nothing.
 * Everything here runs on the main thread.
 */
object TwinAuthGoogle {
    /** How many looks in a row, a second apart, find the app in front before its sheet is given up. */
    private const val PATIENCE = 4

    private lateinit var application: Application
    private lateinit var credentials: CredentialManager
    private val answers = Executor { TwinStart.post(it::run) }
    private val main = Handler(Looper.getMainLooper())

    /** The sheet that's up, and the activity it's over (null while that's made again). */
    private var asking: ULong? = null
    private var over: Activity? = null
    private var stop: CancellationSignal? = null

    /** Whether the activity has been left since: for the sheet, or for something else before it came. */
    private var left = false

    /** With the activity in front again and nobody answering: the sheet is gone, or never came. */
    private val look = object : Runnable {
        private var focused = 0

        fun start() {
            main.removeCallbacks(this)
            focused = 0
            main.postDelayed(this, 1000)
        }

        override fun run() {
            val activity = over ?: return
            // Without the focus the notification shade is over it, say, or the sheet is in another window.
            focused = if (activity.hasWindowFocus()) focused + 1 else 0
            if (focused == PATIENCE) giveUp() else main.postDelayed(this, 1000)
        }
    }

    fun install(application: Application) {
        this.application = application
        credentials = CredentialManager.create(application)
        // The sheet's end is not always told: it goes with the app's task, or from over the activity
        // when a tapped notification brings that to the front, and with the app in the background
        // Android may not show it at all.
        application.registerActivityLifecycleCallbacks(object : Application.ActivityLifecycleCallbacks {
            override fun onActivityCreated(activity: Activity, state: Bundle?) {
                if (asking == null || activity !is ComponentActivity) return
                // Made again, or the app opened anew.
                if (state == null) giveUp() else if (over == null) over = activity
            }

            override fun onActivityDestroyed(activity: Activity) {
                if (activity !== over) return
                over = null
                if (activity.isFinishing) giveUp()
            }

            override fun onActivityResumed(activity: Activity) {
                // Not the first time in front, with the sheet still to come: a slow phone takes a while.
                if (left && activity === over) look.start()
            }

            override fun onActivityPaused(activity: Activity) {
                if (activity !== over) return
                left = true
                main.removeCallbacks(look)
            }

            override fun onActivityStarted(activity: Activity) {}
            override fun onActivityStopped(activity: Activity) {}
            override fun onActivitySaveInstanceState(activity: Activity, state: Bundle) {}
        })
        installGooglePlatform(Adapter)
    }

    private fun giveUp() {
        val id = asking ?: return
        val signal = stop
        fail(id, GoogleFailure.Cancelled)
        signal?.cancel()
    }

    /** Whether [id]'s sheet was still up: one given up already may answer all the same. */
    private fun ended(id: ULong): Boolean {
        if (asking != id) return false
        asking = null
        over = null
        stop = null
        left = false
        main.removeCallbacks(look)
        return true
    }

    private fun fail(id: ULong, failure: GoogleFailure) {
        if (ended(id)) googleFailed(id, failure)
    }

    private object Adapter : GooglePlatform {
        override fun signIn(id: ULong, request: GoogleRequest) = TwinStart.post {
            asking = id
            // The sheet needs an activity to be over, and from the background it wouldn't show.
            val activity = TwinRuntime.activity
            if (activity !is ComponentActivity || activity.isFinishing || !activity.lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)) {
                return@post fail(id, GoogleFailure.Unavailable)
            }
            over = activity
            val signal = CancellationSignal()
            stop = signal
            try {
                val google = GetSignInWithGoogleOption.Builder(request.serverClientId).apply { request.nonce?.let(::setNonce) }.build()
                val asked = GetCredentialRequest.Builder().addCredentialOption(google).build()
                credentials.getCredentialAsync(activity, asked, signal, answers, Answer(id))
            } catch (e: Exception) {
                fail(id, GoogleFailure.Failed(e.toString()))
            }
        }

        override fun signOut() = TwinStart.post {
            try {
                credentials.clearCredentialStateAsync(ClearCredentialStateRequest(), null, answers, Forgotten)
            } catch (e: Exception) {
                Log.w("ferrotwin", "Signing out of Google", e)
            }
        }
    }

    private object Forgotten : CredentialManagerCallback<Void?, ClearCredentialException> {
        override fun onResult(result: Void?) {}

        // Without Google Play services, say: there was nothing to forget.
        override fun onError(e: ClearCredentialException) {
            Log.w("ferrotwin", "Signing out of Google: ${e.type}: ${e.message}")
        }
    }

    /** From Android 14 a phone without Google Play services has no credentials, as one without an account. */
    private fun hasPlayServices(): Boolean =
        GoogleApiAvailability.getInstance().isGooglePlayServicesAvailable(application) == ConnectionResult.SUCCESS

    private class Answer(private val id: ULong) : CredentialManagerCallback<GetCredentialResponse, GetCredentialException> {
        override fun onResult(result: GetCredentialResponse) {
            val credential = result.credential
            val token = try {
                // Its type is the button's or the account list's, by way of which phone this is.
                if (credential is CustomCredential) GoogleIdTokenCredential.createFrom(credential.data).idToken else null
            } catch (e: Exception) {
                Log.w("ferrotwin", "Google's credential", e)
                null
            }
            if (token == null) return fail(id, GoogleFailure.Failed("the sheet gave a ${credential.type}, not a Google ID token"))
            if (ended(id)) googleSignedIn(id, token)
        }

        override fun onError(e: GetCredentialException) {
            // The message tells apart what the answers don't: a console that isn't set up for this
            // app's signing key comes as a cancel, or as no account, on some phones.
            Log.w("ferrotwin", "Signing in with Google: ${e.type}: ${e.message}")
            fail(
                id,
                when (e) {
                    is GetCredentialCancellationException -> GoogleFailure.Cancelled
                    is NoCredentialException -> if (hasPlayServices()) GoogleFailure.NoAccount else GoogleFailure.Unavailable
                    is GetCredentialInterruptedException -> GoogleFailure.Interrupted("${e.type}: ${e.message}")
                    is GetCredentialProviderConfigurationException, is GetCredentialUnsupportedException -> GoogleFailure.Unavailable
                    else -> GoogleFailure.Failed("${e.type}: ${e.message}")
                },
            )
        }
    }
}
