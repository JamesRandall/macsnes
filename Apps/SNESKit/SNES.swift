import CSNES
import Foundation

public typealias JSON = [String: Any]

public struct SNESError: LocalizedError, Sendable {
    public let message: String
    public init(_ message: String) { self.message = message }
    public var errorDescription: String? { message }
}

public struct Picture: Sendable {
    /// 256 across, or 512 in high resolution; 224 or 239 down, or twice that interlaced.
    public var width = 256, height = 224
    /// RGBA, a byte each.
    public var pixels = [UInt32](repeating: 0xFF00_0000, count: 256 * 224)
    public var number: UInt64 = 0
    public var isPAL = false
    public init() {}

    /// Lines, whether or not they're interlaced.
    public var lines: Int { height > 300 ? height / 2 : height }
    /// Its shape on a television, whose dots weren't square.
    public var aspect: Double { 256 * (isPAL ? 11.0 / 8 : 8.0 / 7) / Double(lines) }
}

/// What a controller port has in it.
public enum PortDevice: UInt8, CaseIterable, Sendable, Codable, Identifiable {
    case none, pad, mouse
    public var id: Self { self }
    /// As the core calls it.
    public var word: String { ["none", "pad", "mouse"][Int(rawValue)] }
    public var name: String { ["Nothing", "Controller", "Mouse"][Int(rawValue)] }
}

/// A controller's buttons, as the core numbers them.
public struct PadButtons: OptionSet, Sendable, Hashable, Codable {
    public let rawValue: UInt16
    public init(rawValue: UInt16) { self.rawValue = rawValue }
    public static let names = ["b", "y", "select", "start", "up", "down", "left", "right", "a", "x", "l", "r"]
    public init?(name: String) {
        guard let i = Self.names.firstIndex(of: name.lowercased()) else { return nil }
        self.init(rawValue: 1 << UInt16(i))
    }
    public static let b = PadButtons(rawValue: 1), y = PadButtons(rawValue: 2), select = PadButtons(rawValue: 4), start = PadButtons(rawValue: 8)
    public static let up = PadButtons(rawValue: 0x10), down = PadButtons(rawValue: 0x20), left = PadButtons(rawValue: 0x40), right = PadButtons(rawValue: 0x80)
    public static let a = PadButtons(rawValue: 0x100), x = PadButtons(rawValue: 0x200), l = PadButtons(rawValue: 0x400), r = PadButtons(rawValue: 0x800)
    /// The mouse's two.
    public static let mouseLeft = PadButtons(rawValue: 1), mouseRight = PadButtons(rawValue: 2)
}

public struct PadState: Sendable, Equatable {
    public var kind = PortDevice.pad
    public var buttons: PadButtons = []
    /// How far a mouse has moved since last time.
    public var dx = 0, dy = 0
    public init(kind: PortDevice = .pad, buttons: PadButtons = [], dx: Int = 0, dy: Int = 0) {
        (self.kind, self.buttons, self.dx, self.dy) = (kind, buttons, dx, dy)
    }
}

/// A console with a cartridge in: the Rust core's session. Not thread-safe: use it from one thread at a time.
public final class SNES: @unchecked Sendable {
    public enum Stop: Int32 { case ran, frame, debugger }
    public static let soundRate = Double(SNES_SOUND_RATE)
    public static let thumbnailSize = (width: Int(SNES_THUMB_WIDTH), height: Int(SNES_THUMB_HEIGHT))
    public static let regions = ["auto", "ntsc", "pal"]

    private let s: OpaquePointer
    /// Its clocks, a second: they're what time's counted in.
    public let hz: Double
    public let refreshRate: Double

    /// A ROM, or a program's source, which is assembled.
    public init(path: String, region: String = "auto") throws {
        var error: UnsafeMutablePointer<CChar>?
        let json = String(decoding: try JSONSerialization.data(withJSONObject: ["path": path, "region": region]), as: UTF8.self)
        guard let made = snes_new(json, &error) else { throw SNESError(Self.take(error) ?? "The console couldn’t start.") }
        s = made
        hz = snes_hz(made)
        refreshRate = snes_refresh_rate(made)
    }

    deinit { snes_free(s) }

    private static func take(_ p: UnsafeMutablePointer<CChar>?) -> String? {
        guard let p else { return nil }
        defer { snes_string_free(p) }
        return String(cString: p)
    }

    public func run(clocks: UInt64) -> Stop { Stop(rawValue: snes_run(s, clocks)) ?? .ran }
    public var now: UInt64 { snes_now(s) }
    /// The program's stopped the processor for good.
    public var isCrashed: Bool { snes_crashed(s) }

    public func picture() -> Picture {
        var p = Picture(), w: UInt32 = 0, h: UInt32 = 0
        p.isPAL = refreshRate < 55
        guard let px = snes_frame(s, &w, &h, &p.number), w > 0, h > 0 else { return p }
        p.width = Int(w); p.height = Int(h)
        p.pixels = Array(UnsafeBufferPointer(start: px, count: p.width * p.height))
        return p
    }

    /// Video memory as a picture: "tiles", "map", "sprites", "sprite", "palette" or "screen".
    public func picture(of what: String, _ arguments: JSON = [:]) -> (width: Int, height: Int, pixels: [UInt32])? {
        guard let json = try? JSONSerialization.data(withJSONObject: arguments) else { return nil }
        var w: UInt32 = 0, h: UInt32 = 0, n = 0
        guard let p = snes_picture(s, what, String(decoding: json, as: UTF8.self), &w, &h, &n) else { return nil }
        defer { snes_bytes_free(p, n) }
        let px = [UInt32](unsafeUninitializedCapacity: n / 4) { b, count in
            memcpy(b.baseAddress!, p, n / 4 * 4)
            count = n / 4
        }
        return (Int(w), Int(h), px)
    }

    /// 32 kHz, left and right.
    public func takeAudio(_ buffer: inout [Int16]) -> Int {
        buffer.withUnsafeMutableBufferPointer { snes_audio(s, $0.baseAddress, $0.count) }
    }

    public func input(port: Int, _ p: PadState) {
        snes_input(s, UInt32(port), p.kind.rawValue, p.buttons.rawValue, Int16(clamping: p.dx), Int16(clamping: p.dy))
    }

    // MARK: Commands

    private static func command(_ s: OpaquePointer?, _ name: String, _ arguments: JSON) throws -> Any {
        let json = try JSONSerialization.data(withJSONObject: arguments)
        let reply = take(snes_command(s, name, String(decoding: json, as: UTF8.self))) ?? "{}"
        let r = try JSONSerialization.jsonObject(with: Data(reply.utf8)) as? JSON ?? [:]
        if let e = r["error"] as? String { throw SNESError(e) }
        return r["ok"] ?? NSNull()
    }

    @discardableResult
    public func command(_ name: String, _ arguments: JSON = [:]) throws -> Any { try Self.command(s, name, arguments) }
    public func object(_ name: String, _ arguments: JSON = [:]) -> JSON { (try? command(name, arguments)) as? JSON ?? [:] }
    public func list(_ name: String, _ arguments: JSON = [:]) -> [JSON] { (try? command(name, arguments)) as? [JSON] ?? [] }
    /// The few commands that don't need a console: "look", "build", "buttons".
    @discardableResult
    public static func command(_ name: String, _ arguments: JSON = [:]) throws -> Any { try command(nil, name, arguments) }

    /// Memory as the processor sees it, but without setting anything off.
    public func peek(_ address: UInt32, _ count: Int) -> [UInt8] {
        var b = [UInt8](repeating: 0, count: count)
        snes_peek(s, address, &b, count)
        return b
    }
    @discardableResult
    public func poke(_ address: UInt32, _ bytes: [UInt8]) -> Bool { snes_poke(s, address, bytes, bytes.count) }

    // MARK: States, and what the cartridge keeps

    private func data(_ get: (UnsafeMutablePointer<Int>) -> UnsafeMutablePointer<UInt8>?) -> Data {
        var n = 0
        guard let p = get(&n) else { return Data() }
        defer { snes_bytes_free(p, n) }
        return Data(bytes: p, count: n)
    }
    public func saveState() -> Data { data { snes_save_state(s, $0) } }
    public func loadState(_ d: Data) throws {
        let e = d.withUnsafeBytes { snes_load_state(s, $0.bindMemory(to: UInt8.self).baseAddress, $0.count) }
        if let e = Self.take(e) { throw SNESError(e) }
    }
    /// The cartridge's own memory: empty if it hasn't any.
    public var ram: Data { data { snes_ram(s, $0) } }
    @discardableResult
    public func loadRAM(_ d: Data) -> Bool {
        d.withUnsafeBytes { snes_load_ram(s, $0.bindMemory(to: UInt8.self).baseAddress, $0.count) }
    }

    public func thumbnail(_ index: Int) -> (at: UInt64, pixels: [UInt32]) {
        var p = [UInt32](repeating: 0, count: Self.thumbnailSize.width * Self.thumbnailSize.height)
        return (snes_thumbnail(s, index, &p), p)
    }
}
