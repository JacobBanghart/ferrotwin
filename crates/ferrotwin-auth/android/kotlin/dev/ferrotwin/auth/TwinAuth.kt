package dev.ferrotwin.auth

import android.app.Activity
import android.app.Application
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.util.Log
import androidx.activity.ComponentActivity
import androidx.browser.auth.AuthTabIntent
import androidx.browser.customtabs.CustomTabsClient
import androidx.browser.customtabs.CustomTabsService
import androidx.lifecycle.Lifecycle
import dev.ferrotwin.runtime.TwinResult
import dev.ferrotwin.runtime.TwinRuntime
import dev.ferrotwin.runtime.TwinStart
import uniffi.ferrotwin_auth.AuthError
import uniffi.ferrotwin_auth.AuthPlatform
import uniffi.ferrotwin_auth.authBrowseFailed
import uniffi.ferrotwin_auth.authBrowsed
import uniffi.ferrotwin_auth.installAuthPlatform

/**
 * ferrotwin-auth on Android: the sign-in page in the default browser's Auth Tab, which hands the
 * redirect back itself. A browser without one shows it in a Custom Tab, or as a page of its own,
 * over [TwinAuthActivity], and the redirect comes through [TwinAuthRedirectActivity]. Either way
 * the end is an activity result, so it reaches an activity that was made again meanwhile.
 * Everything here runs on the main thread.
 */
object TwinAuth {
    private lateinit var tab: TwinResult<Intent, AuthTabIntent.AuthResult>

    /** The sign-in whose browser is up, and the activity that gets its result (null while it's made again). */
    private var browsing: ULong? = null
    private var from: Activity? = null

    fun install(application: Application) {
        tab = TwinResult(application, "ferrotwin-auth", AuthTabIntent.AuthenticateUserResultContract()) { activity, result ->
            // The end of one given up already, below, with another under way.
            if (from != null && activity !== from) return@TwinResult
            when (result.resultCode) {
                AuthTabIntent.RESULT_OK -> result.resultUri?.let { finish(it) } ?: finish(AuthError.Failed("the browser gave no redirect"))
                AuthTabIntent.RESULT_CANCELED -> finish(AuthError.Cancelled)
                else -> finish(AuthError.Failed("the browser couldn't show the page (${result.resultCode})"))
            }
        }
        application.registerActivityLifecycleCallbacks(object : Application.ActivityLifecycleCallbacks {
            override fun onActivityCreated(activity: Activity, state: Bundle?) {
                if (browsing == null || activity !is ComponentActivity) return
                // Made again, it gets the result. A fresh one is the app opened anew, over the
                // browser or after it: nobody is signing in there any more.
                if (state == null) finish(AuthError.Cancelled) else if (from == null) from = activity
            }

            override fun onActivityDestroyed(activity: Activity) {
                if (activity !== from) return
                from = null
                // Swiped away in Recents with the browser over it: no result will come, and the
                // process may live on.
                if (activity.isFinishing) finish(AuthError.Cancelled)
            }

            override fun onActivityStarted(activity: Activity) {}
            override fun onActivityResumed(activity: Activity) {}
            override fun onActivityPaused(activity: Activity) {}
            override fun onActivityStopped(activity: Activity) {}
            override fun onActivitySaveInstanceState(activity: Activity, state: Bundle) {}
        })
        installAuthPlatform(Adapter)
    }

    private fun take(): ULong? = browsing.also {
        browsing = null
        from = null
        // After the system ended the app behind the browser: Rust's half of the sign-in went too.
        if (it == null) Log.w("ferrotwin", "A sign-in's end, with none under way")
    }

    private fun finish(redirect: Uri) {
        take()?.let { authBrowsed(it, redirect.toString()) }
    }

    private fun finish(error: AuthError) {
        take()?.let { authBrowseFailed(it, error) }
    }

    private object Adapter : AuthPlatform {
        override fun browse(id: ULong, url: String, callbackScheme: String, ephemeral: Boolean) = TwinStart.post {
            browsing = id
            val error = try {
                open(url, callbackScheme, ephemeral)
            } catch (e: RuntimeException) {
                AuthError.Failed(e.toString())
            }
            if (error != null) finish(error)
        }

        /** Shows the page; the error that stopped it, if one did. */
        private fun open(url: String, scheme: String, ephemeral: Boolean): AuthError? {
            // From the background Android 10 and later start nothing, without saying so.
            val activity = TwinRuntime.activity as? ComponentActivity
            if (activity == null || activity.isFinishing || !activity.lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)) {
                return AuthError.Unavailable
            }
            // Auth Tab would do without, but not every phone's browser has it: say so on this one.
            if (!catches(activity, scheme)) {
                return AuthError.Failed("the redirect URI's scheme is \"$scheme\", and ferrotwin.toml's [auth] redirect-scheme is another")
            }
            val packages = activity.packageManager
            // The default browser if it has Custom Tabs, else the first that has them.
            val withTabs = packages.queryIntentServices(Intent(CustomTabsService.ACTION_CUSTOM_TABS_CONNECTION), 0).map { it.serviceInfo.packageName }
            val browser = CustomTabsClient.getPackageName(activity, withTabs)
            if (browser == null && packages.resolveActivity(TwinAuthActivity.page(url), 0) == null) return AuthError.Unavailable
            val intent = if (browser != null && CustomTabsClient.isAuthTabSupported(activity, browser)) {
                AuthTabIntent.Builder().setEphemeralBrowsingEnabled(ephemeral).build().intent
                    .setPackage(browser)
                    .setData(Uri.parse(url))
                    .putExtra(AuthTabIntent.EXTRA_REDIRECT_SCHEME, scheme)
            } else {
                TwinAuthActivity.intent(activity, url, browser, ephemeral)
            }
            from = activity
            return if (tab.launch(intent, activity)) null else AuthError.Unavailable
        }

        private fun catches(activity: Activity, scheme: String): Boolean {
            val redirect = Intent(Intent.ACTION_VIEW, Uri.parse("$scheme:/")).addCategory(Intent.CATEGORY_BROWSABLE).setPackage(activity.packageName)
            return activity.packageManager.queryIntentActivities(redirect, 0).any { it.activityInfo.name == TwinAuthRedirectActivity::class.java.name }
        }
    }
}
