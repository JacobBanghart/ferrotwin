package dev.ferrotwin.auth

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.util.Log
import androidx.browser.customtabs.CustomTabsIntent
import java.lang.ref.WeakReference

/**
 * Under the browser, in the app's task, where the browser has no Auth Tab: nothing to see. It opens
 * the page, and ends with the redirect ([TwinAuthRedirectActivity] brings it back with one, which
 * closes the tab over it), or cancelled once it's in front again without. Its result is an Auth
 * Tab's: OK with the redirect as its data.
 */
class TwinAuthActivity : Activity() {
    private var opened = false

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        opened = state?.getBoolean(OPENED) ?: false
        // A redirect with no sign-in waiting for it, from whoever sent it.
        if (intent.getStringExtra(URL) == null) finish() else waiting = WeakReference(this)
    }

    override fun onDestroy() {
        super.onDestroy()
        if (waiting?.get() === this) waiting = null
    }

    override fun onResume() {
        super.onResume()
        if (isFinishing) return
        val url = intent.getStringExtra(URL) ?: return finish()
        if (opened) {
            // Back, and without a redirect that's cancelled: the result when none is set.
            redirect?.takeIf { state(it.toString()) == state(url) }?.let { setResult(RESULT_OK, Intent().setData(it)) }
            redirect = null
            return finish()
        }
        opened = true
        try {
            // For a result there won't be, so that [redirected] can close it.
            val browser = intent.getStringExtra(BROWSER) ?: return startActivityForResult(page(url), PAGE)
            val tab = CustomTabsIntent.Builder()
                .setShowTitle(true)
                .setEphemeralBrowsingEnabled(intent.getBooleanExtra(EPHEMERAL, false))
                .build()
            tab.intent.setPackage(browser)
            startActivityForResult(tab.intent.setData(Uri.parse(url)), PAGE, tab.startAnimationBundle)
        } catch (e: RuntimeException) {
            // No such activity, or not for this app.
            Log.w("ferrotwin", "The sign-in page didn't open", e)
            setResult(RESULT_FIRST_USER)
            finish()
        }
    }

    override fun onSaveInstanceState(state: Bundle) {
        super.onSaveInstanceState(state)
        state.putBoolean(OPENED, opened)
    }

    internal companion object {
        private const val URL = "url"
        private const val BROWSER = "browser"
        private const val EPHEMERAL = "ephemeral"
        private const val OPENED = "opened"
        private const val PAGE = 1

        /** The one with a page up. */
        private var waiting: WeakReference<TwinAuthActivity>? = null

        /** For whichever is resumed next: that one may have been made again since, turned under its page. */
        private var redirect: Uri? = null

        /** Shows [url] in [browser]'s Custom Tab, or with none in whichever browser opens links. */
        fun intent(context: Context, url: String, browser: String?, ephemeral: Boolean): Intent =
            Intent(context, TwinAuthActivity::class.java).putExtra(URL, url).putExtra(BROWSER, browser).putExtra(EPHEMERAL, ephemeral)

        /**
         * [with] is for the one that's waiting: the page over it closes, and it comes to the front,
         * from its own task, which isn't [from]'s when another app opened this one in its. A
         * redirect that isn't its page's (any app can send one) leaves the page up.
         */
        fun redirected(from: Activity, with: Uri) {
            val back = Intent(from, TwinAuthActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
            val waiting = waiting?.get()?.takeIf { !it.isFinishing }
            // None if the system ended it behind the page: it's made again for this.
            if (waiting != null && state(with.toString()) != state(waiting.intent.getStringExtra(URL).orEmpty())) {
                Log.w("ferrotwin", "A redirect that isn't for the sign-in under way: ignored")
                return
            }
            redirect = with
            waiting?.finishActivity(PAGE)
            (waiting ?: from).startActivity(back)
        }

        /** A URL's `state`; its own parsing, as a redirect URI needn't have a hierarchy. */
        private fun state(url: String): String? =
            Uri.parse("page:/?" + url.substringBefore('#').substringAfter('?', "")).getQueryParameter("state")

        fun page(url: String): Intent = Intent(Intent.ACTION_VIEW, Uri.parse(url)).addCategory(Intent.CATEGORY_BROWSABLE)
    }
}

/** What the browser opens at the redirect: hands it to [TwinAuthActivity]. */
class TwinAuthRedirectActivity : Activity() {
    override fun onCreate(state: Bundle?) {
        val redirect = intent.data
        // Before the runtime sees it, which would give the app's on_link a link with a code in it.
        intent = Intent()
        super.onCreate(state)
        if (redirect != null) TwinAuthActivity.redirected(this, redirect)
        finish()
    }
}
