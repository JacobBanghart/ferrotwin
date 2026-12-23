// A map by name, Apple's: `Native("TwinMap", map: "nearby", height: 320, label: "Places near you")`. Its
// pins, camera and selection come from Rust (ferrotwin_maps::set_markers, show, select), keyed by
// `map`.

import MapKit
import SwiftUI

struct TwinMap: View {
    let map: String
    var height: Double = 320
    let label: String

    var body: some View {
        GeometryReader { space in
            // Without a size there's no camera to work out.
            if space.size.width > 0, space.size.height > 0 {
                ShownMap(store: .named(map), size: space.size)
                    .id(map)
            }
        }
        .frame(maxWidth: .infinity, minHeight: height, maxHeight: height)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(label)
    }
}

private struct ShownMap: View {
    let store: MapStore
    let size: CGSize
    @State private var position: MapCameraPosition
    /// The app's last move this view has shown.
    @State private var moveId: UInt64

    init(store: MapStore, size: CGSize) {
        self.store = store
        self.size = size
        _moveId = State(initialValue: store.state.moveId)
        _position = State(initialValue: Self.position(store.map, size) ?? .automatic)
    }

    var body: some View {
        // Not to tilt it: how much ground is across would have no one answer.
        Map(position: $position, interactionModes: [.pan, .zoom, .rotate], selection: Binding(get: { store.state.selected }, set: { store.select($0) })) {
            ForEach(store.state.markers, id: \.id) { marker in
                Marker(coordinate: CLLocationCoordinate2D(latitude: marker.latitude, longitude: marker.longitude)) {
                    Text(marker.title)
                    if let subtitle = marker.subtitle { Text(subtitle) }
                }
                .tag(marker.id)
            }
            // Never asks for the permission, and shows nothing without it.
            if store.state.userLocation { UserAnnotation() }
        }
        .onMapCameraChange(frequency: .onEnd) { seen in
            guard position.positionedByUser else { return }
            // What it says is the box around the view, north up: wider than the view when it's turned.
            let turned = seen.camera.heading * .pi / 180
            let box = size.width * abs(cos(turned)) + size.height * abs(sin(turned))
            let world = seen.rect.width / box * min(size.width, size.height) / MKMapRect.world.width
            let center = seen.camera.centerCoordinate
            mapsCameraMoved(map: store.map, frame: MapsFrame(latitude: center.latitude, longitude: center.longitude, world: world), moveId: moveId)
        }
        .onChange(of: store.state.moveId, initial: true) { move() }
        // Another size is another view: it opens there.
        .onChange(of: size) { if let next = Self.position(store.map, size) { position = next } }
    }

    private func move() {
        guard store.state.moveId != moveId else { return }
        moveId = store.state.moveId
        guard let next = Self.position(store.map, size) else { return }
        withAnimation { position = next }
    }

    /// Where the camera goes in a view this size; nil while there's nothing to show.
    private static func position(_ map: String, _ size: CGSize) -> MapCameraPosition? {
        guard let frame = mapsFrame(map: map, width: size.width, height: size.height) else { return nil }
        // A square, which MapKit fits to the shorter side.
        let side = frame.world * MKMapRect.world.width
        let center = MKMapPoint(CLLocationCoordinate2D(latitude: frame.latitude, longitude: frame.longitude))
        return .rect(MKMapRect(x: center.x - side / 2, y: center.y - side / 2, width: side, height: side))
    }
}
