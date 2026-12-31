import Foundation
import Observation
import SNESKit

/// What Settings remembers.
@MainActor @Observable
final class AppSettings {
    static let shared = AppSettings()
    /// Self-tests keep their settings (and files) apart from the user's.
    nonisolated static let selfTestFolder: URL? = ProcessInfo.processInfo.environment["MACSNES_SELFTEST"].map { URL(fileURLWithPath: $0) }
    nonisolated static var isSelfTest: Bool { selfTestFolder != nil }
    nonisolated(unsafe) static let store: UserDefaults = {
        #if os(Linux)
        guard isSelfTest else { return KeptDefaults(suiteName: nil)! }
        #else
        guard isSelfTest else { return .standard }
        #endif
        let d = UserDefaults(suiteName: "com.accidentalfish.macsnes.selftest")!
        d.removePersistentDomain(forName: "com.accidentalfish.macsnes.selftest")
        return d
    }()
    /// Application Support/MacSNES.
    nonisolated static let folder: URL = {
        let base = selfTestFolder?.appendingPathComponent("Support")
            ?? URL.applicationSupportDirectory.appendingPathComponent("MacSNES")
        try? FileManager.default.createDirectory(at: base, withIntermediateDirectories: true)
        return base
    }()
    nonisolated static func folder(_ name: String) -> URL {
        let u = folder.appendingPathComponent(name)
        try? FileManager.default.createDirectory(at: u, withIntermediateDirectories: true)
        return u
    }

    private static func get<T>(_ key: String, _ or: T) -> T { store.object(forKey: key) as? T ?? or }
    private static func set(_ key: String, _ v: Any?) { store.set(v, forKey: key) }

    var displayStyle = DisplayStyle(rawValue: get("displayStyle", "")) ?? .crt { didSet { Self.set("displayStyle", displayStyle.rawValue) } }
    /// Dots as wide as they're tall, and not as a television has them.
    var squarePixels = get("squarePixels", false) { didSet { Self.set("squarePixels", squarePixels) } }
    var volume = get("volume", 0.8) { didSet { Self.set("volume", volume) } }
    var muted = get("muted", false) { didSet { Self.set("muted", muted) } }
    /// Which console: "auto" goes by the cartridge.
    var region = get("region", "auto") { didSet { Self.set("region", region) } }
    var rewindEnabled = get("rewind", true) { didSet { Self.set("rewind", rewindEnabled) } }
    var pauseInBackground = get("pauseInBackground", false) { didSet { Self.set("pauseInBackground", pauseInBackground) } }
    var servesAgents = get("servesAgents", true) { didSet { Self.set("servesAgents", servesAgents) } }
    var ports: [PortDevice] = [PortDevice(rawValue: UInt8(get("port0", 1))) ?? .pad, PortDevice(rawValue: UInt8(get("port1", 1))) ?? .pad] {
        didSet { Self.set("port0", Int(ports[0].rawValue)); Self.set("port1", Int(ports[1].rawValue)) }
    }
    var mouseSpeed = get("mouseSpeed", 1.0) { didSet { Self.set("mouseSpeed", mouseSpeed) } }
    var recentGames: [String] = get("recentGames", []) { didSet { Self.set("recentGames", recentGames) } }
    var keyMap: [UInt16: KeyAction] = KeyAction.load() { didSet { KeyAction.save(keyMap) } }

    func remember(_ game: URL) {
        recentGames = Array(([game.path] + recentGames.filter { $0 != game.path }).prefix(12))
    }

    /// Something that comes with the app: in its Resources, or in the source tree's.
    nonisolated static func resource(_ name: String) -> URL? {
        #if os(Linux)
        Files.shared(name, source: "resources/" + name)
        #else
        [Bundle.main.resourceURL, URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../../resources").standardized]
            .compactMap { $0?.appendingPathComponent(name) }.first { FileManager.default.fileExists(atPath: $0.path) }
        #endif
    }
}

enum DisplayStyle: String, CaseIterable, Identifiable {
    case sharp, smooth, crt
    var id: Self { self }
    var name: String {
        switch self {
        case .sharp: "Sharp Pixels"
        case .smooth: "Smooth"
        case .crt: "CRT"
        }
    }
}
