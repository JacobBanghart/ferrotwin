package dev.ferrotwin.notifications

import android.Manifest
import android.app.Application
import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.app.NotificationManagerCompat
import dev.ferrotwin.runtime.TwinResult
import dev.ferrotwin.runtime.TwinRuntime
import dev.ferrotwin.runtime.TwinStart
import uniffi.ferrotwin_notifications.Alert
import uniffi.ferrotwin_notifications.Channel
import uniffi.ferrotwin_notifications.Importance
import uniffi.ferrotwin_notifications.LegacyIds
import uniffi.ferrotwin_notifications.LegacyTap
import uniffi.ferrotwin_notifications.NotificationsPlatform
import uniffi.ferrotwin_notifications.Ongoing
import uniffi.ferrotwin_notifications.installNotificationsPlatform
import uniffi.ferrotwin_notifications.notificationLegacyOpened
import uniffi.ferrotwin_notifications.notificationOpened
import uniffi.ferrotwin_notifications.notificationsPermissionAnswered

/** ferrotwin-notifications on Android. The generated application class installs it at startup. */
object TwinNotifications {
    private lateinit var permission: TwinResult<String, Boolean>

    /** The extras that mark a tap on a notification an earlier version posted (on_legacy_opened). */
    @Volatile private var legacyExtras: List<String> = emptyList()

    fun install(application: Application) {
        permission = TwinResult(application, "ferrotwin-notifications-permission", ActivityResultContracts.RequestPermission()) { _, granted ->
            notificationsPermissionAnswered(granted)
        }
        installNotificationsPlatform(Adapter(application))
        TwinRuntime.onIntent { intent ->
            // Opened again from Recents, with the intent of a tap that Rust has heard.
            if (intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return@onIntent
            val id = intent.getIntExtra(Alerts.EXTRA_OPENED, -1)
            if (id >= 0) {
                intent.removeExtra(Alerts.EXTRA_OPENED)
                notificationOpened(id.toUInt())
            }
            legacyTap(intent)
        }
        // A new process (killed, restarted, woken by an alarm) has lost the timers: set them
        // again, and post what came due meanwhile. Re-setting an alarm replaces it.
        Alerts.rearm(application)
    }

    /** Reports [intent] if it carries a watched extra, and takes them off it so it's reported once. */
    private fun legacyTap(intent: Intent) {
        val extras = intent.extras ?: return
        val found = legacyExtras.filter { extras.containsKey(it) }
        if (found.isEmpty()) return
        @Suppress("DEPRECATION") // Bundle.get: the extra's type is the earlier version's choice.
        val values = found.associateWith { extras.get(it).toString() }
        found.forEach(intent::removeExtra)
        notificationLegacyOpened(LegacyTap(null, values))
    }

    private class Adapter(private val app: Application) : NotificationsPlatform {
        override fun enabled(): Boolean = NotificationManagerCompat.from(app).areNotificationsEnabled()

        override fun exactAlarms(): Boolean? = Alerts.canScheduleExact(app)

        override fun openExactAlarmSettings(): Boolean {
            if (Build.VERSION.SDK_INT < 31 || Alerts.canScheduleExact(app)) return false
            val page = Intent(Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM, Uri.fromParts("package", app.packageName, null))
            val activity = TwinRuntime.activity ?: return false
            return try {
                activity.startActivity(page)
                true
            } catch (e: ActivityNotFoundException) {
                false // A build of Android without that page.
            }
        }

        override fun requestPermission() {
            // Asked for since Android 13, from an activity.
            TwinStart.post {
                if (Build.VERSION.SDK_INT < 33 || enabled() || !permission.launch(Manifest.permission.POST_NOTIFICATIONS)) {
                    notificationsPermissionAnswered(enabled())
                }
            }
        }

        override fun createChannel(channel: Channel) {
            if (Build.VERSION.SDK_INT < 26) return
            val importance = when (channel.importance) {
                Importance.LOW -> NotificationManager.IMPORTANCE_LOW
                Importance.DEFAULT -> NotificationManager.IMPORTANCE_DEFAULT
                Importance.HIGH -> NotificationManager.IMPORTANCE_HIGH
            }
            val created = NotificationChannel(channel.id, channel.name, importance).apply {
                // From Android 8 the channel, not the notification, decides how it vibrates.
                if (channel.vibrationMs.isNotEmpty()) {
                    enableVibration(true)
                    vibrationPattern = channel.vibrationMs.toLongArray()
                }
                if (importance == NotificationManager.IMPORTANCE_LOW) setSound(null, null)
            }
            app.getSystemService(NotificationManager::class.java).createNotificationChannel(created)
        }

        override fun schedule(alert: Alert) = Alerts.schedule(app, StoredAlert.from(alert))

        override fun cancel(id: UInt) = Alerts.cancel(app, id.toInt())

        override fun cancelAll() = Alerts.cancelAll(app)

        override fun showOngoing(ongoing: Ongoing): Boolean = OngoingService.show(app, StoredOngoing.from(ongoing))

        override fun hideOngoing() = OngoingService.hide(app)

        override fun openSettings(): Boolean {
            // The app's notification page from Android 8; its App info page before.
            val page = if (Build.VERSION.SDK_INT >= 26) {
                Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, app.packageName)
            } else {
                Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", app.packageName, null))
            }
            return try {
                val activity = TwinRuntime.activity
                if (activity != null) activity.startActivity(page) else app.startActivity(page.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                true
            } catch (e: ActivityNotFoundException) {
                false
            }
        }

        override fun cancelLegacy(ids: LegacyIds) {
            val shade = NotificationManagerCompat.from(app)
            ids.android.forEach(shade::cancel)
        }

        override fun deleteChannel(id: String) {
            if (Build.VERSION.SDK_INT < 26) return
            app.getSystemService(NotificationManager::class.java).deleteNotificationChannel(id)
        }

        // Named in the app's start, before the intents the app is opened with are delivered.
        override fun watchExtras(names: List<String>) {
            legacyExtras = names
        }
    }
}
