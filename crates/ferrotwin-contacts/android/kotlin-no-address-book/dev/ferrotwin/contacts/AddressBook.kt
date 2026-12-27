package dev.ferrotwin.contacts

import android.app.Application
import uniffi.ferrotwin_contacts.ContactsError
import uniffi.ferrotwin_contacts.ContactsPermission
import uniffi.ferrotwin_contacts.Pick
import uniffi.ferrotwin_contacts.contactsFound
import uniffi.ferrotwin_contacts.contactsPermissionAnswered
import uniffi.ferrotwin_contacts.contactsPicked

/** Without the `address-book` feature Rust has no pick, permission, request_permission or find to call these. */
internal object AddressBook {
    @Suppress("UNUSED_PARAMETER")
    fun install(application: Application) {}
    fun pick() = contactsPicked(Pick.Failed)
    fun permission(): ContactsPermission = ContactsPermission.DENIED
    fun requestPermission() = contactsPermissionAnswered(permission())
    @Suppress("UNUSED_PARAMETER")
    fun find(id: ULong, name: String) = contactsFound(id, emptyList(), ContactsError.Unavailable)
}
