package dev.ferrotwin.contacts

import android.app.Application
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.provider.ContactsContract
import androidx.activity.result.contract.ActivityResultContracts
import dev.ferrotwin.runtime.TwinResult
import uniffi.ferrotwin_contacts.ContactsPermission
import uniffi.ferrotwin_contacts.ContactsPlatform
import uniffi.ferrotwin_contacts.Pick
import uniffi.ferrotwin_contacts.contactsPicked
import uniffi.ferrotwin_contacts.installContactsPlatform
import java.util.concurrent.Executors

/**
 * ferrotwin-contacts on Android: the system's phone-number picker, which grants the app the one
 * entry picked and needs no permission (pick_phone). Reading the address book is [AddressBook]'s:
 * the `address-book` feature's in kotlin-address-book, or the empty one in kotlin-no-address-book.
 * The picker is a [TwinResult], so an answer that comes back after the activity was recreated still
 * arrives.
 */
object TwinContacts {
    private lateinit var phonePicker: TwinResult<Intent, androidx.activity.result.ActivityResult>

    /** Reading the provider: off the main thread. */
    internal val lookups = Executors.newSingleThreadExecutor { Thread(it, "ferrotwin-contacts") }

    fun install(application: Application) {
        phonePicker = TwinResult(application, "ferrotwin-contacts-pick-phone", ActivityResultContracts.StartActivityForResult()) { _, result ->
            val entry = result.data?.data ?: return@TwinResult contactsPicked(Pick.Cancelled)
            // The picker granted the app this one entry (FLAG_GRANT_READ_URI_PERMISSION).
            lookups.execute { contactsPicked(runCatching { Adapter.readPhone(application, entry) }.getOrElse { Pick.Failed }) }
        }
        AddressBook.install(application)
        installContactsPlatform(Adapter)
    }

    private object Adapter : ContactsPlatform {
        private val main = Handler(Looper.getMainLooper())

        override fun pickPhone() {
            main.post {
                val numbers = Intent(Intent.ACTION_PICK, ContactsContract.CommonDataKinds.Phone.CONTENT_URI)
                val shown = try {
                    phonePicker.launch(numbers)
                } catch (e: android.content.ActivityNotFoundException) {
                    false // No contacts app (a work profile without one, say).
                }
                if (!shown) contactsPicked(Pick.Failed)
            }
        }

        override fun pick() = AddressBook.pick()
        override fun permission(): ContactsPermission = AddressBook.permission()
        override fun requestPermission() = AddressBook.requestPermission()
        override fun find(id: ULong, name: String) = AddressBook.find(id, name)

        /** The picked number's entry: its contact's display name and the number. */
        fun readPhone(context: Context, entry: Uri): Pick {
            val projection = arrayOf(ContactsContract.CommonDataKinds.Phone.DISPLAY_NAME, ContactsContract.CommonDataKinds.Phone.NUMBER)
            return context.contentResolver.query(entry, projection, null, null, null)?.use {
                if (it.moveToFirst()) Pick.Picked(it.getString(0).orEmpty().trim(), it.getString(1).orEmpty().trim()) else Pick.Failed
            } ?: Pick.Failed
        }
    }
}
