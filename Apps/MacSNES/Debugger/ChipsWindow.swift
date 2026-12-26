import SNESKit
import SwiftUI

/// Everything inside: the picture and what changes on its way down, the
/// sound, and what's being copied.
struct ChipsWindow: View {
    enum Tab: String, CaseIterable, Identifiable { case raster = "Raster", sound = "Sound", copying = "DMA", everything = "The Rest"; var id: Self { self } }
    @State private var machine = Machine.shared
    @State private var tab: Tab
    init(tab: Tab = .raster) { _tab = State(initialValue: tab) }
    private var d: DebuggerModel { machine.debugger }

    var body: some View {
        let _ = d.hardwareNumber
        Group {
            switch tab {
            case .raster: RasterView(h: d.hardware)
            case .sound: SoundView(h: d.hardware)
            case .copying: CopyingView(h: d.hardware)
            case .everything:
                ScrollView { HStack(alignment: .top, spacing: 40) { PictureRows(h: d.hardware); VStack(alignment: .leading, spacing: 16) { BackgroundRows(h: d.hardware); InterruptRows(h: d.hardware) } }.padding(20) }
            }
        }
        .frame(minWidth: 760, maxWidth: .infinity, minHeight: 480, maxHeight: .infinity)
        .navigationTitle("Hardware")
        .navigationSubtitle(machine.isOn ? machine.paused ? "Paused" : "Running" : "The console’s off")
        .toolbar { ToolbarItem(placement: .principal) { Picker("Show", selection: $tab) { ForEach(Tab.allCases) { Text($0.rawValue).tag($0) } }.pickerStyle(.segmented) } }
        .onAppear { d.watchers += 1; d.wantsHardware += 1; d.refresh() }
        .onDisappear { d.watchers -= 1; d.wantsHardware -= 1 }
        .disabled(!machine.isOn)
    }
}

/// Asks for something again and again, while it's looked at.
struct Polling<T: Sendable>: ViewModifier {
    let every: Duration
    let ask: @Sendable (SNES) throws -> T
    let take: (T) -> Void
    func body(content: Content) -> some View {
        content.task(id: Machine.shared.consoles) {
            while !Task.isCancelled {
                if let v = try? await Machine.shared.host?.answer(ask), !Task.isCancelled { take(v) }
                try? await Task.sleep(for: every)
            }
        }
    }
}
extension View {
    func polling<T: Sendable>(_ every: Duration, _ ask: @escaping @Sendable (SNES) throws -> T, _ take: @escaping (T) -> Void) -> some View { modifier(Polling(every: every, ask: ask, take: take)) }
}

private func part(_ h: JSON, _ k: String) -> JSON { h[k] as? JSON ?? [:] }
private func names(_ v: Any?) -> String { let l = v as? [String] ?? []; return l.isEmpty ? "none" : l.joined(separator: ", ") }
private func yes(_ v: Any?) -> Bool { v as? Bool ?? false }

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
    var colour: Color { switch self { case .colour: .yellow; case .scroll: .cyan; case .mode7: .green; case .window: .pink; case .maths: .orange; case .other: .white } }
}

/// The last frame, with a dot wherever a register was written.
private struct RasterView: View {
    let h: JSON
    struct Write: Identifiable, Sendable { var id: Int, line: Int, dot: Int, register: Int, name: String, value: Int, hdma: Bool }
    struct Shot: Sendable { var image: CGImage?, lines: Int, writes: [Write], total: Int }
    @State private var shot: Shot?
    @State private var dots = 1.0
    @State private var selection: Int?
    var body: some View {
        HSplitView {
            VStack(spacing: 0) {
                GeometryReader { g in
                    ZStack(alignment: .topLeading) {
                        if let s = shot, let i = s.image {
                            Image(decorative: i, scale: 1).resizable().interpolation(.none)
                            Canvas { c, size in
                                let (x, y) = (size.width / 256, size.height / Double(s.lines))
                                for w in s.writes where w.line >= 1 && w.line <= s.lines {
                                    // (Those off the right-hand side are between the lines.)
                                    let r = w.id == selection ? 6.0 : 2.5, px = min(max(0, Double(w.dot - 22)), 256) * x - r
                                    c.fill(Path(ellipseIn: CGRect(x: px, y: (Double(w.line) - 0.5) * y - r, width: r * 2, height: r * 2)), with: .color(WriteKind(w.register).colour))
                                }
                            }.opacity(dots)
                        }
                    }.frame(width: g.size.width, height: g.size.height)
                }.aspectRatio(4 / 3, contentMode: .fit).frame(maxWidth: .infinity, maxHeight: .infinity).background(.black)
                HStack {
                    ForEach(WriteKind.allCases, id: \.self) { k in Label { Text(k.rawValue) } icon: { Circle().fill(k.colour).frame(width: 9, height: 9) }.font(.caption) }
                    Spacer()
                    Slider(value: $dots, in: 0...1) { Text("Dots") }.frame(width: 150)
                }.padding(10)
            }.frame(minWidth: 460, maxWidth: .infinity)
            VStack(alignment: .leading, spacing: 0) {
                VStack(alignment: .leading, spacing: 10) {
                    LayerSwitches()
                    Text("\(shot?.total ?? 0) writes to the picture’s registers last frame").font(.caption).foregroundStyle(.secondary)
                }.padding(12)
                Table(shot?.writes ?? [], selection: $selection) {
                    TableColumn("Line, dot") { w in Text("\(w.line), \(w.dot)").monospacedDigit() }.width(70)
                    TableColumn("Register") { w in Text(w.name) }.width(80)
                    TableColumn("Value") { w in Text(String(format: "$%02X", w.value)).monospaced() }.width(44)
                    TableColumn("By") { w in Text(w.hdma ? "HDMA" : "").foregroundStyle(.secondary) }.width(44)
                }
            }.frame(minWidth: 280, idealWidth: 310, maxWidth: 380)
        }
        .polling(.milliseconds(200), { s in
            let l = s.object("picture_log", ["max": 3000]), p = s.picture()
            let w = (l["changes"] as? [JSON] ?? []).enumerated().map { i, w in
                Write(id: i, line: w["line"] as? Int ?? 0, dot: w["dot"] as? Int ?? 0, register: w["register"] as? Int ?? 0, name: w["name"] as? String ?? "", value: w["value"] as? Int ?? 0, hdma: w["hdma"] as? Bool ?? false)
            }
            return Shot(image: p.image, lines: p.lines, writes: w, total: l["total"] as? Int ?? w.count)
        }, { shot = $0 })
        .onDisappear { Machine.shared.host?.send { _ = try? $0.command("options", ["logPicture": false]) } }
    }
}

/// Backgrounds and sprites, to take away and put back.
struct LayerSwitches: View {
    @State private var machine = Machine.shared
    var body: some View {
        ChipGroup("Layers") {
            HStack(spacing: 5) {
                ForEach(Array(["BG1", "BG2", "BG3", "BG4", "Sprites"].enumerated()), id: \.offset) { i, n in
                    let off = machine.hiddenLayers >> i & 1 == 1
                    Button { machine.hide(layers: machine.hiddenLayers ^ 1 << i) } label: { Text(n).font(.caption.bold()).strikethrough(off).foregroundStyle(off ? .red : .primary).padding(.horizontal, 6).padding(.vertical, 4).background(.quaternary, in: RoundedRectangle(cornerRadius: 5)) }
                        .buttonStyle(.plain).help(off ? "Draw \(n) again" : "Don’t draw \(n)")
                }
            }
        }
    }
}

struct PictureRows: View {
    let h: JSON
    var body: some View {
        let p = part(h, "picture"), m = part(p, "maths"), mosaic = part(p, "mosaic"), s = part(h, "sprites")
        ChipGroup("The Picture") {
            ChipRow("Mode", "\(p["mode"] ?? 0)\(yes(p["hires"]) ? ", high resolution" : "")\(yes(p["interlaced"]) ? ", interlaced" : "")")
            ChipRow("Line, dot", "\(p["line"] ?? 0) of \(p["lines"] ?? 0), \(p["dot"] ?? 0)")
            ChipRow("Frame", "\(p["frame"] ?? 0)")
            ChipRow("Brightness", yes(p["forcedBlank"]) ? "blanked" : "\(p["brightness"] ?? 0) of 15")
            ChipRow("Main screen", names(p["mainScreen"]))
            ChipRow("Sub screen", names(p["subScreen"]))
            ChipRow("Colour maths", names(m["layers"]) == "none" && !yes(m["backdrop"]) ? "none" : "\(yes(m["subtracts"]) ? "takes away" : "adds") \(m["adds"] ?? "")\(yes(m["halves"]) ? ", and halves" : "")")
            if let n = mosaic["size"] as? Int, n > 1 { ChipRow("Mosaic", "\(n) dots, on \(names(mosaic["layers"]))") }
            if let a = p["window1"] as? [Int], let b = p["window2"] as? [Int], a.count == 2, b.count == 2 { ChipRow("Windows", "\(a[0])–\(a[1]), \(b[0])–\(b[1])") }
            ChipRow("Sprites", "\((s["small"] as? [Int] ?? []).map(String.init).joined(separator: "×")) and \((s["large"] as? [Int] ?? []).map(String.init).joined(separator: "×"))\(yes(p["spritesOver"]) ? ", too many on a line" : "")")
            if let a = p["vramAddress"] as? Int { ChipRow("Video address", String(format: "$%04X", a)) }
        }
    }
}

private struct BackgroundRows: View {
    let h: JSON
    var body: some View {
        ForEach(Array((h["backgrounds"] as? [JSON] ?? []).enumerated()), id: \.offset) { _, b in
            let s = b["scroll"] as? [Int] ?? [0, 0], z = b["size"] as? [Int] ?? [0, 0]
            ChipGroup("Background \(b["number"] ?? 0)") {
                ChipRow("Colours", "\(b["colours"] ?? 0)")
                ChipRow("Map", String(format: "$%04X, %d×%d", b["map"] as? Int ?? 0, z[0], z[1]))
                ChipRow("Tiles", String(format: "$%04X, %d×%d", b["tiles"] as? Int ?? 0, b["tileSize"] as? Int ?? 8, b["tileSize"] as? Int ?? 8))
                ChipRow("Scrolled", "\(s[0]), \(s[1])")
            }
        }
        if part(h, "picture")["mode"] as? Int == 7 {
            let m = part(h, "mode7")
            ChipGroup("Mode 7") {
                ChipRow("A B C D", ["a", "b", "c", "d"].map { (Double(m[$0] as? Int ?? 0) / 256).formatted(.number.precision(.fractionLength(2))) }.joined(separator: "  "))
                ChipRow("About", "\(m["x"] ?? 0), \(m["y"] ?? 0)")
            }
        }
    }
}

struct InterruptRows: View {
    let h: JSON
    var body: some View {
        let i = part(h, "interrupts")
        ChipGroup("Interrupts") {
            ChipRow("NMI", yes(i["nmi"]) ? "on" : "off")
            ChipRow("IRQ", "\(i["irq"] ?? "")\(yes(i["pending"]) ? ", waiting" : "")")
            ChipRow("At line, dot", "\(i["v"] ?? 0), \(i["h"] ?? 0)")
            ChipRow("Fast ROM", yes(i["fastROM"]) ? "on" : "off")
        }
        ChipGroup("Controllers") {
            ForEach(Array((h["pads"] as? [JSON] ?? []).enumerated()), id: \.offset) { n, p in ChipRow("Port \(n + 1), \(p["kind"] ?? "")", names(p["buttons"])) }
        }
        if let c = h["coprocessor"] as? JSON { ChipGroup("\(c["name"] ?? "")") { ChipRow("Now", yes(c["running"]) ? "running" : "stopped"); ChipRow("At", "$" + hexa(u32(c["pc"]))) } }
    }
}

/// The eight voices, to look at and to silence.
struct VoicesView: View {
    let h: JSON
    var compact = false
    var body: some View {
        let l = part(h, "sound")["voices"] as? [JSON] ?? []
        Text("Click a voice to silence it.").font(.caption).foregroundStyle(.secondary)
        HStack(spacing: compact ? 5 : 14) {
            ForEach(Array(l.enumerated()), id: \.offset) { n, v in
                let muted = yes(v["muted"]), level = Double(v["level"] as? Int ?? 0) / 2047
                Button { Machine.shared.mute(voices: l.enumerated().reduce(0) { $0 | (yes($1.element["muted"]) ? 1 << $1.offset : 0) } ^ 1 << n) } label: {
                    VStack(spacing: 3) {
                        ZStack(alignment: .bottom) {
                            RoundedRectangle(cornerRadius: 4).fill(.quaternary)
                            RoundedRectangle(cornerRadius: 4).fill(muted ? Color.gray : .green).frame(height: (compact ? 40 : 120) * min(1, max(0, level)))
                        }.frame(height: compact ? 40 : 120)
                        Text("\(n + 1)").font(.caption.bold()).strikethrough(muted).foregroundStyle(muted ? .red : .primary)
                    }.contentShape(Rectangle())
                }.buttonStyle(.plain).accessibilityLabel("Voice \(n + 1)\(muted ? ", silenced" : "")")
            }
        }
    }
}

private struct SoundView: View {
    let h: JSON
    struct Voice: Identifiable { var id: Int, d: JSON }
    var body: some View {
        let s = part(h, "sound"), pair = { (k: String) in (s[k] as? [Int] ?? []).map(String.init).joined(separator: ", ") }
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                VoicesView(h: h)
                Grid(alignment: .leading, horizontalSpacing: 18, verticalSpacing: 5) {
                    GridRow { ForEach(["Voice", "Now", "Pitch", "Sample", "Volume", "ADSR", "With"], id: \.self) { Text($0).foregroundStyle(.secondary) } }
                    Divider()
                    ForEach((s["voices"] as? [JSON] ?? []).enumerated().map { Voice(id: $0, d: $1) }) { v in
                        let a = v.d["adsr"] as? [Int] ?? [0, 0]
                        GridRow {
                            Text("\(v.id + 1)")
                            Text(v.d["phase"] as? String ?? "")
                            Text("\(Int(v.d["hz"] as? Double ?? 0)) Hz").monospacedDigit()
                            Text(String(format: "%d at $%04X", v.d["sample"] as? Int ?? 0, v.d["address"] as? Int ?? 0)).monospacedDigit()
                            Text((v.d["volume"] as? [Int] ?? []).map(String.init).joined(separator: ", ")).monospacedDigit()
                            Text(String(format: "$%02X $%02X", a[0], a[1])).monospaced()
                            Text([yes(v.d["noise"]) ? "noise" : "", yes(v.d["echo"]) ? "echo" : "", yes(v.d["modulated"]) ? "modulation" : ""].filter { !$0.isEmpty }.joined(separator: ", "))
                        }.font(.callout)
                    }
                }
                HStack(alignment: .top, spacing: 40) {
                    ChipGroup("All Together") {
                        ChipRow("Volume", pair("volume"))
                        ChipRow("Echo", "\(pair("echoVolume")), after \(s["echoMilliseconds"] ?? 0) ms")
                        ChipRow("Echo again", "\(s["echoFeedback"] ?? 0)")
                        ChipRow("Echo’s filter", pair("filter"))
                        ChipRow("Echo’s kept at", String(format: "$%04X", s["echoAddress"] as? Int ?? 0))
                    }
                    ChipGroup("The Four Ports") {
                        ChipRow("To the sound processor", (s["fromCPU"] as? [Int] ?? []).map { String(format: "%02X", $0) }.joined(separator: " "))
                        ChipRow("From it", (s["toCPU"] as? [Int] ?? []).map { String(format: "%02X", $0) }.joined(separator: " "))
                        ForEach(Array((s["timers"] as? [JSON] ?? []).enumerated()), id: \.offset) { n, t in ChipRow("Timer \(n)", yes(t["on"]) ? "every \(t["target"] ?? 0)" : "off") }
                    }
                }
            }.padding(20)
        }
    }
}

private struct CopyingView: View {
    let h: JSON
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                ChipGroup("Channels") {
                    Grid(alignment: .leading, horizontalSpacing: 22, verticalSpacing: 5) {
                        GridRow { ForEach(["", "For", "To", "From", "How"], id: \.self) { Text($0).foregroundStyle(.secondary) } }
                        ForEach(Array((h["dma"] as? [JSON] ?? []).enumerated()), id: \.offset) { n, c in
                            let hdma = yes(c["hdma"])
                            GridRow {
                                Text("\(n)")
                                Text(hdma ? "HDMA, every line" : "copying").foregroundStyle(hdma ? Color.green : .secondary)
                                Text(c["name"] as? String ?? "")
                                Text("$" + hexa(u32(c["address"]))).monospaced()
                                Text("mode \(c["mode"] ?? 0)\(yes(c["toA"]) ? ", backwards" : "")\(yes(c["indirect"]) ? ", by pointers" : "")\(hdma ? ", \((c["lines"] as? Int ?? 0) & 127) lines to go" : "")")
                            }.font(.callout)
                        }
                    }
                }
                ChipGroup("Copied Lately") {
                    let l = h["copies"] as? [JSON] ?? []
                    if l.isEmpty { Text("Nothing").foregroundStyle(.secondary) }
                    Grid(alignment: .leading, horizontalSpacing: 22, verticalSpacing: 4) {
                        ForEach(Array(l.enumerated()), id: \.offset) { _, c in
                            GridRow {
                                Text("line \(c["line"] ?? 0)").foregroundStyle(.secondary)
                                Text("\(c["count"] ?? 0) bytes")
                                Text("$" + hexa(u32(c["address"]))).monospaced()
                                Text("to \(c["name"] ?? "")")
                            }.font(.callout).monospacedDigit()
                        }
                    }
                }
            }.frame(maxWidth: .infinity, alignment: .leading).padding(20)
        }
    }
}
