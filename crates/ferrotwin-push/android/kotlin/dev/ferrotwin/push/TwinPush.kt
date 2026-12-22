package dev.ferrotwin.push

import android.annotation.SuppressLint
import android.app.Application
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.SharedPreferences
import android.content.pm.PackageManager
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import com.google.android.gms.common.ConnectionResult
import com.google.android.gms.common.GoogleApiAvailability
import com.google.android.gms.tasks.Task
import com.google.android.gms.tasks.Tasks
import com.google.firebase.FirebaseApp
import com.google.firebase.FirebaseOptions
import com.google.firebase.installations.FirebaseInstallations
import com.google.firebase.messaging.FirebaseMessaging
import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage
import dev.ferrotwin.runtime.TwinRuntime
import dev.ferrotwin.runtime.TwinStart
import uniffi.ferrotwin_push.PushError
import uniffi.ferrotwin_push.PushMessage
import uniffi.ferrotwin_push.PushPlatform
import uniffi.ferrotwin_push.PushService
import uniffi.ferrotwin_push.PushToken
import uniffi.ferrotwin_push.installPushPlatform
import uniffi.ferrotwin_push.pushFailed
import uniffi.ferrotwin_push.pushOpened
import uniffi.ferrotwin_push.pushReceived
import uniffi.ferrotwin_push.pushRegistered
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicLong

/**
 * ferrotwin-push on Android: Firebase Cloud Messaging, set up from ferrotwin.toml's [push] rather than
 * google-services.json. Firebase shows a notification that comes while the app isn't in front;
 * [TwinMessagingService] shows one that comes while it is, and hands data to Rust.
 */
object TwinPush {
    private lateinit var application: Application

    /** Why Firebase couldn't be set up, if it couldn't: what register answers. */
    private var problem: PushError? = null

    /** The channel for a message that names none ([push] android-channel). */
    private var channel = ""

    /** The messages Rust hasn't finished: what [TwinMessagingService] waits on. */
    private val wakes = ConcurrentHashMap<Long, CountDownLatch>()
    private val nextWake = AtomicLong(1)

    fun install(application: Application) {
        this.application = application
        val meta = application.packageManager.getApplicationInfo(application.packageName, PackageManager.GET_META_DATA).metaData
        @Suppress("DEPRECATION") // Bundle.get: a value of digits alone comes as a number.
        fun setting(name: String) = meta?.get(name)?.toString().orEmpty()
        channel = setting("com.google.firebase.messaging.default_notification_channel_id")
        try {
            // Every time the process starts: Firebase's receiver and services need it, too.
            if (FirebaseApp.getApps(application).none { it.name == FirebaseApp.DEFAULT_APP_NAME }) {
                val options = FirebaseOptions.Builder()
                    .setProjectId(setting("dev.ferrotwin.push.PROJECT"))
                    .setApplicationId(setting("dev.ferrotwin.push.APP"))
                    .setApiKey(setting("dev.ferrotwin.push.KEY"))
                    .build()
                FirebaseApp.initializeApp(application, options)
            }
            // The app ID has the sender's (1:<sender>:android:…). Without one, Firebase Messaging's
            // register throws on a thread of its own, and nobody would be answered.
            if (setting("dev.ferrotwin.push.APP").split(":").getOrNull(1).isNullOrEmpty()) {
                problem = PushError.NotConfigured("[push] firebase-app-id isn't a Firebase app ID (1:<number>:android:<id>)")
            }
        } catch (e: RuntimeException) {
            problem = PushError.NotConfigured(e.toString())
        }
        installPushPlatform(Adapter)
        TwinRuntime.onIntent(::tapped)
        // The app registered at an earlier launch: again now, so Rust hears the token. Or it
        // unregistered, and Firebase never heard (no network): again now.
        if (problem == null) {
            TwinStart.post {
                try {
                    if (FirebaseMessaging.getInstance().isAutoInitEnabled) {
                        Adapter.registerDevice()
                    } else if (prefs().getBoolean(UNREGISTERING, false)) {
                        Adapter.unregisterDevice()
                    }
                } catch (e: RuntimeException) {
                    pushFailed(PushError.Failed(e.toString()))
                }
            }
        }
    }

    private fun prefs(): SharedPreferences = application.getSharedPreferences("ferrotwin-push", Context.MODE_PRIVATE)

    private object Adapter : PushPlatform {
        /**
         * Firebase's registering and unregistering, one after the other as the app asked. Left to
         * itself Firebase runs both at once: an unregister still on its way would undo the register
         * after it, and miss one before it.
         */
        private var last: Task<Void?> = Tasks.forResult(null)

        /** Which register or unregister was the last: what an earlier one comes to is no news. */
        private val asked = AtomicLong()

        @Synchronized
        private fun next(step: () -> Task<Void?>): Task<Void?> = last.continueWithTask { step() }.also { last = it }

        override fun registerDevice() {
            problem?.let { return pushFailed(it) }
            try {
                if (GoogleApiAvailability.getInstance().isGooglePlayServicesAvailable(application) != ConnectionResult.SUCCESS) {
                    return pushFailed(PushError.Unavailable)
                }
                // Throws if a setting is malformed (a mistyped key). Firebase Messaging's register would
                // lose that on a thread of its own, and nobody would be answered.
                try {
                    FirebaseInstallations.getInstance().id
                } catch (e: IllegalArgumentException) {
                    return pushFailed(PushError.NotConfigured(e.message ?: e.toString()))
                }
                val ask = asked.incrementAndGet()
                val messaging = FirebaseMessaging.getInstance()
                // Kept across launches, and what install reads.
                messaging.isAutoInitEnabled = true
                prefs().edit().remove(UNREGISTERING).apply()
                // The ID comes to the service's onRegistered. Unregistered since: Rust has answered.
                next { if (messaging.isAutoInitEnabled) messaging.register() else Tasks.forResult(null) }
                    .addOnFailureListener { if (asked.get() == ask) pushFailed(PushError.Failed(it.toString())) }
            } catch (e: RuntimeException) {
                pushFailed(PushError.Failed(e.toString()))
            }
        }

        override fun unregisterDevice() {
            if (problem != null) return
            try {
                val ask = asked.incrementAndGet()
                val messaging = FirebaseMessaging.getInstance()
                messaging.isAutoInitEnabled = false
                // Until Firebase has it: without a network, at a later launch (install).
                prefs().edit().putBoolean(UNREGISTERING, true).apply()
                next { messaging.unregister() }
                    .addOnSuccessListener { if (asked.get() == ask) prefs().edit().remove(UNREGISTERING).apply() }
                    .addOnFailureListener { Log.w("ferrotwin", "Unregistering from push failed: again at the next launch", it) }
            } catch (e: RuntimeException) {
                Log.w("ferrotwin", "Unregistering from push failed", e)
            }
        }

        override fun finished(wakeId: ULong, newData: Boolean) {
            wakes.remove(wakeId.toLong())?.countDown()
        }
    }

    /** Off the main thread: [message] to Rust, until it's done or [until] (elapsedRealtime) has come. */
    internal fun received(message: RemoteMessage, until: Long) {
        val id = nextWake.getAndIncrement()
        val done = CountDownLatch(1)
        wakes[id] = done
        val notification = message.notification
        pushReceived(PushMessage(message.messageId, message.data, notification?.title, notification?.body), id.toULong())
        if (!done.await(until - SystemClock.elapsedRealtime(), TimeUnit.MILLISECONDS)) {
            wakes.remove(id)
            Log.w("ferrotwin", "A push wasn't finished in ${WAIT_MS / 1000} s")
        }
    }

    /** Shows [message]'s notification with the app in front, as Firebase shows it otherwise. */
    @SuppressLint("MissingPermission") // Without it, Android shows nothing: the user's choice.
    internal fun show(message: RemoteMessage) {
        val notification = message.notification ?: return
        if (notification.title == null && notification.body == null) return
        val opened = Bundle().apply {
            putString(ID, message.messageId)
            putString(TITLE, notification.title)
            putString(BODY, notification.body)
            putBundle(DATA, Bundle().apply { message.data.forEach(::putString) })
        }
        val launch = application.packageManager.getLaunchIntentForPackage(application.packageName) ?: return
        // CLEAR_TOP, as Firebase's own: back to the app's screens from another over them (a photo picker).
        launch.putExtra(OPENED, opened)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        // Android takes two intents that differ only in their extras for one, and gives both the
        // later one's: this one's data is its own, from another push's (an earlier process's too)
        // and from ferrotwin-notifications' alerts'.
        launch.data = Uri.fromParts("ferrotwin-push", UUID.randomUUID().toString(), null)
        val tap = PendingIntent.getActivity(application, 0, launch, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        val icon = notification.icon?.let { application.resources.getIdentifier(it, "drawable", application.packageName) } ?: 0
        val built = NotificationCompat.Builder(application, channelFor(notification.channelId))
            .setSmallIcon(if (icon != 0) icon else R.drawable.twin_push)
            .setContentTitle(notification.title)
            .setContentText(notification.body)
            .setStyle(NotificationCompat.BigTextStyle().bigText(notification.body))
            .setAutoCancel(true)
            .setContentIntent(tap)
        notification.color?.let { color -> runCatching { built.setColor(Color.parseColor(color)) } }
        // The server's tag replaces an earlier one of the same; without one, each is its own.
        NotificationManagerCompat.from(application).notify(notification.tag ?: "ferrotwin-push:${message.messageId}", 0, built.build())
    }

    /** The message's channel, or [channel], or if the app has created neither, one like Firebase's own. */
    private fun channelFor(named: String?): String {
        if (Build.VERSION.SDK_INT < 26) return named ?: channel // No channels before Android 8.
        val manager = application.getSystemService(NotificationManager::class.java)
        listOfNotNull(named, channel).firstOrNull { it.isNotEmpty() && manager.getNotificationChannel(it) != null }?.let { return it }
        Log.w("ferrotwin", "No notification channel ${named ?: channel}: create it with ferrotwin_notifications::channel in the app's start")
        val name = application.applicationInfo.loadLabel(application.packageManager)
        manager.createNotificationChannel(NotificationChannel(FALLBACK, name, NotificationManager.IMPORTANCE_DEFAULT))
        return FALLBACK
    }

    /** The app opened with [intent]: if a notification of the server's did it, Rust hears, once. */
    private fun tapped(intent: Intent) {
        // Opened again from Recents, with the intent of a tap that Rust has heard.
        if (intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return
        val shown = intent.getBundleExtra(OPENED)
        if (shown != null) {
            intent.removeExtra(OPENED)
            val data = shown.getBundle(DATA)
            pushOpened(
                PushMessage(
                    shown.getString(ID),
                    data?.keySet().orEmpty().associateWith { data?.getString(it).orEmpty() },
                    shown.getString(TITLE),
                    shown.getString(BODY)
                )
            )
            return
        }
        // One Firebase showed: the message's data and id, as extras.
        val extras = intent.extras ?: return
        if (!extras.containsKey(FCM_ID)) return
        val message = RemoteMessage(Bundle(extras))
        intent.removeExtra(FCM_ID)
        message.data.keys.forEach(intent::removeExtra)
        pushOpened(PushMessage(message.messageId, message.data, null, null))
    }

    /** What Firebase gives onMessageReceived is about 10 seconds, the app's start included. */
    internal const val WAIT_MS = 9_000L
    /** The app has unregistered, and Firebase hasn't said it's done. */
    private const val UNREGISTERING = "unregistering"
    private const val FALLBACK = "ferrotwin-push"
    private const val FCM_ID = "google.message_id"
    private const val OPENED = "dev.ferrotwin.push.OPENED"
    private const val ID = "id"
    private const val TITLE = "title"
    private const val BODY = "body"
    private const val DATA = "data"
}

/** Firebase's messages and registrations, on a thread of its own. */
class TwinMessagingService : FirebaseMessagingService() {
    override fun onRegistered(installationId: String) {
        pushRegistered(PushToken(PushService.FCM, installationId, false))
    }

    /** Any message with the app in front; otherwise one without a notification. */
    override fun onMessageReceived(message: RemoteMessage) {
        val until = SystemClock.elapsedRealtime() + TwinPush.WAIT_MS
        // The process may have started for this: the app's start sets who hears it.
        TwinStart.await()
        TwinPush.show(message)
        TwinPush.received(message, until)
    }
}
