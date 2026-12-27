package dev.ferrotwin.contacts

import android.Manifest
import android.app.Application
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.provider.ContactsContract
import androidx.activity.result.ActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import dev.ferrotwin.runtime.TwinResult
import uniffi.ferrotwin_contacts.ContactMatch
import uniffi.ferrotwin_contacts.ContactPhone
import uniffi.ferrotwin_contacts.ContactsError
import uniffi.ferrotwin_contacts.ContactsPermission
import uniffi.ferrotwin_contacts.Pick
import uniffi.ferrotwin_contacts.contactsFound
import uniffi.ferrotwin_contacts.contactsPermissionAnswered
import uniffi.ferrotwin_contacts.contactsPicked

/**
 * Reading the address book, with the `address-book` feature: the contacts permission, then the
 * system's contact list (pick), and people by name (find). An app without the feature has
 * kotlin-no-address-book's instead, and none of this.
 */
internal object AddressBook {
    private val main = Handler(Looper.getMainLooper())
    private lateinit var application: Application
    private lateinit var picker: TwinResult<Intent, ActivityResult>
    private lateinit var permission: TwinResult<Array<String>, Map<String, Boolean>>
    /** The permission alone (request_permission), without the picker after it. */
    private lateinit var permissionOnly: TwinResult<Array<String>, Map<String, Boolean>>

    /** Whether READ_CONTACTS was asked for: Android doesn't tell "not asked" from "denied". */
    // Stored on devices (or held by the OS) since before the rename to ferrotwin: keep the old name.
    private val asked get() = application.getSharedPreferences("twinui-contacts", Context.MODE_PRIVATE)

    fun install(application: Application) {
        this.application = application
        picker = TwinResult(application, "ferrotwin-contacts-pick", ActivityResultContracts.StartActivityForResult()) { activity, result ->
            val id = result.data?.data?.lastPathSegment ?: return@TwinResult contactsPicked(Pick.Cancelled)
            contactsPicked(runCatching { read(activity, id) }.getOrElse { Pick.Failed })
        }
        permission = TwinResult(application, "ferrotwin-contacts-permission", ActivityResultContracts.RequestMultiplePermissions()) { activity, grants ->
            when {
                grants[Manifest.permission.READ_CONTACTS] != true -> contactsPicked(Pick.Denied)
                !picker.launch(Intent(Intent.ACTION_PICK).setType(ContactsContract.Contacts.CONTENT_TYPE), activity) -> contactsPicked(Pick.Failed)
            }
        }
        permissionOnly = TwinResult(application, "ferrotwin-contacts-permission-only", ActivityResultContracts.RequestMultiplePermissions()) { _, _ ->
            contactsPermissionAnswered(permission())
        }
    }

    fun pick() {
        main.post {
            asked.edit().putBoolean("asked", true).apply()
            if (!permission.launch(arrayOf(Manifest.permission.READ_CONTACTS, Manifest.permission.WRITE_CONTACTS))) {
                contactsPicked(Pick.Failed)
            }
        }
    }

    fun permission(): ContactsPermission = when {
        application.checkSelfPermission(Manifest.permission.READ_CONTACTS) == PackageManager.PERMISSION_GRANTED -> ContactsPermission.GRANTED
        asked.getBoolean("asked", false) -> ContactsPermission.DENIED
        else -> ContactsPermission.UNDETERMINED
    }

    fun requestPermission() {
        main.post {
            asked.edit().putBoolean("asked", true).apply()
            if (!permissionOnly.launch(arrayOf(Manifest.permission.READ_CONTACTS, Manifest.permission.WRITE_CONTACTS))) {
                contactsPermissionAnswered(permission())
            }
        }
    }

    fun find(id: ULong, name: String) {
        TwinContacts.lookups.execute {
            val found = runCatching { lookup(application, name) }
            found.onSuccess { contactsFound(id, it, null) }
                .onFailure { contactsFound(id, emptyList(), if (it is SecurityException) ContactsError.Denied else ContactsError.Failed(it.toString())) }
        }
    }

    /** People whose name matches (the provider's filter: any word's start), with their numbers. */
    private fun lookup(context: Context, name: String): List<ContactMatch> {
        val resolver = context.contentResolver
        val people = LinkedHashMap<Long, String>()
        resolver.query(
            Uri.withAppendedPath(ContactsContract.Contacts.CONTENT_FILTER_URI, Uri.encode(name)),
            arrayOf(ContactsContract.Contacts._ID, ContactsContract.Contacts.DISPLAY_NAME_PRIMARY), null, null, null,
        )?.use { c -> while (c.moveToNext()) people[c.getLong(0)] = c.getString(1).orEmpty().trim() }
        if (people.isEmpty()) return emptyList()
        val phones = HashMap<Long, MutableList<Pair<Boolean, ContactPhone>>>()
        val ids = people.keys.joinToString(",")
        resolver.query(
            ContactsContract.CommonDataKinds.Phone.CONTENT_URI,
            arrayOf(
                ContactsContract.CommonDataKinds.Phone.CONTACT_ID, ContactsContract.CommonDataKinds.Phone.NUMBER,
                ContactsContract.CommonDataKinds.Phone.TYPE, ContactsContract.CommonDataKinds.Phone.LABEL,
                ContactsContract.CommonDataKinds.Phone.IS_SUPER_PRIMARY,
            ),
            "${ContactsContract.CommonDataKinds.Phone.CONTACT_ID} IN ($ids)", null, null,
        )?.use { c ->
            while (c.moveToNext()) {
                val number = c.getString(1)?.trim().orEmpty()
                if (number.isEmpty()) continue
                val label = when (c.getInt(2)) {
                    ContactsContract.CommonDataKinds.Phone.TYPE_MOBILE -> "mobile"
                    ContactsContract.CommonDataKinds.Phone.TYPE_HOME -> "home"
                    ContactsContract.CommonDataKinds.Phone.TYPE_WORK, ContactsContract.CommonDataKinds.Phone.TYPE_WORK_MOBILE -> "work"
                    ContactsContract.CommonDataKinds.Phone.TYPE_CUSTOM -> c.getString(3)?.trim().orEmpty().ifEmpty { "other" }
                    else -> "other"
                }
                phones.getOrPut(c.getLong(0)) { ArrayList() }.add((c.getInt(4) != 0) to ContactPhone(number, label))
            }
        }
        return people.map { (id, display) ->
            ContactMatch(display, phones[id].orEmpty().sortedByDescending { it.first }.map { it.second })
        }
    }

    /** The person's display name and first non-empty phone number. */
    private fun read(context: Context, id: String): Pick {
        val resolver = context.contentResolver
        val name = resolver.query(
            Uri.withAppendedPath(ContactsContract.Contacts.CONTENT_URI, id),
            arrayOf(ContactsContract.Contacts.DISPLAY_NAME), null, null, null,
        )?.use { if (it.moveToFirst()) it.getString(0).orEmpty().trim() else "" }.orEmpty()
        val phone = resolver.query(
            ContactsContract.CommonDataKinds.Phone.CONTENT_URI,
            arrayOf(ContactsContract.CommonDataKinds.Phone.NUMBER),
            "${ContactsContract.CommonDataKinds.Phone.CONTACT_ID} = ?", arrayOf(id), null,
        )?.use { c ->
            generateSequence { if (c.moveToNext()) c.getString(0)?.trim().orEmpty() else null }.firstOrNull { it.isNotEmpty() }
        }.orEmpty()
        return Pick.Picked(name, phone)
    }
}
