import SNESKit
import CGtk
import Foundation

/// The first thing MacSNES shows (unless Preferences says otherwise): its
/// three parts, the console, the Game Library and the debugger, and things
/// worth trying.
@MainActor
enum WelcomeWindow {
    private static var m: Machine { .shared }
    private static func go(_ run: () -> Void) { run(); Windows.dismiss(.welcome) }
    private static func play(_ n: Int) { if let u = Included.all[n].url { m.open(u) } }

    static func make() -> Window {
        let hero = Box(.horizontal, spacing: 32) {
            Box(.vertical, spacing: 12) {
                Label("Welcome to", style: "title-2", "dim-label").xalign(0)
                Label(App.name, style: "hero").xalign(0)
                Label("The Super Nintendo, on your computer. Put a cartridge in and play, look through your library, or take the whole machine apart while it runs.", style: "title-4", "dim-label").xalign(0).wrap().maxWidthChars(48)
                LittleButtons.make(20).align(horizontal: GTK_ALIGN_START)
            }.expand(horizontal: true).align(vertical: GTK_ALIGN_CENTER)
            ModeSeven.make().align(vertical: GTK_ALIGN_CENTER)
        }
        let cards = Box(.horizontal, spacing: 18) {
            card("first", "The Console", "SuperFX, SA-1 and DSP cartridges too. Plug in a controller, or play from the keyboard, and use your mouse as the mouse. Rewind when it goes wrong.", Art.cartridge()) {
                if let g = GameLibrary.shared.recent.first { Button("Continue \(g.title)") { go { m.open(g.url, resume: m.hasResume(g.url)) } }.tooltip("Pick up where you left off") }
                Button("Try a Demo") { go { play(0) } }.tooltip("One of the programs that come with \(App.name)")
                Button("Open a Cartridge…") { m.openCartridge() }.style("first").tooltip("A ROM: SFC, SMC, FIG or SWC, zipped or not. Or 65816 source")
            }
            card("second", "Game Library", "Drag in your ROMs, or a whole folder of them, and they’re sorted, named and ready. With the SNES Classics, a Top 25 to look out on your shelves.", Art.covers()) {
                Button("Browse Games") { go { Windows.open(.library) } }.style("second")
            }
            card("third", "The Debugger", "Step forwards, or backwards. Watch memory, look inside video memory, silence a voice, hide a background, patch code as it runs, and see which routine is eating the frame.", Art.code()) {
                Button("Look at Video Memory") { go { Windows.open(.console); Windows.open(.video) } }
                Button("Open the Debugger") { go { Windows.open(.console); Windows.open(.debugger) } }.style("third")
            }
        }.homogeneous()
        let explore = Box(.horizontal, spacing: 12) {
            tile("network-server-symbolic", "Let an AI drive", "Connect an agent with MCP") { Windows.open(.agentSetup) }
            tile("airplane-mode-symbolic", "Fly over mode 7", "The console’s party piece") { go { play(1) } }
            tile("document-edit-symbolic", "Write something", "Open 65816 source, and it runs") { go { play(2); Windows.open(.debugger) } }
            tile("starred-symbolic", "What’s new in \(WhatsNew.version)", "Everything in this version", new: WhatsNew.unseen) { Windows.open(.whatsNew) }
        }.homogeneous()
        let all = LaunchScreen.allCases
        let launch = DropDown(all.map(\.title), selected: all.firstIndex(of: LaunchScreen.preference) ?? 0) { AppSettings.store.set(all[$0].rawValue, forKey: LaunchScreen.key) }
        let footer = Box(.horizontal, spacing: 10) {
            Label("When \(App.name) opens, show", style: "dim-label")
            launch
            Spacer()
            Label("Menu ▸ Welcome to \(App.name) brings this back.", style: "dim-label")
        }
        let body = Box(.vertical, spacing: 24) { hero; cards; Label("Things to Try", style: "heading", "dim-label").xalign(0); explore; footer }.margin(top: 0, bottom: 22, start: 36, end: 36)
        let w = toolWindow("Welcome to \(App.name)", 1080, 960, header: HeaderBar(title: Label("")), ScrolledWindow(body, horizontal: GTK_POLICY_NEVER).expand())
        w.style("home")
        // (It's dark whatever the rest of the desktop is.)
        w.minimumSize(width: 900, height: 480)
        body.onDropFiles { u, _, _ in
            guard let f = u.first(where: Machine.canOpen) else { return false }
            go { m.open(f) }
            return true
        }
        // A cartridge chosen from here has gone in.
        let before = m.consoles
        w.track { if m.consoles != before { MainLoop.after(0) { w.close() } } }
        return w
    }

    private static func card(_ style: String, _ title: String, _ blurb: String, _ art: Widget, @WidgetList _ actions: () -> [Widget]) -> Widget {
        Box(.vertical, spacing: 12) {
            art.size(height: 132)
            Label(title, style: "title-2").xalign(0)
            Label(blurb, style: "dim-label").xalign(0).wrap().align(vertical: GTK_ALIGN_START).expand(vertical: true)
            Box(.vertical, spacing: 8, actions)
        }.style("home-card", style)
    }
    private static func tile(_ icon: String, _ title: String, _ detail: String, new: Bool = false, _ run: @escaping () -> Void) -> Widget {
        Button(child: Box(.horizontal, spacing: 12) {
            Icon(icon, size: 22)
            Box(.vertical, spacing: 2) { Label(title, style: "heading").xalign(0).ellipsize(); Label(detail, style: "caption", "dim-label").xalign(0).ellipsize() }.expand(horizontal: true)
            if new { Label("New", style: "new").align(vertical: GTK_ALIGN_CENTER) }
        }, run).style("explore")
    }
}

/// Something that moves, drawn so many times a second while it can be seen.
@MainActor
func moving(_ width: Int32, _ height: Int32, _ perSecond: Double, _ draw: @escaping @MainActor (Cairo, Double, Double, Double) -> Void) -> DrawingArea {
    let from = Date.now.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 3600), started = CACurrentMediaTime()
    let d = DrawingArea(width: width, height: height) { c, w, h in draw(c, w, h, from + CACurrentMediaTime() - started) }
    var last = 0.0
    d.onTick { _ in
        let t = CACurrentMediaTime()
        if t - last >= 1 / perSecond - 0.004 { last = t; d.queueDraw() }
        return true
    }
    return d.canTarget(false)
}

/// Four buttons, in the colours they were here and in Japan.
@MainActor
enum LittleButtons {
    static let colours = [Paint(0.9, 0.25, 0.3), Paint(0.95, 0.78, 0.2), Paint(0.3, 0.45, 0.9), Paint(0.2, 0.65, 0.4)]
    static func make(_ s: Double) -> Widget {
        DrawingArea(width: Int32(s * 7.05 + 1), height: Int32(s * 1.35 + 1)) { c, _, h in draw(c, 0, h / 2, s) }.align(horizontal: GTK_ALIGN_CENTER).canTarget(false)
    }
    /// From the left, and about the middle.
    static func draw(_ c: Cairo, _ left: Double, _ y: Double, _ s: Double) {
        for (i, (l, p)) in zip(["A", "B", "X", "Y"], colours).enumerated() {
            let r = s * 0.675, x = left + r + s * 1.9 * Double(i), font = "Sans Heavy \(Int(s * 0.7))px"
            c.circle(x, y, radius: r)
            c.shade((x - r * 0.3, y - r), (x + r * 0.3, y + r), [(p, 1), (Paint(p.r * 0.75, p.g * 0.75, p.b * 0.75), 1)])
            let m = c.measure(l, font: font)
            c.color(1, 1, 1, 0.85)
            c.text(l, x: x - m.width / 2, y: y - m.height / 2, font: font)
        }
    }
}

/// What the console was for: a flat picture, tipped over and turned.
@MainActor
enum ModeSeven {
    private static func ground(_ x: Double, _ y: Double) -> Paint {
        let far = (x * x + y * y).squareRoot(), road = 9 + 2.2 * sin(3 * atan2(y, x))
        let even = (Int(x.rounded(.down)) + Int(y.rounded(.down))) & 1 == 0
        if abs(far - road) < 1.3 { return abs(far - road) > 1.05 ? Paint(1, 1, 1) : even ? Paint(0.42, 0.42, 0.42) : Paint(0.46, 0.46, 0.46) }
        if far < 3.6 { return Paint(0.2, 0.4, even ? 0.9 : 0.82) }
        if far < 4.2 { return Paint(0.88, 0.78, 0.45) }
        return Paint(0.24, even ? 0.66 : 0.58, 0.24)
    }

    static func make() -> Widget {
        moving(420, 270, 30) { c, w, h, t in
            c.color(0.2, 0.2, 0.2); c.roundedRectangle(0, 0, w, h, radius: 20); c.fill()
            c.save()
            c.translate(10, 10)
            c.roundedRectangle(0, 0, w - 20, h - 20, radius: 14)
            c.clip()
            picture(c, w - 20, h - 20, t)
            c.restore()
            c.color(1, 1, 1, 0.14); c.roundedRectangle(10.5, 10.5, w - 21, h - 21, radius: 14); c.stroke()
        }.accessibleLabel("A race track going past, in the console’s mode 7")
    }

    private static func picture(_ c: Cairo, _ width: Double, _ height: Double, _ t: Double) {
        let across = 100, px = width / Double(across), down = Int(height / px) + 1, horizon = Double(down) * 0.38
        func dot(_ x: Double, _ y: Double, _ w: Double, _ h: Double, _ p: Paint, _ a: Double = 1) { c.paint(p, a); c.rectangle(x, y, w, h); c.fill() }
        // The sky, a few lines to a colour.
        for i in 0..<Int(horizon / 2) + 1 {
            let f = Double(i) * 2 / horizon
            dot(0, Double(i) * px * 2, width, px * 2 + 0.5, Paint(0.12 + f * 0.65, 0.22 + f * 0.6, 0.62 + f * 0.36))
        }
        // Round the track: every line's its own distance away.
        let at = t * 0.22, road = 9 + 2.2 * sin(3 * at), ox = cos(at) * road, oy = sin(at) * road, turn = at + .pi / 2 + 0.12
        for row in Int(horizon.rounded(.up))..<down {
            let z = 46 / (Double(row) - horizon + 1.2)
            for col in 0..<across {
                let side = (Double(col) - Double(across) / 2) / Double(across) * z * 1.5
                let x = ox + cos(turn) * (z - 1.6) - sin(turn) * side, y = oy + sin(turn) * (z - 1.6) + cos(turn) * side
                dot(Double(col) * px, Double(row) * px, px + 0.5, px + 0.5, ground(x, y))
            }
        }
        // Somebody to follow.
        let mx = width / 2, my = height * 0.76 + (sin(t * 9) * 0.5).rounded() * px
        for (w, h, dy, p, a) in [(15.0, 3.0, 5.0, Paint(0, 0, 0), 0.4), (13, 4, 1, Paint(0.85, 0.2, 0.25), 1), (7, 3, -2, Paint(0.95, 0.8, 0.3), 1), (3, 2, -2, Paint(0.3, 0.5, 0.95), 1)] {
            dot(mx - w / 2 * px, my + dy * px, w * px, h * px, p, a)
        }
        c.color(0, 0, 0, 0.18)
        for y in stride(from: 0.0, to: height, by: 3) { c.rectangle(0, y, width, 1) }
        c.fill()
    }
}

@MainActor
private enum Art {
    private static func back(_ c: Cairo, _ w: Double, _ h: Double, _ a: Paint, _ b: Paint) {
        c.roundedRectangle(0, 0, w, h, radius: 12)
        c.clip()
        c.rectangle(0, 0, w, h)
        c.shade((0, 0), (w, h), [(a, 0.42), (b, 0.08)])
    }
    /// A cartridge, going in.
    static func cartridge() -> Widget {
        moving(200, 132, 30) { c, w, h, t in
            back(c, w, h, Look.purple, Paint(0.37, 0.36, 0.9))
            let x = w / 2 - 89, y = h - 108 + 5 * sin(t * 1.3)
            // (Round at the top, and off the bottom where it's square.)
            c.save()
            c.rectangle(0, 0, w, h - 16); c.clip()
            c.roundedRectangle(x, y, 178, 140, radius: 12)
            c.shade((0, y), (0, y + 112), [(Paint(0.72, 0.72, 0.72), 1), (Paint(0.5, 0.5, 0.5), 1)])
            c.color(0, 0, 0, 0.22)
            for i in 0..<9 { for side in [x + 9, x + 154] { c.roundedRectangle(side, y + 14 + Double(i) * 7, 15, 3, radius: 1.5); c.fill() } }
            let lx = w / 2 - 56, ly = y + 12
            c.roundedRectangle(lx, ly, 112, 62, radius: 5); c.clip()
            c.rectangle(lx, ly, 112, 62)
            c.shade((lx + 112, ly), (lx, ly + 62), [(Paint(hue: 0.75, saturation: 0.7, brightness: 0.55), 1), (Paint(hue: 0.62, saturation: 0.8, brightness: 0.25), 1)])
            LittleButtons.draw(c, w / 2 - 13 * 3.525, ly + 31, 13)
            c.restore()
            c.color(0.24, 0.24, 0.24); c.rectangle(0, h - 20, w, 20); c.fill()
            c.color(0, 0, 0, 0.7); c.rectangle(w / 2 - 98, h - 20, 196, 5); c.fill()
        }
    }
    /// Some covers, fanned out: the user's own, or the Classics'.
    static func covers() -> Widget {
        let l = GameLibrary.shared, mine = l.games.filter { l.cover($0) != nil }.prefix(5)
        let all: [Cover.What] = mine.count >= 5 ? mine.map { .of($0) } : [5, 2, 0, 1, 12].map { .of(Classic.all[$0]) }
        return DrawingArea(width: 200, height: 132) { c, w, h in
            back(c, w, h, Look.pink, Paint(1, 0.6, 0.1))
            for i in [0, 4, 1, 3, 2] {
                let place = Double(i) - 2
                c.save()
                c.translate(w / 2 + place * 42, h / 2 + 48 + abs(place) * 7)
                cairo_rotate(c.context, place * 9 * .pi / 180)
                c.translate(-42, -84)
                c.color(0, 0, 0, 0.35); c.roundedRectangle(-2, 0, 88, 88, radius: 7); c.fill()
                c.roundedRectangle(0, 0, 84, 84, radius: 5)
                c.clip()
                Cover.draw(c, all[i], 84, 84)
                c.restore()
            }
        }.canTarget(false)
    }
    /// Code scrolling past a breakpoint.
    private static let lines = ["rep   #$30", "lda   PlayerX", "clc", "adc   Speed", "sta   PlayerX", "jsl   DrawSprites", "sep   #$20", "lda   #$0F", "sta   INIDISP", "ldx   #$0200", "wai", "bra   Loop"]
    static func code() -> Widget {
        moving(200, 132, 4) { c, w, h, t in
            back(c, w, h, Look.teal, Paint(0.19, 0.82, 0.35))
            for row in 0..<7 {
                let i = (Int(t / 0.8) + row) % lines.count, y = h / 2 + (Double(row) - 3.5) * 18, font = "Monospace 12px"
                if row == 3 { c.paint(Look.teal); c.rectangle(0, y, w, 18); c.fill() }
                if i == 5 { c.color(1, 0.25, 0.25); c.circle(16, y + 9, radius: 4); c.fill() }
                c.color(1, 1, 1, 0.35); c.text(String(format: "%06X", 0x80_9A40 + i * 3), x: 28, y: y + 1, font: font)
                if row == 3 { c.color(0, 0, 0) } else { c.color(1, 1, 1, 0.85) }
                c.text(lines[i], x: 82, y: y + 1, font: font)
            }
        }
    }
}
