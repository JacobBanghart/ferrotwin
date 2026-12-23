// ferrotwin-maps on iOS. Rust keeps what each map shows; a store by its name holds what its views
// (TwinMap.swift) show of it, read again when Rust says it changed.

import Foundation
import Observation

final class TwinMaps: MapsPlatform, @unchecked Sendable {
    /// The maps to read again: several changes in one action are one reading.
    private var waiting: Set<String> = []
    private let lock = NSLock()

    static func install() {
        installMapsPlatform(platform: TwinMaps())
    }

    func changed(map: String) {
        guard lock.withLock({ waiting.insert(map).inserted }) else { return }
        DispatchQueue.main.async {
            _ = self.lock.withLock { self.waiting.remove(map) }
            MainActor.assumeIsolated { MapStore.stores[map]?.read() }
        }
    }
}

@MainActor
@Observable
final class MapStore {
    fileprivate static var stores: [String: MapStore] = [:]

    static func named(_ map: String) -> MapStore {
        if let known = stores[map] { return known }
        let store = MapStore(map)
        stores[map] = store
        return store
    }

    let map: String
    private(set) var state: MapsState

    private init(_ map: String) {
        self.map = map
        state = mapsState(map: map)
    }

    func read() {
        let now = mapsState(map: map)
        if now != state { state = now }
    }

    func select(_ id: String?) {
        mapsSelected(map: map, id: id)
        read()
    }
}
