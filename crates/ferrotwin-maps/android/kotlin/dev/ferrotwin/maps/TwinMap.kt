package dev.ferrotwin.maps

import android.Manifest.permission.ACCESS_COARSE_LOCATION
import android.Manifest.permission.ACCESS_FINE_LOCATION
import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.PackageManager.PERMISSION_GRANTED
import android.view.MotionEvent
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import com.google.android.gms.maps.CameraUpdateFactory
import com.google.android.gms.maps.GoogleMapOptions
import com.google.android.gms.maps.MapView
import com.google.android.gms.maps.model.CameraPosition
import com.google.android.gms.maps.model.LatLng
import com.google.maps.android.compose.CameraMoveStartedReason
import com.google.maps.android.compose.CameraPositionState
import com.google.maps.android.compose.ComposeMapColorScheme
import com.google.maps.android.compose.GoogleMap
import com.google.maps.android.compose.MapProperties
import com.google.maps.android.compose.Marker
import com.google.maps.android.compose.rememberUpdatedMarkerState
import uniffi.ferrotwin_maps.MapsFrame
import uniffi.ferrotwin_maps.mapsCameraMoved
import uniffi.ferrotwin_maps.mapsFrame
import uniffi.ferrotwin_maps.mapsSelected
import uniffi.ferrotwin_maps.mapsState
import kotlin.math.log2
import kotlin.math.min
import kotlin.math.pow

/**
 * A map by name, Google's: `Native("TwinMap", map: "nearby", height: 320, label: "Places near you")`.
 * Its pins, camera and selection come from Rust (ferrotwin_maps::set_markers, show, select), keyed
 * by `map`. A drag that starts on it moves the map, not the screen it's in.
 */
@Composable
fun TwinMap(map: String, height: Double = 320.0, label: String, modifier: Modifier = Modifier) {
    key(map) {
        BoxWithConstraints(modifier.fillMaxWidth().height(height.dp)) {
            val width = maxWidth.value.toDouble()
            val height = maxHeight.value.toDouble()
            // Without a size there's no camera to work out.
            if (width > 0 && height > 0) Shown(map, label, width, height)
        }
    }
}

/** One view of the map named [map], and what it last read from Rust. */
internal class ShownMap(val map: String) {
    var state by mutableStateOf(mapsState(map))
        private set
    /** The app's last move this view has shown. */
    var moveId = state.moveId

    /** The pin the user tapped last, and how many times they have tapped one. */
    var tapped by mutableStateOf<Pair<String, Int>?>(null)
        private set

    fun read() {
        state = mapsState(map)
    }

    fun tap(id: String) {
        tapped = id to (tapped?.second ?: 0) + 1
        select(id)
    }

    fun select(id: String?) {
        mapsSelected(map, id)
        read()
    }

    /** Where the camera goes in a view this size, in dp; null while there's nothing to show. */
    fun camera(width: Double, height: Double): CameraPosition? =
        mapsFrame(map, width, height)?.let {
            // At zoom 0 the world is 256 dp across, and twice that at each next one.
            val zoom = log2(min(width, height) / (WORLD_DP * it.world))
            CameraPosition.fromLatLngZoom(LatLng(it.latitude, it.longitude), zoom.toFloat())
        }

    /** The user moved it, having started when [moveId] was the last of the app's moves shown. */
    fun moved(position: CameraPosition, shorter: Double, moveId: ULong) {
        val world = shorter / (WORLD_DP * 2.0.pow(position.zoom.toDouble()))
        mapsCameraMoved(map, MapsFrame(position.target.latitude, position.target.longitude, world), moveId)
    }

    private companion object {
        const val WORLD_DP = 256.0
    }
}

@Composable
private fun Shown(map: String, label: String, width: Double, height: Double) {
    val view = remember { ShownMap(map) }
    DisposableEffect(view) {
        TwinMaps.add(view)
        onDispose { TwinMaps.remove(view) }
    }
    val state = view.state

    // Not rememberCameraPositionState, which would bring back a camera Rust has moved on from.
    val camera = remember { view.camera(width, height)?.let { CameraPositionState(it) } ?: CameraPositionState() }
    var size by remember { mutableStateOf(width to height) }
    LaunchedEffect(state.moveId, width, height) {
        val resized = size != width to height
        if (state.moveId == view.moveId && !resized) return@LaunchedEffect
        view.moveId = state.moveId
        size = width to height
        val position = view.camera(width, height) ?: return@LaunchedEffect
        // Another size is another view: it opens there, as one with no map yet does.
        if (resized || camera.projection == null) camera.position = position else camera.animate(CameraUpdateFactory.newCameraPosition(position))
    }
    val shorter by rememberUpdatedState(min(width, height))
    LaunchedEffect(camera) {
        // The app may move it during a drag, which ends then: where the drag had got to is old news.
        var startedAt: ULong? = null
        snapshotFlow { (if (camera.isMoving) null else camera.position) to camera.cameraMoveStartedReason }.collect { (position, reason) ->
            // A gesture, or what Google's map does for a tap (a pin, the zoom and location buttons).
            val users = reason == CameraMoveStartedReason.GESTURE || reason == CameraMoveStartedReason.API_ANIMATION
            when {
                !users -> startedAt = null
                position == null -> startedAt = startedAt ?: view.moveId
                else -> {
                    view.moved(position, shorter, startedAt ?: view.moveId)
                    startedAt = null
                }
            }
        }
    }

    GoogleMap(
        modifier = Modifier.fillMaxSize(),
        cameraPositionState = camera,
        contentDescription = label,
        // Throws without the permission.
        properties = MapProperties(isMyLocationEnabled = state.userLocation && mayLocate()),
        // The app's own choice, where it isn't the phone's.
        mapColorScheme = if (isSystemInDarkTheme()) ComposeMapColorScheme.DARK else ComposeMapColorScheme.LIGHT,
        // Where Google's map closes a pin's window.
        onMapClick = { view.select(null) },
        onPOIClick = { view.select(null) },
        mapViewFactory = ::DraggedMap,
    ) {
        for (marker in state.markers) {
            // The words too: a pin made with a description keeps it.
            key(marker.id, marker.title, marker.subtitle) {
                val pin = rememberUpdatedMarkerState(LatLng(marker.latitude, marker.longitude))
                Marker(
                    state = pin,
                    title = marker.title,
                    snippet = marker.subtitle,
                    // Left out, maps-compose makes it "", which is nothing for a screen reader to say.
                    contentDescription = listOfNotNull(marker.title, marker.subtitle).joinToString(", "),
                    onClick = {
                        view.tap(marker.id)
                        // Google's own answer to a tap as well: the pin in the middle.
                        false
                    },
                )
                if (state.selected == marker.id) {
                    DisposableEffect(pin) {
                        pin.showInfoWindow()
                        onDispose { pin.hideInfoWindow() }
                    }
                } else if (view.tapped?.first == marker.id) {
                    // Google's map opened its window for the tap, and the app let go of it before a frame came.
                    DisposableEffect(pin, view.tapped) {
                        pin.hideInfoWindow()
                        onDispose { }
                    }
                }
            }
        }
    }
}

/** Whether the app may know where the user is: looked at again when it comes back to the front, as after the system's prompt. */
@Composable
private fun mayLocate(): Boolean {
    val context = LocalContext.current
    var resumes by remember { mutableIntStateOf(0) }
    LifecycleResumeEffect(Unit) {
        resumes++
        onPauseOrDispose { }
    }
    return remember(resumes) {
        listOf(ACCESS_FINE_LOCATION, ACCESS_COARSE_LOCATION).any { context.checkSelfPermission(it) == PERMISSION_GRANTED }
    }
}

/** A map that keeps a drag on it from the scrolling screen around it. */
@SuppressLint("ViewConstructor")
private class DraggedMap(context: Context, options: GoogleMapOptions) : MapView(context, options) {
    override fun dispatchTouchEvent(event: MotionEvent): Boolean {
        if (event.actionMasked == MotionEvent.ACTION_DOWN) parent?.requestDisallowInterceptTouchEvent(true)
        return super.dispatchTouchEvent(event)
    }
}
