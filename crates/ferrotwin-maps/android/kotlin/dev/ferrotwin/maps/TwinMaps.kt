package dev.ferrotwin.maps

import android.app.Application
import android.os.Handler
import android.os.Looper
import uniffi.ferrotwin_maps.MapsPlatform
import uniffi.ferrotwin_maps.installMapsPlatform

/**
 * ferrotwin-maps on Android. Rust keeps what each map shows; the views on screen (TwinMap.kt) are
 * listed here by its name, and read it again when Rust says it changed. All of it on the main thread.
 */
object TwinMaps {
    private val main = Handler(Looper.getMainLooper())
    private val views = HashMap<String, MutableList<ShownMap>>()

    fun install(application: Application) {
        installMapsPlatform(Adapter)
    }

    internal fun add(view: ShownMap) {
        views.getOrPut(view.map) { ArrayList() }.add(view)
        // What changed between its first look and now.
        view.read()
    }

    internal fun remove(view: ShownMap) {
        val others = views[view.map] ?: return
        others.remove(view)
        if (others.isEmpty()) views.remove(view.map)
    }

    private object Adapter : MapsPlatform {
        /** The maps to read again: several changes in one action are one reading. */
        private val waiting = HashSet<String>()

        override fun changed(map: String) {
            if (!synchronized(waiting) { waiting.add(map) }) return
            main.post {
                synchronized(waiting) { waiting.remove(map) }
                views[map]?.forEach(ShownMap::read)
            }
        }
    }
}
