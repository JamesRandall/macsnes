import AppKit
import Carbon.HIToolbox
import GameController
import SNESKit

/// What a key does.
enum KeyAction: String, CaseIterable, Identifiable, Codable {
    case up, down, left, right, b, a, y, x, l, r, start, select
    var id: String { rawValue }
    var button: PadButtons { PadButtons(name: rawValue)! }
    var name: String {
        switch self {
        case .up, .down, .left, .right: "D-pad \(rawValue)"
        case .start, .select: rawValue.capitalized
        default: rawValue.uppercased()
        }
    }

    /// Where they are on the pad: B at the bottom, A on the right.
    static let standard: [UInt16: KeyAction] = {
        let l: [(Int, KeyAction)] = [
            (kVK_UpArrow, .up), (kVK_DownArrow, .down), (kVK_LeftArrow, .left), (kVK_RightArrow, .right), (kVK_ANSI_X, .b), (kVK_ANSI_C, .a),
            (kVK_ANSI_Z, .y), (kVK_ANSI_S, .x), (kVK_ANSI_A, .l), (kVK_ANSI_D, .r), (kVK_Return, .start), (kVK_Space, .select),
        ]
        return Dictionary(uniqueKeysWithValues: l.map { (UInt16($0.0), $0.1) })
    }()

    static func load() -> [UInt16: KeyAction] {
        guard let d = AppSettings.store.data(forKey: "keyMap"), let m = try? JSONDecoder().decode([UInt16: KeyAction].self, from: d) else { return standard }
        return m
    }
    static func save(_ m: [UInt16: KeyAction]) { AppSettings.store.set(try? JSONEncoder().encode(m), forKey: "keyMap") }

    static func keyName(_ code: UInt16) -> String {
        let named: [Int: String] = [
            kVK_UpArrow: "↑", kVK_DownArrow: "↓", kVK_LeftArrow: "←", kVK_RightArrow: "→", kVK_Return: "Return", kVK_Space: "Space", kVK_Tab: "Tab",
            kVK_Delete: "Delete", kVK_Escape: "Esc", kVK_Shift: "Shift", kVK_RightShift: "Right Shift", kVK_Control: "Control", kVK_Option: "Option",
            kVK_RightOption: "Right Option", kVK_ANSI_KeypadEnter: "Enter",
        ]
        if let n = named[Int(code)] { return n }
        guard let source = TISCopyCurrentASCIICapableKeyboardLayoutInputSource()?.takeRetainedValue(),
              let p = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData) else { return "Key \(code)" }
        let data = Unmanaged<CFData>.fromOpaque(p).takeUnretainedValue() as Data
        var dead: UInt32 = 0, n = 0, chars = [UniChar](repeating: 0, count: 4)
        data.withUnsafeBytes {
            _ = UCKeyTranslate($0.bindMemory(to: UCKeyboardLayout.self).baseAddress!, code, UInt16(kUCKeyActionDisplay), 0, UInt32(LMGetKbdType()),
                               OptionBits(kUCKeyTranslateNoDeadKeysBit), &dead, 4, &n, &chars)
        }
        let s = String(utf16CodeUnits: chars, count: n).uppercased()
        return s.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "Key \(code)" : s
    }
}

/// The keyboard and the Mac's game controllers, as the console's two pads.
@MainActor
final class InputCenter {
    static let shared = InputCenter()
    private var keys: Set<UInt16> = []
    private weak var host: EmulatorHost?
    private(set) var controllers: [GCController] = []
    private var mouseButtons: PadButtons = []

    private init() {
        for n in [Notification.Name.GCControllerDidConnect, .GCControllerDidDisconnect] {
            NotificationCenter.default.addObserver(forName: n, object: nil, queue: .main) { _ in MainActor.assumeIsolated { InputCenter.shared.refresh() } }
        }
        refresh()
    }

    func attach(_ h: EmulatorHost?) { host = h; update() }

    private func refresh() {
        controllers = GCController.controllers().filter { $0.extendedGamepad != nil }
        for c in controllers {
            c.extendedGamepad?.valueChangedHandler = { _, _ in MainActor.assumeIsolated { InputCenter.shared.update() } }
        }
        update()
    }

    func key(_ code: UInt16, down: Bool) -> Bool {
        guard AppSettings.shared.keyMap[code] != nil else { return false }
        if down { keys.insert(code) } else { keys.remove(code) }
        update()
        return true
    }
    func releaseKeys() { keys.removeAll(); mouseButtons = []; update() }

    // The mouse, for whichever port has one.
    var hasMouse: Bool { AppSettings.shared.ports.contains(.mouse) }
    func mouse(_ b: PadButtons, down: Bool) {
        if down { mouseButtons.insert(b) } else { mouseButtons.remove(b) }
        update()
    }
    func mouseMoved(dx: Double, dy: Double) {
        guard let port = AppSettings.shared.ports.firstIndex(of: .mouse) else { return }
        let s = AppSettings.shared.mouseSpeed
        host?.moveMouse(port, dx: dx * s, dy: dy * s)
    }

    func update() {
        let s = AppSettings.shared
        // The first controller's for the first port with a pad in, along with the keyboard.
        var n = 0
        for port in 0..<2 {
            var p = PadState(kind: s.ports[port])
            switch p.kind {
            case .none: break
            case .mouse: p.buttons = mouseButtons
            case .pad:
                if n == 0 { for k in keys { if let a = s.keyMap[k] { p.buttons.insert(a.button) } } }
                if controllers.indices.contains(n), let g = controllers[n].extendedGamepad { read(g, &p) }
                n += 1
            }
            host?.setInput(port, p)
        }
    }

    private func read(_ g: GCExtendedGamepad, _ p: inout PadState) {
        // By where they are, and not what they're called.
        let buttons: [(GCControllerButtonInput?, PadButtons)] = [
            (g.buttonA, .b), (g.buttonB, .a), (g.buttonX, .y), (g.buttonY, .x), (g.leftShoulder, .l), (g.rightShoulder, .r), (g.leftTrigger, .l), (g.rightTrigger, .r),
            (g.buttonMenu, .start), (g.buttonOptions, .select), (g.dpad.up, .up), (g.dpad.down, .down), (g.dpad.left, .left), (g.dpad.right, .right),
        ]
        for (b, x) in buttons where b?.isPressed == true { p.buttons.insert(x) }
        let l = g.leftThumbstick
        if l.xAxis.value < -0.5 { p.buttons.insert(.left) }
        if l.xAxis.value > 0.5 { p.buttons.insert(.right) }
        if l.yAxis.value > 0.5 { p.buttons.insert(.up) }
        if l.yAxis.value < -0.5 { p.buttons.insert(.down) }
    }
}
