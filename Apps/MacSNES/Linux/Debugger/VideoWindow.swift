import SNESKit
import CGtk
import Foundation

/// Video memory as it is now: the backgrounds whole, their tiles, the
/// sprites and the colours.
@MainActor
enum VideoWindow {
    enum Tab: String, CaseIterable { case maps = "Backgrounds", tiles = "Tiles", sprites = "Sprites", colours = "Colours" }
    static func make() -> Window { make(.maps) }
    static func make(_ tab: Tab) -> Window { VideoView(tab).window }
}

@MainActor
private final class VideoView {
    struct Sprite: Equatable, Sendable { var id: Int, x: Int, y: Int, width: Int, height: Int, address: Int, palette: Int, flips: String, visible: Bool }
    struct Background: Equatable, Sendable { var n: Int, scroll: [Int], size: [Int], tiles: Int, colours: Int }
    struct Info: Sendable { var mode: Int?, backgrounds: [Background] = [], sprites: [Sprite] = [], colours: [Int] = [] }
    struct Asked: Equatable, Sendable { var what: String, numbers: [String: Int] = [:] }
    /// How many bits to a dot; mode 7's are kept another way.
    private static let depths = [(2, "4"), (4, "16"), (8, "256"), (7, "Mode 7")]
    private var m: Machine { .shared }
    private var tab: VideoWindow.Tab { didSet { changed() } }
    private var info = Info(), bg = 1, address = 0, depth = 4, palette = 0, frame = true, chosen = 0
    private var selected: Int?, at: (x: Int, y: Int)?
    private let picture = DotView(), title = WindowTitle("Video Memory"), left = Stack(), right = Stack(), consoleOff = StatusPage(icon: "system-shutdown-symbolic", title: "The console’s off")
    private let facts = FactsView(), sprites = Table(), swatches: DrawingArea, one: DrawingArea, colourTitle = Label("", style: "heading").xalign(0), colourFacts = FactsView(), colourNote = Label("", style: "dim-label").xalign(0).wrap()
    private let from = Label("", style: "numeric"), paletteName = Label("").xalign(0).expand(horizontal: true), which = Box(.horizontal).linked(), depthMenu = DropDown(depths.map(\.1), selected: 1) { _ in }, picker = gtk_color_dialog_button_new(gtk_color_dialog_new())!
    private var settingColour = false, shownBackgrounds: [Int] = [], group: ToggleGroup!, paletteRow: Widget!
    private(set) var window: Window!

    init(_ t: VideoWindow.Tab) {
        tab = t
        weak var me: VideoView?
        swatches = DrawingArea { c, w, h in me?.drawColours(c, w, h) }
        one = DrawingArea(height: 70) { c, w, h in if let me { c.paint(Paint(me.colour)); c.roundedRectangle(0, 0, w, h, radius: 8); c.fill() } }
        me = self
        picture.zoom = 2
        picture.over = { [unowned self] c, dot, _ in over(c, dot) }
        left.add(ScrolledWindow(picture.area.align(horizontal: GTK_ALIGN_CENTER, vertical: GTK_ALIGN_CENTER).margin(16)), name: "picture").add(swatches.margin(20), name: "colours").expand()
        sides()
        let zooms = [0.5, 1, 2, 3, 4], zoom = DropDown(zooms.map { "\($0.formatted())×" }, selected: 2) { [unowned self] in picture.zoom = zooms[$0] }.tooltip("Zoom")
        group = ToggleGroup(VideoWindow.Tab.allCases.map(\.rawValue), selected: VideoWindow.Tab.allCases.firstIndex(of: t)!) { [unowned self] in tab = VideoWindow.Tab.allCases[$0] }
        let copy = Button(icon: "edit-copy-symbolic") { [unowned self] in if let i = picture.image?.png { Clipboard.setPNG(i) } }.tooltip("Copy the picture")
        let both = Paned(.horizontal, start: left, end: right.size(width: 350), position: 720).resizes(start: true, end: false)
        let bar = HeaderBar(title: title).start(group).end(copy).end(zoom)
        window = toolWindow("Video Memory", 1080, 700, header: bar, Overlay(both) { consoleOff }.expand())
        window.minimumSize(width: 820, height: 480)
        window.keep(self)

        let motion = MotionController()
        motion.onMotion { [unowned self] x, y in at = picture.dot(x, y); say() }
        motion.onLeave { [unowned self] in at = nil; say() }
        picture.area.add(motion)
        picture.area.onClick { [unowned self] _, x, y in
            guard tab == .sprites, let d = picture.dot(x, y) else { return }
            selected = sprite(at: d)
            sprites.select([selected!])
            picture.area.queueDraw()
        }
        swatches.onClick { [unowned self] _, x, y in
            if let n = places(Double(swatches.width)).firstIndex(where: { $0.contains(CGPoint(x: x, y: y)) }) { chosen = n; settle() }
        }
        window.track { [unowned self] in
            _ = m.consoles
            (info, selected, address, palette) = (Info(), nil, 0, 0)
            sprites.reload(count: 0)
            consoleOff.isVisible = !m.isOn
            picture.show(nil)
            say()
        }
        poll(both, { Machine.shared.paused ? 300 : 100 }, { [unowned self] in
            let a = asked
            return { s in (a, Self.draw(s, a), Self.look(s)) }
        }) { [unowned self] (a: Asked, i: CGImage?, n: Info) in
            // (Something else may have been asked for since.)
            guard a == asked else { return }
            if tab != .colours { picture.show(i) }
            let old = info.sprites
            info = n
            if !n.backgrounds.isEmpty, !n.backgrounds.contains(where: { $0.n == bg }) { bg = n.backgrounds[0].n }
            if n.sprites != old { sprites.reload(count: n.sprites.count) }
            settle()
        }
        changed()
    }

    private var asked: Asked {
        switch tab {
        case .maps: Asked(what: "map", numbers: ["bg": bg])
        case .tiles: Asked(what: "tiles", numbers: ["address": address, "depth": depth, "palette": palette, "rows": 32])
        case .sprites: Asked(what: "sprites")
        case .colours: Asked(what: "palette")
        }
    }
    nonisolated private static func draw(_ s: SNES, _ a: Asked) -> CGImage? {
        s.picture(of: a.what, a.numbers).flatMap { CGImage.pixels($0.pixels, width: $0.width, height: $0.height, alpha: true) }
    }
    nonisolated private static func look(_ s: SNES) -> Info {
        let h = s.object("hardware")
        var i = Info(mode: (h["picture"] as? JSON)?["mode"] as? Int ?? 0)
        i.backgrounds = (h["backgrounds"] as? [JSON] ?? []).map { Background(n: $0["number"] as? Int ?? 1, scroll: $0["scroll"] as? [Int] ?? [0, 0], size: $0["size"] as? [Int] ?? [32, 32], tiles: $0["tiles"] as? Int ?? 0, colours: $0["colours"] as? Int ?? 16) }
        i.sprites = s.list("sprites").map { d in
            let n = { (k: String) in d[k] as? Int ?? 0 }
            let f = (d["flipX"] as? Bool == true ? "↔" : "") + (d["flipY"] as? Bool == true ? "↕" : "")
            return Sprite(id: n("number"), x: n("x"), y: n("y"), width: n("width"), height: n("height"), address: n("address"), palette: n("palette"), flips: f, visible: d["visible"] as? Bool ?? false)
        }
        i.colours = (s.picture(of: "palette")?.pixels ?? []).map { Int($0 & 0xFF) << 16 | Int($0 & 0xFF00) | Int($0 >> 16 & 0xFF) }
        return i
    }

    /// Another tab, or another thing in it.
    private func changed() {
        at = nil
        left.visible = tab == .colours ? "colours" : "picture"
        right.visible = tab.rawValue
        picture.show(nil)
        settle()
    }
    /// (Sixteen across, and eight down.)
    private var cell: (width: Int, height: Int) { (max(1, (picture.image?.width ?? 0) / 16), max(1, (picture.image?.height ?? 0) / 8)) }
    private func sprite(at d: (x: Int, y: Int)) -> Int { min(127, d.y / cell.height * 16 + d.x / cell.width) }
    private func say() {
        let mode = info.mode.map { "Mode \($0)" } ?? ""
        title.subtitle = !m.isOn ? "" : at.map { p in
            switch tab {
            case .tiles:
                let n = p.y / 8 * 16 + p.x / 8
                return String(format: "Tile %d, at $%04X", n, (address + n * tileWords) & 0x7FFF)
            case .sprites: return "Sprite \(sprite(at: p))"
            case .maps: return "\(p.x), \(p.y)"
            case .colours: return mode
            }
        } ?? mode
        // (Not where the pointer is: that would be a new name for the window with every move.)
        window?.title = m.isOn && !mode.isEmpty ? "Video Memory: \(mode)" : "Video Memory"
    }
    /// How much of video memory a tile takes, in words.
    private var tileWords: Int { depth == 7 ? 64 : depth * 4 }
    /// Brings everything at the side up to date.
    private func settle() {
        say()
        picture.area.queueDraw()
        switch tab {
        case .maps:
            if info.backgrounds.map(\.n) != shownBackgrounds {
                // (Which there are depends on the mode.)
                shownBackgrounds = info.backgrounds.map(\.n)
                which.removeAll()
                let all = shownBackgrounds
                if !all.isEmpty { which.append(ToggleGroup(all.map(String.init), selected: all.firstIndex(of: bg) ?? 0) { [unowned self] in bg = all[$0]; changed() }) }
            }
            guard let b = info.backgrounds.first(where: { $0.n == bg }) else { return facts.show([]) }
            facts.show([Facts("", [("Colours", "\(b.colours)"), ("Tiles", "\(b.size[0]) × \(b.size[1])"), ("Scrolled", "\(b.scroll[0]), \(b.scroll[1])")])])
        case .tiles:
            from.text = String(format: "$%04X", address)
            paletteName.text = "Palette \(palette)"
            paletteRow.isVisible = depth < 7
        case .sprites: break
        case .colours:
            let c = colour, r = c >> 19 & 31, g = c >> 11 & 31, b = c >> 3 & 31
            colourTitle.text = "Colour \(chosen)"
            colourFacts.show([Facts("", [("Red, green, blue", "\(r), \(g), \(b)"), ("As it’s kept", String(format: "$%04X", r | g << 5 | b << 10))])])
            colourNote.text = chosen < 128 ? "The first 128 are the backgrounds’." : "The last 128 are the sprites’: palette \(chosen / 16 - 8)."
            var v = GdkRGBA(red: Float(c >> 16 & 255) / 255, green: Float(c >> 8 & 255) / 255, blue: Float(c & 255) / 255, alpha: 1)
            settingColour = true
            if let now = gtk_color_dialog_button_get_rgba(cast(picker)), gdk_rgba_equal(now, &v) == 0 { gtk_color_dialog_button_set_rgba(cast(picker), &v) }
            settingColour = false
            swatches.queueDraw()
            one.queueDraw()
        }
    }

    /// What of the background's on the screen: it goes round. Or the sprite that's chosen.
    private func over(_ c: Cairo, _ dot: Double) {
        guard let i = picture.image else { return }
        if tab == .maps, frame, info.mode != 7 {
            let s = info.backgrounds.first { $0.n == bg }?.scroll ?? [0, 0], w = i.width, h = i.height
            let x = ((s[0] % w) + w) % w, y = ((s[1] % h) + h) % h
            c.rectangle(0, 0, Double(w) * dot, Double(h) * dot)
            c.clip()
            c.color(1, 0.85, 0.1)
            for n in 0..<4 {
                c.rectangle(Double(x - n % 2 * w) * dot + 0.75, Double(y - n / 2 * h) * dot + 0.75, 256 * dot - 1.5, 224 * dot - 1.5)
                c.stroke(width: 1.5)
            }
        }
        if tab == .sprites, let n = selected {
            let w = Double(cell.width) * dot, h = Double(cell.height) * dot
            c.accent(); c.rectangle(Double(n % 16) * w + 1, Double(n / 16) * h + 1, w - 2, h - 2); c.stroke(width: 2)
        }
    }

    // MARK: Colours

    private var colour: Int { info.colours.indices.contains(chosen) ? info.colours[chosen] : 0 }
    /// (Sixteen to a palette, and a palette to a line.)
    private func places(_ w: Double) -> [CGRect] {
        let each = (w - 45) / 16, tall = each / 1.4
        return info.colours.indices.map { CGRect(x: Double($0 % 16) * (each + 3), y: Double($0 / 16) * (tall + 3), width: each, height: tall) }
    }
    private func drawColours(_ c: Cairo, _ w: Double, _ h: Double) {
        for (n, r) in places(w).enumerated() {
            c.paint(Paint(info.colours[n]))
            c.roundedRectangle(r.minX, r.minY, r.width, r.height, radius: 3)
            c.fill()
            if n == chosen { c.color(1, 1, 1); c.roundedRectangle(r.minX + 1.25, r.minY + 1.25, r.width - 2.5, r.height - 2.5, radius: 3); c.stroke(width: 2.5) }
        }
    }

    // MARK: The side

    private func sides() {
        func note(_ s: String) -> Widget { Label(s, style: "dim-label").xalign(0).wrap() }
        func page(_ w: [Widget]) -> Widget { ScrolledWindow(Box(.vertical, spacing: 14) { w }.margin(16), horizontal: GTK_POLICY_NEVER) }
        func line(_ n: String, _ w: Widget) -> Widget { Box(.horizontal, spacing: 8) { Label(n).xalign(0).expand(horizontal: true); w } }
        func stepper(_ n: Widget, _ what: String, _ by: @escaping (Int) -> Void) -> Widget {
            Box(.horizontal, spacing: 8) { n.expand(horizontal: true); Box(.horizontal) { Button(icon: "list-remove-symbolic") { by(-1) }.tooltip("\(what) back"); Button(icon: "list-add-symbolic") { by(1) }.tooltip("\(what) on") }.linked() }
        }
        let its = Button("Look at Its Tiles") { [unowned self] in
            guard let b = info.backgrounds.first(where: { $0.n == bg }) else { return }
            depth = info.mode == 7 ? 7 : b.colours == 4 ? 2 : b.colours == 256 ? 8 : 4
            (address, palette) = (b.tiles, 0)
            depthMenu.selected = Self.depths.firstIndex { $0.0 == depth } ?? 1
            group.selected = VideoWindow.Tab.allCases.firstIndex(of: .tiles)!
        }
        right.add(page([line("Background", which), facts.box, its,
                        CheckButton("Show what’s on the screen", isOn: true) { [unowned self] in frame = $0; picture.area.queueDraw() }, ChipsWindow.layers(),
                        note("The yellow frame’s where the screen is as the picture ends: a program can move it on the way down.")]), name: "Backgrounds")
        depthMenu.object.onChange("selected") { [unowned self] in
            depth = Self.depths[min(3, max(0, depthMenu.selected))].0
            palette = min(palette, depth == 2 ? 63 : 15)
            settle()
        }
        func move(_ by: Int, _ most: Int) { address = min(most, max(0, address + by)); settle() }
        paletteRow = stepper(paletteName, "A palette") { [unowned self] in palette = min(depth == 2 ? 63 : 15, max(0, palette + $0)); settle() }
        right.add(page([line("Colours", depthMenu), line("From", from), stepper(Label("A page").xalign(0), "A page") { move($0 * 0x1000, 0x7000) },
                        stepper(Label("A row").xalign(0), "A row") { [unowned self] in move($0 * tileWords * 16, 0x7FC0) }, paletteRow, note("Sprites’ palettes are 8 to 15.")]), name: "Tiles")
        let s = { [unowned self] (n: Int) in info.sprites.indices.contains(n) ? info.sprites[n] : Sprite(id: 0, x: 0, y: 0, width: 0, height: 0, address: 0, palette: 0, flips: "", visible: false) }
        sprites.column("", width: 34) { "\(s($0).id)" }
        sprites.column("Where", width: 92) { "\(s($0).x), \(s($0).y)" + (s($0).visible ? "" : " –") }
        sprites.column("Size", width: 66) { "\(s($0).width)×\(s($0).height)" }
        sprites.column("Tile", width: 62, monospace: true) { String(format: "$%04X", s($0).address) }
        sprites.column("Pal", width: 44) { "\(s($0).palette)" }
        sprites.column("", width: 34) { s($0).flips }
        sprites.onSelectionChanged { [unowned self] in if let n = $0.first { selected = n; picture.area.queueDraw() } }
        right.add(ScrolledWindow(sprites), name: "Sprites")
        GObjectRef(picker).onChange("rgba") { [unowned self] in
            guard !settingColour, let c = gtk_color_dialog_button_get_rgba(cast(picker))?.pointee else { return }
            let v = [c.red, c.green, c.blue].enumerated().reduce(0) { $0 | Int(($1.element * 31).rounded()) << ($1.offset * 5) }
            m.debugger.run("poke", ["space": "cgram", "address": chosen * 2, "value": v, "size": 2])
        }
        right.add(page([colourTitle, one, colourFacts.box, line("Change it", Widget(cast(picker) as WidgetPointer).tooltip("Change it")), colourNote]), name: "Colours")
    }
}
