import SNESKit
import CGtk
import Foundation

/// Everything inside: the picture and what changes on its way down, the
/// sound, and what's being copied.
@MainActor
enum ChipsWindow {
    enum Tab: String, CaseIterable { case raster = "Raster", sound = "Sound", copying = "DMA", everything = "The Rest" }
    private static var m: Machine { .shared }
    private static var d: DebuggerModel { m.debugger }

    static func make() -> Window { make(.raster) }
    static func make(_ tab: Tab) -> Window {
        let tabs = Tabs([(Tab.raster.rawValue, RasterView().widget), (Tab.sound.rawValue, sound()), (Tab.copying.rawValue, copying()), (Tab.everything.rawValue, everything())], selected: Tab.allCases.firstIndex(of: tab)!)
        let title = WindowTitle("Hardware")
        let w = toolWindow("Hardware", 1080, 740, header: HeaderBar(title: title).start(tabs.group), tabs.stack)
        w.minimumSize(width: 820, height: 480)
        w.track { title.subtitle = m.isOn ? m.paused ? "Paused" : "Running" : "The console’s off"; tabs.stack.isEnabled = m.isOn }
        d.watchers += 1
        d.wantsHardware += 1
        d.refresh()
        w.onDestroy { d.watchers -= 1; d.wantsHardware -= 1 }
        return w
    }

    /// The hardware, whenever there's more of it.
    private static func follow(_ w: Widget, _ show: @escaping @MainActor (JSON) -> Void) { w.track { _ = d.hardwareNumber; show(d.hardware) } }
    private static func page(_ w: Widget) -> Widget { ScrolledWindow(w.margin(20)) }

    /// The debugger's, at its side.
    static func little() -> Widget {
        let b = FactsView()
        let box = Box(.vertical, spacing: 16) {
            Button("All the Hardware…").action("app.hardware").align(horizontal: GTK_ALIGN_START)
            picture()
            Box(.vertical, spacing: 5) { Label("Sound", style: "heading").xalign(0); voices(compact: true) }
            b.box
        }
        follow(box) { b.show(interrupts($0)) }
        box.onMap { d.wantsHardware += 1; d.refresh() }
        box.onUnmap { d.wantsHardware -= 1 }
        return ScrolledWindow(box.margin(14), horizontal: GTK_POLICY_NEVER)
    }
    private static func everything() -> Widget {
        let rest = FactsView(), b = Box(.horizontal, spacing: 40) { picture().align(vertical: GTK_ALIGN_START); rest.box.align(vertical: GTK_ALIGN_START) }.homogeneous()
        follow(b) { rest.show(backgrounds($0) + interrupts($0)) }
        return page(b)
    }

    // MARK: Facts

    static func part(_ h: JSON, _ k: String) -> JSON { h[k] as? JSON ?? [:] }
    static func names(_ v: Any?) -> String { let l = v as? [String] ?? []; return l.isEmpty ? "none" : l.joined(separator: ", ") }
    static func yes(_ v: Any?) -> Bool { v as? Bool ?? false }

    private static func picture() -> Widget {
        let facts = FactsView()
        follow(facts.box) { h in
            let p = part(h, "picture"), m = part(p, "maths"), mosaic = part(p, "mosaic"), s = part(h, "sprites")
            let maths = names(m["layers"]) == "none" && !yes(m["backdrop"]) ? "none" : (yes(m["subtracts"]) ? "takes away " : "adds ") + (m["adds"] as? String ?? "") + (yes(m["halves"]) ? ", and halves" : "")
            let sizes = ["small", "large"].map { (s[$0] as? [Int] ?? []).map(String.init).joined(separator: "×") }.joined(separator: " and ")
            var rows: [(String, String)?] = [
                ("Mode", "\(p["mode"] ?? 0)" + (yes(p["hires"]) ? ", high resolution" : "") + (yes(p["interlaced"]) ? ", interlaced" : "")),
                ("Line, dot", "\(p["line"] ?? 0) of \(p["lines"] ?? 0), \(p["dot"] ?? 0)"),
                ("Frame", "\(p["frame"] ?? 0)"),
                ("Brightness", yes(p["forcedBlank"]) ? "blanked" : "\(p["brightness"] ?? 0) of 15"),
                ("Main screen", names(p["mainScreen"])),
                ("Sub screen", names(p["subScreen"])),
                ("Colour maths", maths)]
            if let n = mosaic["size"] as? Int, n > 1 { rows.append(("Mosaic", "\(n) dots, on \(names(mosaic["layers"]))")) }
            if let a = p["window1"] as? [Int], let b = p["window2"] as? [Int], a.count == 2, b.count == 2 { rows.append(("Windows", "\(a[0])–\(a[1]), \(b[0])–\(b[1])")) }
            rows.append(("Sprites", sizes + (yes(p["spritesOver"]) ? ", too many on a line" : "")))
            if let a = p["vramAddress"] as? Int { rows.append(("Video address", String(format: "$%04X", a))) }
            facts.show([Facts("The Picture", rows)])
        }
        return facts.box
    }
    static func backgrounds(_ h: JSON) -> [Facts?] {
        var all = (h["backgrounds"] as? [JSON] ?? []).map { b -> Facts? in
            let s = b["scroll"] as? [Int] ?? [0, 0], z = b["size"] as? [Int] ?? [0, 0], n = b["tileSize"] as? Int ?? 8
            return Facts("Background \(b["number"] ?? 0)", [
                ("Colours", "\(b["colours"] ?? 0)"),
                ("Map", String(format: "$%04X, %d×%d", b["map"] as? Int ?? 0, z[0], z[1])),
                ("Tiles", String(format: "$%04X, %d×%d", b["tiles"] as? Int ?? 0, n, n)),
                ("Scrolled", "\(s[0]), \(s[1])")])
        }
        if part(h, "picture")["mode"] as? Int == 7 {
            let m = part(h, "mode7")
            all.append(Facts("Mode 7", [
                ("A B C D", ["a", "b", "c", "d"].map { String(format: "%.2f", Double(m[$0] as? Int ?? 0) / 256) }.joined(separator: "  ")),
                ("About", "\(m["x"] ?? 0), \(m["y"] ?? 0)")]))
        }
        return all
    }
    static func interrupts(_ h: JSON) -> [Facts?] {
        let i = part(h, "interrupts")
        var all: [Facts?] = [
            Facts("Interrupts", [
                ("NMI", yes(i["nmi"]) ? "on" : "off"),
                ("IRQ", (i["irq"] as? String ?? "") + (yes(i["pending"]) ? ", waiting" : "")),
                ("At line, dot", "\(i["v"] ?? 0), \(i["h"] ?? 0)"),
                ("Fast ROM", yes(i["fastROM"]) ? "on" : "off")]),
            Facts("Controllers", (h["pads"] as? [JSON] ?? []).enumerated().map { n, p in ("Port \(n + 1), \(p["kind"] as? String ?? "")", names(p["buttons"])) }),
        ]
        if let c = h["coprocessor"] as? JSON { all.append(Facts(c["name"] as? String ?? "", [("Now", yes(c["running"]) ? "running" : "stopped"), ("At", "$" + hexa(u32(c["pc"])))])) }
        return all
    }

    // MARK: Switches

    /// Backgrounds and sprites, to take away and put back.
    static func layers() -> Widget {
        Box(.vertical, spacing: 5) {
            Label("Layers", style: "heading").xalign(0)
            Box(.horizontal, spacing: 5) {
                for (i, n) in ["BG1", "BG2", "BG3", "BG4", "Sprites"].enumerated() {
                    let l = Label(n, style: "caption-heading"), b = Button(child: l) { m.hide(layers: m.hiddenLayers ^ 1 << i) }
                    b.track { let off = m.hiddenLayers >> i & 1 == 1; l.setStyle("off", off); b.tooltip(off ? "Draw \(n) again" : "Don’t draw \(n)") }
                }
            }
        }
    }

    /// The eight voices, to look at and to silence.
    static func voices(compact: Bool) -> Widget {
        let row = Box(.horizontal, spacing: compact ? 5 : 14).homogeneous()
        var levels = [(Double, Bool)](repeating: (0, false), count: 8)
        let bars = (0..<8).map { n -> (area: DrawingArea, label: Label, button: Button) in
            let area = DrawingArea(width: compact ? 16 : 36, height: compact ? 40 : 120) { c, w, h in
                c.color(0.5, 0.5, 0.5, 0.2); c.roundedRectangle(0, 0, w, h, radius: 4); c.fill()
                let up = h * levels[n].0
                if up > 0 { if levels[n].1 { c.color(0.5, 0.5, 0.5) } else { c.paint(Paint(0.19, 0.82, 0.35)) }; c.roundedRectangle(0, h - up, w, up, radius: min(4, up / 2)); c.fill() }
            }
            let label = Label("\(n + 1)", style: "caption-heading")
            let b = Button(child: Box(.vertical, spacing: 3) { area; label }) { m.mute(voices: levels.enumerated().reduce(0) { $0 | ($1.element.1 ? 1 << $1.offset : 0) } ^ 1 << n) }.style("flat", "voice")
            row.append(b)
            return (area, label, b)
        }
        follow(row) { h in
            for (n, v) in (part(h, "sound")["voices"] as? [JSON] ?? []).prefix(8).enumerated() { levels[n] = (min(1, max(0, Double(v["level"] as? Int ?? 0) / 2047)), yes(v["muted"])) }
            for (n, b) in bars.enumerated() { b.area.queueDraw(); b.label.setStyle("off", levels[n].1); b.button.accessibleLabel("Voice \(n + 1)" + (levels[n].1 ? ", silenced" : "")) }
        }
        return Box(.vertical, spacing: 6) { Label("Click a voice to silence it.", style: "caption", "dim-label").xalign(0); row }
    }

    // MARK: Sound, and copying

    private static func number(_ v: JSON, _ k: String) -> Int { v[k] as? Int ?? 0 }
    private static func numbers(_ v: JSON, _ k: String) -> String { (v[k] as? [Int] ?? []).map(String.init).joined(separator: ", ") }
    private static func voice(_ i: Int, _ v: JSON) -> [String] {
        let a = v["adsr"] as? [Int] ?? [0, 0]
        let with = [yes(v["noise"]) ? "noise" : "", yes(v["echo"]) ? "echo" : "", yes(v["modulated"]) ? "modulation" : ""].filter { !$0.isEmpty }.joined(separator: ", ")
        return ["\(i + 1)", v["phase"] as? String ?? "", "\(Int(v["hz"] as? Double ?? 0)) Hz", String(format: "%d at $%04X", number(v, "sample"), number(v, "address")), numbers(v, "volume"), String(format: "$%02X $%02X", a[0], a[1]), with]
    }

    private static func sound() -> Widget {
        let table = WordTable(), all = FactsView(), ports = FactsView()
        let b = Box(.vertical, spacing: 18) {
            voices(compact: false)
            table.grid
            Box(.horizontal, spacing: 40) { all.box.align(vertical: GTK_ALIGN_START); ports.box.align(vertical: GTK_ALIGN_START) }.homogeneous()
        }
        follow(b) { h in
            let s = part(h, "sound"), bytes = { (k: String) in (s[k] as? [Int] ?? []).map { String(format: "%02X", $0) }.joined(separator: " ") }
            table.show([["Voice", "Now", "Pitch", "Sample", "Volume", "ADSR", "With"]] + (s["voices"] as? [JSON] ?? []).enumerated().map { voice($0, $1) })
            all.show([Facts("All Together", [
                ("Volume", numbers(s, "volume")),
                ("Echo", "\(numbers(s, "echoVolume")), after \(number(s, "echoMilliseconds")) ms"),
                ("Echo again", "\(number(s, "echoFeedback"))"),
                ("Echo’s filter", numbers(s, "filter")),
                ("Echo’s kept at", String(format: "$%04X", number(s, "echoAddress")))])])
            var rows: [(String, String)?] = [("To the sound processor", bytes("fromCPU")), ("From it", bytes("toCPU"))]
            for (n, t) in (s["timers"] as? [JSON] ?? []).enumerated() { rows.append(("Timer \(n)", yes(t["on"]) ? "every \(number(t, "target"))" : "off")) }
            ports.show([Facts("The Four Ports", rows)])
        }
        return page(b)
    }

    private static func copying() -> Widget {
        let channels = WordTable(), table = Table(), none = Label("Nothing", style: "dim-label").align(horizontal: GTK_ALIGN_CENTER, vertical: GTK_ALIGN_CENTER)
        var copies: [[String]] = []
        for (i, (t, w)) in [("When", 100), ("How much", 120), ("From", 120), ("To", 220)].enumerated() { table.column(t, expand: i == 3, width: Int32(w)) { copies[$0][i] } }
        let b = Box(.vertical, spacing: 20) {
            Box(.vertical, spacing: 6) { Label("Channels", style: "heading").xalign(0); channels.grid }
            Box(.vertical, spacing: 6) { Label("Copied Lately", style: "heading").xalign(0); Overlay(ScrolledWindow(table).expand()) { none } }
        }.margin(20)
        follow(b) { h in
            channels.show([["", "For", "To", "From", "How"]] + (h["dma"] as? [JSON] ?? []).enumerated().map { n, c -> [String] in
                let hdma = yes(c["hdma"])
                let how = "mode \(number(c, "mode"))" + (yes(c["toA"]) ? ", backwards" : "") + (yes(c["indirect"]) ? ", by pointers" : "") + (hdma ? ", \(number(c, "lines") & 127) lines to go" : "")
                return ["\(n)", hdma ? "HDMA, every line" : "copying", c["name"] as? String ?? "", "$" + hexa(u32(c["address"])), how]
            })
            let new = (h["copies"] as? [JSON] ?? []).map { c in ["line \(number(c, "line"))", "\(number(c, "count")) bytes", "$" + hexa(u32(c["address"])), "to " + (c["name"] as? String ?? "")] }
            none.isVisible = new.isEmpty
            if new != copies { copies = new; table.reload(count: new.count) }
        }
        return b
    }
}

/// What a write to the picture's registers changes.
private enum WriteKind: String, CaseIterable {
    case colour = "Colours", scroll = "Scrolling", mode7 = "Mode 7", window = "Windows", maths = "Colour maths", other = "The rest"
    init(_ r: Int) {
        self = switch r & 0xFF {
        case 0x21, 0x22: .colour
        case 0x0D...0x14: .scroll
        case 0x1A...0x20: .mode7
        case 0x23...0x2B, 0x2E, 0x2F: .window
        case 0x30...0x32: .maths
        default: .other
        }
    }
    var paint: Paint { switch self { case .colour: Paint(1, 0.85, 0.1); case .scroll: Ink.cyan; case .mode7: Paint(0.3, 0.85, 0.4); case .window: Ink.pink; case .maths: Paint(1, 0.6, 0.1); case .other: Paint(1, 1, 1) } }
}

/// The last frame, with a dot wherever a register was written.
@MainActor
private final class RasterView {
    struct Write: Equatable, Sendable { var line: Int, dot: Int, register: Int, name: String, value: Int, hdma: Bool }
    struct Shot: Sendable { var image: CGImage?, lines: Int, writes: [Write], total: Int }
    private var writes: [Write] = [], lines = 224, selected: Int?, strength = 1.0
    private let picture = DotView(), table = Table(), total = Label("", style: "caption", "dim-label").xalign(0).wrap()
    private(set) var widget: Widget!

    init() {
        picture.area.expand()
        picture.over = { [unowned self] c, x, y in
            let line = y * Double(picture.image?.height ?? lines) / Double(lines)
            // (Twice as many dots, in high resolution, are no wider.)
            let across = x * Double(picture.image?.width ?? 256) / 256
            for (i, w) in writes.enumerated() where w.line >= 1 && w.line <= lines {
                // (Those off the right-hand side are between the lines.)
                c.paint(WriteKind(w.register).paint, strength)
                c.circle(min(max(0, Double(w.dot - 22)), 256) * across, (Double(w.line) - 0.5) * line, radius: i == selected ? 6 : 2.5)
                c.fill()
            }
        }
        let key = WrapBox(spacing: 12)
        for k in WriteKind.allCases {
            key.append(Box(.horizontal, spacing: 5) { DrawingArea(width: 9, height: 9) { c, _, _ in c.color(0, 0, 0, 0.4); c.circle(4.5, 4.5, radius: 4.5); c.fill(); c.paint(k.paint); c.circle(4.5, 4.5, radius: 3.7); c.fill() }.align(vertical: GTK_ALIGN_CENTER); Label(k.rawValue, style: "caption") })
        }
        let dots = Scale(value: 1, range: 0...1, step: 0.05) { [unowned self] in strength = $0; picture.area.queueDraw() }.drawValue(false).size(width: 130).tooltip("Dots").accessibleLabel("Dots")
        table.column("Line, dot", width: 80) { [unowned self] in "\(writes[$0].line), \(writes[$0].dot)" }
        table.column("Register", expand: true) { [unowned self] in writes[$0].name }
        table.column("Value", width: 64, monospace: true) { [unowned self] in String(format: "$%02X", writes[$0].value) }
        table.column("By", width: 66) { [unowned self] in writes[$0].hdma ? "HDMA" : "" }
        table.onSelectionChanged { [unowned self] in selected = $0.first; picture.area.queueDraw() }
        let left = Box(.vertical) { picture.area.style("screen"); Box(.horizontal, spacing: 12) { key.expand(horizontal: true); dots }.margin(10) }
        let right = Box(.vertical) { Box(.vertical, spacing: 10) { ChipsWindow.layers(); total }.margin(12); ScrolledWindow(table).expand() }.size(width: 340)
        widget = Paned(.horizontal, start: left, end: right, position: 720).resizes(start: true, end: false).keep(self)
        poll(widget, { 200 }, { { s in
            let l = s.object("picture_log", ["max": 3000]), p = s.picture()
            let w = (l["changes"] as? [JSON] ?? []).map { w in Write(line: w["line"] as? Int ?? 0, dot: w["dot"] as? Int ?? 0, register: w["register"] as? Int ?? 0, name: w["name"] as? String ?? "", value: w["value"] as? Int ?? 0, hdma: w["hdma"] as? Bool ?? false) }
            return Shot(image: p.image, lines: p.lines, writes: w, total: l["total"] as? Int ?? w.count)
        } }) { [unowned self] (s: Shot) in
            total.text = "\(s.total) writes to the picture’s registers last frame"
            lines = s.lines
            if s.writes != writes { writes = s.writes; table.reload(count: writes.count) }
            if let i = s.image { picture.shape = 4 / 3 * Double(i.height) / Double(i.width) }
            picture.show(s.image)
        }
        widget.onUnmap { Machine.shared.host?.send { _ = try? $0.command("options", ["logPicture": false]) } }
    }
}
