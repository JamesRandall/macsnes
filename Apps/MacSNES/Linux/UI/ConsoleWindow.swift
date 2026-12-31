import SNESKit
import CGtk
import Foundation

/// The console's window: its screen, and what's along the top.
@MainActor
enum ConsoleWindow {
    private(set) static weak var area: GLArea?
    private static var m: Machine { .shared }

    static func make() -> Window {
        let w = Window(title: App.name, width: 960, height: 772), screen = screen()
        area = screen
        let slot = EmptySlot.make()
        let badge = Button { m.stopReason == nil ? m.resume() : Windows.open(.debugger) }.style("badge", "flat").align(horizontal: GTK_ALIGN_START, vertical: GTK_ALIGN_START).margin(14)
        let notice = Label("", style: "badge").align(horizontal: GTK_ALIGN_CENTER, vertical: GTK_ALIGN_END).margin(bottom: 24).canTarget(false)
        let over = Overlay(screen) { slot; badge; notice }
        over.style("screen")
        over.track {
            slot.isVisible = !m.isOn
            badge.isVisible = m.isOn && (m.paused || m.stopReason != nil)
            badge.label = m.stopReason ?? "Paused"
            notice.isVisible = m.notice != nil
            if let n = m.notice { notice.text = n }
        }
        over.onDropFiles { u, _, _ in
            guard let f = u.first(where: Machine.canOpen) else { return false }
            m.open(f)
            return true
        }

        let title = WindowTitle(App.name), view = ToolbarView(content: over).top(toolbar(title))
        w.content = view
        w.minimumSize(width: 480, height: 360)
        w.track { w.title = m.title; title.title = m.title; title.subtitle = subtitle }
        w.object.onChange("fullscreened") { view.revealsTopBars = !w.isFullscreen }
        // (Said once, and then forgotten.)
        w.track { if let e = m.error { MainLoop.after(0) { m.error = nil; Ask.tell(App.name, e) } } }
        w.track { if m.showingTimeline { MainLoop.after(0) { RewindDialog.show(over: w) } } }
        w.track { _ = m.isOn; MainLoop.after(0) { if m.isOn { screen.grabFocus() } } }
        w.onDestroy { m.switchOff(); m.renderer = nil }
        return w
    }

    private static var subtitle: String {
        guard let c = m.cartridge else { return "No cartridge" }
        // (Its picture isn't watched, but its speed is, and that changes when there's a picture.)
        _ = m.speed
        var s = [c.isSource ? "Assembled from source" : "", m.host?.published.picture.isPAL == true ? "PAL" : "NTSC", c.chip].filter { !$0.isEmpty }
        if m.crashed { s.append("it’s stopped itself: it’s crashed") }
        if m.fullSpeed { s.append(String(format: "%.1f× speed", m.speed)) }
        return s.joined(separator: " · ")
    }

    // MARK: Along the top

    private static func toolbar(_ title: WindowTitle) -> HeaderBar {
        let bar = HeaderBar(title: title)
        func button(_ icon: String, _ help: String, _ id: String) -> Button { Button(icon: icon).action("app." + id).tooltip(help) }
        func split(_ icon: String, _ help: String, _ id: String, _ entries: @escaping () -> [MenuEntry]) -> SplitButton {
            let b = SplitButton(icon: icon, menu: Menu(entries: [])) { Commands.all.first { $0.id == id }?.run() }
            Commands.live(b, entries) { b.setMenu($0) }
            return b.tooltip(help)
        }
        let pause = button("media-playback-pause-symbolic", "Pause", "pause"), record = button("media-record-symbolic", "Record a movie", "record")
        pause.track { pause.iconName = m.paused ? "media-playback-start-symbolic" : "media-playback-pause-symbolic"; pause.tooltip(m.paused ? "Resume" : "Pause") }
        record.track { record.iconName = m.recording == nil ? "media-record-symbolic" : "media-playback-stop-symbolic"; record.setStyle("error", m.recording != nil); record.tooltip(m.recording == nil ? "Record a movie" : "Stop recording") }
        let speed = ToggleButton(icon: "media-seek-forward-symbolic").action("app.speed").tooltip("Run as fast as possible")
        let state = split("document-save-symbolic", "Save where you are", "quick-save") { Commands.states }
        let rewind = split("media-seek-backward-symbolic", "Go back 5 seconds", "back-5") { [MenuSection { Commands.items("back-1", "back-5", "back-30") }, MenuSection { Commands.item("timeline") }] }
        rewind.track { rewind.isEnabled = Commands.isOn("back-5") }
        state.track { state.isEnabled = m.isOn }
        for b in [button("view-grid-symbolic", "The Game Library", "library"), split("document-open-symbolic", "Open a cartridge", "open") { Commands.cartridge },
                  button("view-refresh-symbolic", "Press the reset button", "reset"), rewind, pause, speed] as [Widget] { bar.start(b) }
        let menu = MenuButton(icon: "open-menu-symbolic").primary().tooltip("Menu")
        Commands.live(menu, { Commands.main }) { menu.menu = $0 }
        bar.end(menu)
        bar.end(Box(.horizontal, spacing: 10) {
            agentLight()
            light("POWER", Paint(1, 0.23, 0.19)) { m.isOn }
            light("SAVE", Paint(1, 0.6, 0.1)) { m.saving }
        }.margin(horizontal: 8))
        for b in [state, record, button("camera-photo-symbolic", "Save a screenshot", "screenshot")] as [Widget] { bar.end(b) }
        return bar
    }
    private static func bulb(_ name: String, _ colour: Paint, _ on: @escaping () -> Bool) -> Box {
        weak var me: DrawingArea?
        let d = DrawingArea(width: 11, height: 11) { c, w, h in
            let lit = on()
            if lit { c.paint(colour, 0.3); c.circle(Double(w) / 2, Double(h) / 2, radius: 5.5); c.fill(); c.paint(colour) } else if let me { c.foreground(of: me, alpha: 0.25) }
            c.circle(Double(w) / 2, Double(h) / 2, radius: 3.5)
            c.fill()
        }
        me = d
        d.align(horizontal: GTK_ALIGN_CENTER)
        let b = Box(.vertical, spacing: 1) { d; Label(name, style: "light-label") }.align(vertical: GTK_ALIGN_CENTER)
        b.track { b.accessibleLabel("\(name) light \(on() ? "on" : "off")"); d.queueDraw() }
        return b
    }
    private static func light(_ name: String, _ colour: Paint, _ on: @escaping () -> Bool) -> Widget { bulb(name, colour, on) }
    /// An agent's attached; and it's lit while it's doing something.
    private static func agentLight() -> Widget {
        let log = AgentLog.shared, b = Button(child: bulb("MCP", Paint(0.2, 0.82, 0.35)) { AgentLog.shared.callsRunning > 0 }) { Windows.open(.agentLog) }.style("flat")
        b.track {
            b.isVisible = log.connections > 0
            b.tooltip(log.connections == 1 ? "An AI agent is attached: click for the activity log" : "\(log.connections) AI agents are attached: click for the activity log")
        }
        return b
    }

    /// The window at so many times 256 x 224, as a television had it.
    static func size(_ n: Int) {
        guard let w = Windows.existing(.console), let area, !w.isFullscreen else { return }
        w.setDefaultSize(width: Int32(max(480, 438 * n)), height: Int32(336 * n) + w.height - area.height)
    }
    static func toggleFullScreen() { if let w = Windows.existing(.console) { w.isFullscreen.toggle() } }

    // MARK: The screen

    private static func screen() -> GLArea {
        let a = GLArea(), r = Renderer()
        m.renderer = r
        a.focusable(true).expand()
        a.onRealize {
            a.makeCurrent()
            if let e = a.errorMessage { return NSLog("\(App.name): there’s no OpenGL: \(e)") }
            r.setUp()
        }
        a.onUnrealize { a.makeCurrent(); r.tearDown() }
        a.onRender { r.draw(width: Int(a.width * a.scale), height: Int(a.height * a.scale)); return true }
        a.onTick { _ in if r.isBehind { a.queueRender() }; return true }
        a.track {
            let s = AppSettings.shared
            _ = (s.displayStyle, s.squarePixels)
            a.queueRender()
        }

        let keys = KeyController(), pressed = Pressed(), mouse = CapturedMouse(a)
        keys.onPressed { value, code, state in
            // (Shortcuts are the menus'.)
            if state.rawValue & (GDK_CONTROL_MASK.rawValue | GDK_ALT_MASK.rawValue | GDK_SUPER_MASK.rawValue) != 0, !PCKeys.modifiers.contains(PCKeys.macCode(code) ?? 0) { return false }
            if value == UInt32(GDK_KEY_Escape), mouse.isCaptured { mouse.isCaptured = false; return true }
            if value == UInt32(GDK_KEY_Escape), let w = Windows.existing(.console), w.isFullscreen { w.isFullscreen = false; return true }
            guard let k = PCKeys.macCode(code), InputCenter.shared.key(k, down: true) else { return false }
            pressed.keys.insert(code)
            return true
        }
        keys.onReleased { _, code, _ in if pressed.keys.remove(code) != nil, let k = PCKeys.macCode(code) { _ = InputCenter.shared.key(k, down: false) } }
        a.add(keys)
        let focus = FocusController()
        focus.onLeave { mouse.isCaptured = false; pressed.keys = []; InputCenter.shared.releaseKeys() }
        a.add(focus)
        // (Taken out, or changed for a pad.)
        a.track { if !m.isOn || !InputCenter.shared.hasMouse { mouse.isCaptured = false } }
        return a
    }
    private final class Pressed { var keys: Set<UInt32> = [] }
}

/// The computer's mouse, as the console's until it's released.
@MainActor
final class CapturedMouse {
    private unowned let area: GLArea
    private var last: (x: Double, y: Double)?, held: [UInt32: PadButtons] = [:]

    var isCaptured = false {
        didSet {
            guard isCaptured != oldValue else { return }
            area.cursor(isCaptured ? "none" : nil)
            if isCaptured { Machine.shared.say("The mouse is the console’s: Esc gets it back") } else {
                held.values.forEach { InputCenter.shared.mouse($0, down: false) }
                (last, held) = (nil, [:])
            }
        }
    }

    init(_ a: GLArea) {
        area = a
        // (GTK can't hold the pointer still with Wayland, so it's followed while it's over the picture.)
        let motion = MotionController()
        motion.onMotion { [unowned self] x, y in
            guard isCaptured else { return }
            if let l = last { InputCenter.shared.mouseMoved(dx: x - l.x, dy: y - l.y) }
            last = (x, y)
        }
        motion.onLeave { [unowned self] in last = nil }
        a.add(motion)
        let clicks = ClickGesture(button: 0)
        clicks.onPressed { [unowned self, unowned clicks] _, x, y in
            area.grabFocus()
            guard InputCenter.shared.hasMouse, Machine.shared.isOn else { return }
            if !isCaptured { isCaptured = true; last = (x, y); return }
            // (A click with Ctrl is the right button, as on the Mac.)
            let ctrl = gtk_event_controller_get_current_event_state(cast(clicks.controller)).rawValue & GDK_CONTROL_MASK.rawValue != 0
            let n = clicks.currentButton, b: PadButtons? = n == 1 ? ctrl ? .mouseRight : .mouseLeft : n == 3 ? .mouseRight : nil
            guard let b else { return }
            held[n] = b
            InputCenter.shared.mouse(b, down: true)
        }
        clicks.onReleased { [unowned self, unowned clicks] _, _, _ in
            if let b = held.removeValue(forKey: clicks.currentButton) { InputCenter.shared.mouse(b, down: false) }
        }
        a.add(clicks)
        a.keep(clicks)
        a.keep(self)
    }
}

extension PCKeys {
    static let modifiers: Set<UInt16> = [54, 55, 56, 57, 58, 59, 60, 61, 62]
}

/// The window, with nothing in the console.
@MainActor
enum EmptySlot {
    static func make() -> Widget {
        let programs = Box(.horizontal, spacing: 14) {
            for p in Included.all {
                Button(child: Cover(.drawn(title: p.title, detail: p.detail, hue: p.hue), size: 116)) { if let u = p.url { Machine.shared.open(u) } }.style("flat", "tile").tooltip(p.about).accessibleLabel(p.title)
            }
        }.align(horizontal: GTK_ALIGN_CENTER)
        return Box(.vertical, spacing: 18) {
            LittleButtons.make(26)
            Label("Put a cartridge in", style: "title-1").centred()
            Label("Drop a ROM here, or open one. Or try something that comes with \(App.name).", style: "dim-label").wrap().centred()
            Box(.horizontal, spacing: 8) {
                Button("Game Library").action("app.library").style("pill")
                Button("Open…").action("app.open").style("pill", "suggested-action")
            }.align(horizontal: GTK_ALIGN_CENTER)
            programs
        }.align(vertical: GTK_ALIGN_CENTER).wrapped("slot")
    }
}

extension Widget {
    /// In something that fills the space it's given, with a style.
    @MainActor func wrapped(_ style: String) -> Widget { Box(.vertical) { self.expand(vertical: true) }.expand().style(style) }
}

/// The last minute, as pictures to go back to.
@MainActor
enum RewindDialog {
    static func show(over w: Window) {
        let m = Machine.shared, wasPaused = m.paused
        m.pause()
        Task { @MainActor in
            let size = SNES.thumbnailSize
            let r = try? await m.host?.answer({ s -> (UInt64, [(UInt64, [UInt32])]) in
                let n = (s.object("timeline")["snapshots"] as? [Any])?.count ?? 0
                return (s.now, (0..<n).map { let t = s.thumbnail($0); return (t.at, t.pixels) })
            })
            // (It may have been thought better of.)
            guard m.showingTimeline else { if !wasPaused { m.resume() }; return }
            let (now, all) = r ?? (0, []), hz = m.host?.hz ?? 1
            let shots = all.compactMap { s in CGImage.pixels(s.1, width: size.width, height: size.height).map { (at: s.0, image: $0) } }
            present(over: w, shots, now, hz, wasPaused)
        }
    }

    private static func present(over w: Window, _ shots: [(at: UInt64, image: CGImage)], _ now: UInt64, _ hz: Double, _ wasPaused: Bool) {
        let m = Machine.shared, big = DotView(), when = Label("", style: "dim-label", "numeric")
        var chosen = max(0, shots.count - 1), went = false
        let step = max(1, shots.count / 12), strip = Box(.horizontal, spacing: 2).homogeneous()
        var little: [(Int, DrawingArea)] = []
        big.shape = 4 / 3 * Double(SNES.thumbnailSize.height) / Double(SNES.thumbnailSize.width)
        let slider = Scale(value: Double(chosen), range: 0...Double(max(1, shots.count - 1))) { pick(Int($0)) }.drawValue(false).accessibleLabel("When")
        func pick(_ n: Int) {
            guard shots.indices.contains(n) else { return }
            chosen = n
            big.show(shots[n].image)
            when.text = String(format: "%.1f seconds ago", Double(now - shots[n].at) / hz)
            little.forEach { $0.1.queueDraw() }
        }
        for n in stride(from: 0, to: shots.count, by: step) {
            let i = PlatformImage(shots[n].image)
            let d = DrawingArea(width: 40, height: 30) { c, w, h in
                // (With only a few, there's more room than they need.)
                let wide = min(Double(w), Double(h) * 40 / 30), tall = wide * 30 / 40, x = (Double(w) - wide) / 2, y = (Double(h) - tall) / 2
                c.image(i, x: x, y: y, width: wide, height: tall)
                if abs(n - chosen) < step / 2 + 1 { c.accent(); c.rectangle(x + 1, y + 1, wide - 2, tall - 2); c.stroke(width: 2) }
            }
            d.onClick { _, _, _ in slider.value = Double(n); pick(n) }
            little.append((n, d))
            strip.append(d)
        }
        big.area.size(width: 480, height: 360)
        pick(chosen)
        let go = Button("Go Back Here").style("suggested-action"), cancel = Button("Cancel")
        let content: Widget = shots.isEmpty ? StatusPage(icon: "media-seek-backward-symbolic", title: "Nothing to go back to yet", description: "Play for a moment first.")
            : Box(.vertical, spacing: 12) { big.area; strip; slider; when }.margin(horizontal: 18, vertical: 12)
        go.isEnabled = !shots.isEmpty
        let d = Dialog(title: "Rewind", content: ToolbarView(content: content).top(HeaderBar().showsWindowButtons(start: false, end: false).start(cancel).end(go)), width: 620)
        cancel.onClicked { d.close() }
        go.onClicked {
            went = true
            let at = shots[chosen].at
            m.host?.send { _ = try? $0.command("go_to", ["at": at]) }
            d.close()
        }
        d.onClosed {
            m.showingTimeline = false
            if went || !wasPaused { m.resume() }
        }
        d.defaultWidget(go)
        d.present(over: w)
        d.track { if !m.showingTimeline { d.close() } }
    }
}
