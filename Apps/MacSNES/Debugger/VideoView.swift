import SNESKit
import SwiftUI

/// Video memory as it is now: the backgrounds whole, their tiles, the
/// sprites and the colours.
struct VideoView: View {
    enum Tab: String, CaseIterable, Identifiable { case maps = "Backgrounds", tiles = "Tiles", sprites = "Sprites", colours = "Colours"; var id: Self { self } }
    struct Drawn: Sendable { var image: CGImage?, width = 0, height = 0 }
    struct Sprite: Identifiable, Sendable { var id: Int, x: Int, y: Int, width: Int, height: Int, address: Int, palette: Int, priority: Int, flips: String, visible: Bool }
    struct Info: Sendable { var mode = 0, backgrounds: [(n: Int, scroll: [Int], size: [Int], tiles: Int, colours: Int)] = [], sprites: [Sprite] = [], colours: [Int] = [] }
    @State private var machine = Machine.shared
    @State private var tab: Tab
    @State private var drawn = Drawn()
    @State private var info = Info()
    @State private var bg = 1
    @State private var address = 0
    @State private var depth = 4
    @State private var palette = 0
    @State private var zoom = 2.0
    @State private var frame = true
    @State private var selected: Int?
    @State private var chosen = 0
    @State private var at: CGPoint?
    init(tab: Tab = .maps) { _tab = State(initialValue: tab) }

    private var what: (String, [String: Int]) {
        switch tab {
        case .maps: ("map", ["bg": bg])
        case .tiles: ("tiles", ["address": address, "depth": depth, "palette": palette, "rows": 32])
        case .sprites: ("sprites", [:])
        case .colours: ("palette", [:])
        }
    }

    var body: some View {
        HSplitView {
            Group { if tab == .colours { colours } else { picture } }
                .frame(minWidth: 460, maxWidth: .infinity, minHeight: 420, maxHeight: .infinity).background(Color(white: 0.12))
            side.frame(minWidth: 290, idealWidth: 310, maxWidth: 380)
        }
        .navigationTitle("Video Memory")
        .navigationSubtitle(subtitle)
        .toolbar {
            ToolbarItem(placement: .principal) { Picker("Show", selection: $tab) { ForEach(Tab.allCases) { Text($0.rawValue).tag($0) } }.pickerStyle(.segmented) }
            ToolbarItem { Picker("Zoom", selection: $zoom) { ForEach([0.5, 1, 2, 3, 4], id: \.self) { Text("\($0.formatted())×").tag($0) } } }
            ToolbarItem { Button { copy() } label: { Label("Copy", systemImage: "doc.on.doc") }.help("Copy the picture") }
        }
        .onChange(of: machine.consoles) { (drawn, info, selected, address, palette) = (Drawn(), Info(), nil, 0, 0) }
        .task(id: "\(machine.consoles) \(tab) \(bg) \(address) \(depth) \(palette)") {
            while !Task.isCancelled {
                let (w, a) = what
                if let r = try? await machine.host?.answer({ s in (Self.draw(s, w, a), Self.look(s)) }) {
                    if Task.isCancelled { return }
                    (drawn, info) = r
                }
                if !info.backgrounds.isEmpty, !info.backgrounds.contains(where: { $0.n == bg }) { bg = info.backgrounds[0].n }
                try? await Task.sleep(for: .milliseconds(machine.paused ? 300 : 100))
            }
        }
        .overlay { if !machine.isOn { ContentUnavailableView("The console’s off", systemImage: "power") } }
    }

    nonisolated private static func draw(_ s: SNES, _ what: String, _ a: [String: Int]) -> Drawn {
        guard let p = s.picture(of: what, a) else { return Drawn() }
        return Drawn(image: CGImage.pixels(p.pixels, width: p.width, height: p.height, alpha: true), width: p.width, height: p.height)
    }
    nonisolated private static func look(_ s: SNES) -> Info {
        let h = s.object("hardware")
        var i = Info(mode: (h["picture"] as? JSON)?["mode"] as? Int ?? 0)
        i.backgrounds = (h["backgrounds"] as? [JSON] ?? []).map { ($0["number"] as? Int ?? 1, $0["scroll"] as? [Int] ?? [0, 0], $0["size"] as? [Int] ?? [32, 32], $0["tiles"] as? Int ?? 0, $0["colours"] as? Int ?? 16) }
        i.sprites = s.list("sprites").map { d in
            let n = { (k: String) in d[k] as? Int ?? 0 }
            let f = (d["flipX"] as? Bool == true ? "↔" : "") + (d["flipY"] as? Bool == true ? "↕" : "")
            return Sprite(id: n("number"), x: n("x"), y: n("y"), width: n("width"), height: n("height"), address: n("address"), palette: n("palette"), priority: n("priority"), flips: f, visible: d["visible"] as? Bool ?? false)
        }
        i.colours = (s.picture(of: "palette")?.pixels ?? []).map { Int($0 & 0xFF) << 16 | Int($0 & 0xFF00) | Int($0 >> 16 & 0xFF) }
        return i
    }

    private var subtitle: String {
        guard machine.isOn else { return "" }
        guard let p = at, tab != .colours else { return "Mode \(info.mode)" }
        let (x, y) = (Int(p.x), Int(p.y))
        switch tab {
        case .tiles: return String(format: "Tile %d, at $%04X", y / 8 * 16 + x / 8, (address + (y / 8 * 16 + x / 8) * (depth == 7 ? 64 : depth * 4)) & 0x7FFF)
        case .sprites: return "Sprite \(y / max(1, drawn.height / 8) * 16 + x / max(1, drawn.width / 16))"
        default: return "\(x), \(y)"
        }
    }

    private var picture: some View {
        ScrollView([.horizontal, .vertical]) {
            ZStack(alignment: .topLeading) {
                if let i = drawn.image { Image(decorative: i, scale: 1).resizable().interpolation(.none).frame(width: Double(drawn.width) * zoom, height: Double(drawn.height) * zoom) }
                if tab == .maps, frame, info.mode != 7 { screen }
                if tab == .sprites, let n = selected {
                    let (w, h) = (Double(drawn.width) / 16 * zoom, Double(drawn.height) / 8 * zoom)
                    Rectangle().strokeBorder(.tint, lineWidth: 2).frame(width: w, height: h).offset(x: Double(n % 16) * w, y: Double(n / 16) * h)
                }
            }
            .background(Color(white: 0.2))
            .contentShape(Rectangle())
            .onContinuousHover { if case .active(let p) = $0 { at = CGPoint(x: p.x / zoom, y: p.y / zoom) } else { at = nil } }
            .onTapGesture { p in
                if tab == .sprites, drawn.width > 0 { selected = min(127, Int(p.y / zoom) / max(1, drawn.height / 8) * 16 + Int(p.x / zoom) / max(1, drawn.width / 16)) }
            }
            .clipped()
            .padding(16)
        }
    }

    /// What of the background's on the screen: it goes round.
    private var screen: some View {
        let s = info.backgrounds.first { $0.n == bg }?.scroll ?? [0, 0], w = max(1, drawn.width), h = max(1, drawn.height)
        let x = ((s[0] % w) + w) % w, y = ((s[1] % h) + h) % h
        return ForEach(0..<4) { i in
            Rectangle().strokeBorder(.yellow, lineWidth: 1.5).frame(width: 256 * zoom, height: 224 * zoom).offset(x: Double(x - i % 2 * w) * zoom, y: Double(y - i / 2 * h) * zoom)
        }.allowsHitTesting(false)
    }

    private var colours: some View {
        LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 3), count: 16), spacing: 3) {
            ForEach(Array(info.colours.enumerated()), id: \.offset) { n, c in
                RoundedRectangle(cornerRadius: 3).fill(colour(c)).aspectRatio(1.4, contentMode: .fit)
                    .overlay { if n == chosen { RoundedRectangle(cornerRadius: 3).strokeBorder(.white, lineWidth: 2.5) } }
                    .onTapGesture { chosen = n }.accessibilityLabel("Colour \(n)")
            }
        }.padding(20)
    }

    @ViewBuilder private var side: some View {
        switch tab {
        case .maps:
            Form {
                Section {
                    Picker("Background", selection: $bg) { ForEach(info.backgrounds, id: \.n) { Text("\($0.n)").tag($0.n) } }.pickerStyle(.segmented)
                    if let b = info.backgrounds.first(where: { $0.n == bg }) {
                        LabeledContent("Colours", value: "\(b.colours)")
                        LabeledContent("Tiles", value: "\(b.size[0]) × \(b.size[1])")
                        LabeledContent("Scrolled", value: "\(b.scroll[0]), \(b.scroll[1])")
                        Button("Look at Its Tiles") { (depth, address, palette) = (info.mode == 7 ? 7 : b.colours == 4 ? 2 : b.colours == 256 ? 8 : 4, b.tiles, 0); tab = .tiles }
                    }
                    Toggle("Show what’s on the screen", isOn: $frame)
                }
                Section { LayerSwitches() } footer: { Text("The yellow frame’s where the screen is as the picture ends: a program can move it on the way down.").foregroundStyle(.secondary) }
            }.formStyle(.grouped)
        case .tiles:
            Form {
                Section {
                    Picker("Colours", selection: $depth) { Text("4").tag(2); Text("16").tag(4); Text("256").tag(8); Text("Mode 7").tag(7) }
                    LabeledContent("From", value: String(format: "$%04X", address))
                    Stepper("A page", value: $address, in: 0...0x7000, step: 0x1000)
                    Stepper("A row", value: $address, in: 0...0x7FC0, step: depth == 7 ? 1024 : depth * 64)
                    if depth < 7 { Stepper("Palette \(palette)", value: $palette, in: 0...(depth == 2 ? 63 : 15)) }
                }
                Section { Text("Sprites’ palettes are 8 to 15.").foregroundStyle(.secondary) }
            }.formStyle(.grouped)
        case .sprites:
            Table(info.sprites, selection: $selected) {
                TableColumn("") { s in Text("\(s.id)").foregroundStyle(s.visible ? .primary : .tertiary) }.width(26)
                TableColumn("Where") { s in Text("\(s.x), \(s.y)").foregroundStyle(s.visible ? .primary : .tertiary) }.width(62)
                TableColumn("Size") { s in Text("\(s.width)×\(s.height)") }.width(44)
                TableColumn("Tile") { s in Text(String(format: "$%04X", s.address)).monospaced() }.width(48)
                TableColumn("Pal") { s in Text("\(s.palette)") }.width(24)
                TableColumn("") { s in Text(s.flips) }.width(24)
            }.monospacedDigit()
        case .colours:
            Form {
                Section("Colour \(chosen)") {
                    let c = info.colours.indices.contains(chosen) ? info.colours[chosen] : 0, (r, g, b) = (c >> 16 & 255, c >> 8 & 255, c & 255)
                    RoundedRectangle(cornerRadius: 8).fill(colour(c)).frame(height: 70)
                    LabeledContent("Red, green, blue", value: "\(r >> 3), \(g >> 3), \(b >> 3)")
                    LabeledContent("As it’s kept", value: String(format: "$%04X", r >> 3 | (g >> 3) << 5 | (b >> 3) << 10))
                    ColorPicker("Change it", selection: Binding(get: { colour(c) }, set: { change($0) }), supportsOpacity: false)
                }
                Section { Text(chosen < 128 ? "The first 128 are the backgrounds’." : "The last 128 are the sprites’: palette \(chosen / 16 - 8).").foregroundStyle(.secondary) }
            }.formStyle(.grouped)
        }
    }

    private func change(_ c: Color) {
        guard let n = NSColor(c).usingColorSpace(.sRGB) else { return }
        let v = [n.redComponent, n.greenComponent, n.blueComponent].enumerated().reduce(0) { $0 | Int(($1.element * 31).rounded()) << ($1.offset * 5) }
        machine.debugger.run("poke", ["space": "cgram", "address": chosen * 2, "value": v, "size": 2])
    }
    private func copy() {
        guard let i = drawn.image else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.writeObjects([NSImage(cgImage: i, size: .zero)])
    }
}

func colour(_ rgb: Int) -> Color { Color(red: Double(rgb >> 16 & 255) / 255, green: Double(rgb >> 8 & 255) / 255, blue: Double(rgb & 255) / 255) }
