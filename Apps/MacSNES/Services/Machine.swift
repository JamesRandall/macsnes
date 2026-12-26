import AppKit
import SNESAgent
import SNESKit
import SwiftUI
import UniformTypeIdentifiers

/// The console in the window: what the menus, toolbar, library and agents
/// all work.
@MainActor @Observable
final class Machine {
    static let shared = Machine()

    /// What's in the slot.
    struct Cartridge {
        var url: URL
        /// As the core describes it.
        var json: JSON
        /// Which of the consoles it's in, if it was said.
        var region: String?
        var chip: String { json["chip"] as? String ?? "" }
        var isSource: Bool { json["assembled"] as? Bool ?? false }
        /// What saves and states are filed under.
        var key: String { Machine.key(url) }
    }
    nonisolated static func key(_ u: URL) -> String { u.deletingPathExtension().lastPathComponent.replacingOccurrences(of: ":", with: "-") }

    @ObservationIgnored private(set) var host: EmulatorHost?
    @ObservationIgnored var renderer: Renderer?
    private(set) var cartridge: Cartridge?
    var isOn: Bool { cartridge != nil }
    private(set) var paused = false
    private(set) var fullSpeed = false
    /// Why the debugger stopped it, while it's stopped.
    private(set) var stopReason: String?
    private(set) var stopNumber = 0
    private(set) var recording: URL?
    @ObservationIgnored private var recorder: VideoRecorder?
    var error: String?
    /// A passing message over the picture.
    private(set) var notice: String?
    var showingTimeline = false
    private(set) var saving = false
    private(set) var crashed = false
    private(set) var speed = 0.0
    private(set) var hiddenLayers = 0
    private(set) var mutedVoices = 0
    @ObservationIgnored private var timer: Timer?
    @ObservationIgnored private var pausedByBackground = false
    @ObservationIgnored let debugger = DebuggerModel()

    nonisolated static let romTypes = ["sfc", "smc", "fig", "swc", "bs", "zip", "gz"]
    nonisolated static let sourceTypes = ["asm", "s", "65s"]
    nonisolated static let stateType = "macsnesstate"
    nonisolated static func canOpen(_ u: URL) -> Bool { (romTypes + sourceTypes + [stateType]).contains(u.pathExtension.lowercased()) }

    var title: String { cartridge.map { GameLibrary.shared.title(for: $0.url) } ?? "MacSNES" }

    // MARK: On and off

    /// Puts a cartridge in, and switches on.
    func start(_ u: URL, region: String? = nil) throws {
        let settings = AppSettings.shared
        let snes = try SNES(path: u.path, region: region ?? settings.region)
        switchOff()
        // What it had saved, before it looks.
        if let d = savedRAM(u) { snes.loadRAM(d) }
        _ = try? snes.command("options", ["rewind": settings.rewindEnabled])
        let c = Cartridge(url: u, json: snes.object("cartridge"), region: region)
        let h = EmulatorHost(snes: snes)
        h.onStop = { r, agent in Task { @MainActor in Machine.shared.stopped(r, byAgent: agent) } }
        let file = ramURL(u)
        h.onSaved = { d in
            do { try d.write(to: file, options: .atomic) } catch { let e = error.localizedDescription; Task { @MainActor in Machine.shared.error = "The game’s saves couldn’t be written: \(e)" } }
        }
        host = h
        consoles += 1
        cartridge = c
        (paused, stopReason, crashed, hiddenLayers, mutedVoices) = (false, nil, false, 0, 0)
        h.isUnlimited = fullSpeed
        applyVolume()
        InputCenter.shared.attach(h)
        timer = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { _ in MainActor.assumeIsolated { Machine.shared.tick() } }
        GameLibrary.shared.played(u)
        settings.remember(u)
        if !Included.all.contains(where: { $0.url?.path == u.path }) { NSDocumentController.shared.noteNewRecentDocumentURL(u) }
        debugger.changed(follow: true)
    }

    /// Takes the cartridge out, remembering where the game was.
    func switchOff() {
        guard let h = host else { return }
        saveResume()
        if recording != nil { toggleRecording() }
        h.shutDown()
        timer?.invalidate()
        host = nil
        InputCenter.shared.attach(nil)
        (cartridge, stopReason, notice, paused, saving) = (nil, nil, nil, false, false)
    }

    func optionsChanged() {
        let rewind = AppSettings.shared.rewindEnabled
        host?.send { _ = try? $0.command("options", ["rewind": rewind]) }
        InputCenter.shared.update()
    }
    func applyVolume() {
        let s = AppSettings.shared
        host?.audio.setVolume(s.muted ? 0 : Float(s.volume))
    }
    /// Backgrounds and sprites not to draw, by bits; and voices not to play.
    func hide(layers: Int) { hiddenLayers = layers; host?.send { _ = try? $0.command("options", ["hiddenLayers": layers]) } }
    func mute(voices: Int) { mutedVoices = voices; host?.send { _ = try? $0.command("options", ["mutedVoices": voices]) }; debugger.changed() }

    private func tick() {
        guard let p = host?.published else { return }
        if saving != p.saving { saving = p.saving }
        if crashed != p.crashed { crashed = p.crashed }
        let v = paused ? 0 : (p.speed * 20).rounded() / 20
        if speed != v { speed = v }
    }

    private func `do`(_ body: () throws -> Void) {
        do { try body() } catch { self.error = error.localizedDescription }
    }

    func say(_ s: String) {
        notice = s
        Task { try? await Task.sleep(for: .seconds(1.8)); if notice == s { notice = nil } }
    }

    // MARK: Cartridges

    /// Opens a cartridge or a state, as a double-click or a drop does.
    func open(_ u: URL, resume: Bool = false) {
        Windows.open(.console)
        self.do {
            if u.pathExtension.lowercased() == Self.stateType { try loadState(u); return }
            // (Read before it starts: switching this same game off writes a new one.)
            if cartridge?.url == u { switchOff() }
            let r = resumeURL(u), state = resume ? try? Data(contentsOf: r) : nil
            try start(u)
            if let state, let h = host {
                do { try h.ask { try $0.loadState(state) }; say("Picked up where you left off") } catch { say("Starting again: it’s changed since") }
            }
        }
    }

    func openCartridge() {
        let p = NSOpenPanel()
        p.allowedContentTypes = (Self.romTypes + Self.sourceTypes + [Self.stateType]).compactMap { UTType(filenameExtension: $0) }
        p.message = "Choose a ROM, or a program’s source"
        if p.runModal() == .OK, let u = p.url { open(u) }
    }

    func eject() { switchOff() }
    func reset() { host?.send { _ = try? $0.command("reset") }; resume(); say("Reset") }
    func powerCycle() { host?.send { _ = try? $0.command("power_cycle") }; resume(); say("Off and on again") }
    /// The same again: a program that's changed is assembled afresh.
    func reload() {
        guard let c = cartridge else { return }
        self.do { try start(c.url, region: c.region); say(c.isSource ? "Assembled again" : "Started again") }
    }
    func regionChanged() { if cartridge?.region == nil { reload() } }

    // MARK: Running

    func togglePause() { if paused { resume() } else { pause() } }
    func pause() { guard isOn else { return }; host?.isPaused = true; paused = true; debugger.changed() }
    func resume() {
        paused = false
        stopReason = nil
        host?.isPaused = false
        debugger.changed()
    }
    func toggleSpeed() { fullSpeed.toggle(); host?.isUnlimited = fullSpeed }
    /// Debuggers attached from outside, which show where it stopped themselves.
    @ObservationIgnored var debuggers = 0
    /// How many there have been: windows that look inside begin again with each.
    private(set) var consoles = 0
    private func stopped(_ r: [String: Any], byAgent: Bool) {
        paused = true
        stopReason = r["text"] as? String ?? "Stopped"
        stopNumber += 1
        debugger.changed(follow: true)
        if r["kind"] as? String == "breakpoint", !byAgent, debuggers == 0 { Windows.open(.debugger) }
    }
    /// It was stopped or set going by someone else (an agent).
    func sync() {
        paused = host?.isPaused ?? false
        if !paused { stopReason = nil }
        debugger.changed(follow: paused)
    }

    func background(_ away: Bool) {
        guard AppSettings.shared.pauseInBackground, isOn else { return }
        if away, !paused { pausedByBackground = true; pause() } else if !away, pausedByBackground { pausedByBackground = false; resume() }
    }

    func rewind(_ seconds: Double) {
        guard let h = host else { return }
        self.do { _ = try h.ask { try $0.command("rewind", ["seconds": seconds]) }; say("Back \(Int(seconds)) second\(seconds == 1 ? "" : "s")"); debugger.changed(follow: true) }
    }

    // MARK: States

    private func stateFolder(_ key: String) -> URL { AppSettings.folder("States/\(key)") }
    private func resumeURL(_ u: URL) -> URL { stateFolder(Self.key(u)).appendingPathComponent("Resume.\(Self.stateType)") }
    func hasResume(_ u: URL) -> Bool { FileManager.default.fileExists(atPath: AppSettings.folder.appendingPathComponent("States/\(Self.key(u))/Resume.\(Self.stateType)").path) }

    private func saveResume() {
        guard let h = host, let c = cartridge, Double(h.published.now) > h.hz * 10 else { return }
        try? h.ask { $0.saveState() }.write(to: resumeURL(c.url))
    }

    private func saveState(_ u: URL) throws {
        guard let h = host, let c = cartridge else { return }
        let state = try h.ask { $0.saveState() }
        let info: [String: Any] = ["cartridge": c.url.path, "title": title, "date": Date().timeIntervalSince1970,
                                   "picture": h.published.picture.television?.png?.base64EncodedString() ?? "", "state": state.count]
        // A line of JSON about it, then the state.
        var d = try JSONSerialization.data(withJSONObject: info)
        d.append(0x0A)
        d.append(try (state as NSData).compressed(using: .lz4) as Data)
        try d.write(to: u)
    }

    private func loadState(_ u: URL) throws {
        let d = try Data(contentsOf: u)
        guard d.first == UInt8(ascii: "{"), let nl = d.firstIndex(of: 0x0A), let info = try JSONSerialization.jsonObject(with: d[..<nl]) as? [String: Any] else {
            throw SNESError("“\(u.lastPathComponent)” isn’t one of MacSNES’s states.")
        }
        let state = try (Data(d[(nl + 1)...]) as NSData).decompressed(using: .lz4) as Data
        // Its cartridge, if that isn't the one in.
        if let p = info["cartridge"] as? String, p != cartridge?.url.path {
            guard FileManager.default.fileExists(atPath: p) else { throw SNESError("This state needs “\((p as NSString).lastPathComponent)”, which isn’t where it was.") }
            try start(URL(fileURLWithPath: p))
        }
        try host?.ask { try $0.loadState(state) }
        debugger.changed(follow: true)
    }

    func quickURL(_ slot: Int) -> URL { AppSettings.folder.appendingPathComponent("States/\(cartridge?.key ?? "none")/Quick \(slot).\(Self.stateType)") }
    func quickSave(_ slot: Int = 1) {
        guard let c = cartridge else { return }
        _ = stateFolder(c.key)
        self.do { try saveState(quickURL(slot)); say("Saved\(slot > 1 ? " in slot \(slot)" : "")") }
    }
    func quickLoad(_ slot: Int = 1) {
        guard FileManager.default.fileExists(atPath: quickURL(slot).path) else { return say("Nothing’s been saved\(slot > 1 ? " in slot \(slot)" : "") yet") }
        self.do { try loadState(quickURL(slot)); say("Loaded") }
    }
    func saveStateAs() {
        let p = NSSavePanel()
        p.nameFieldStringValue = "\(title).\(Self.stateType)"
        if p.runModal() == .OK, let u = p.url { self.do { try saveState(u) } }
    }
    func loadStateFrom() {
        let p = NSOpenPanel()
        p.allowedContentTypes = [UTType(filenameExtension: Self.stateType)].compactMap(\.self)
        if p.runModal() == .OK, let u = p.url { self.do { try loadState(u) } }
    }

    // MARK: What the cartridge keeps

    static var savesFolder: URL { AppSettings.folder("Saves") }
    func ramURL(_ u: URL) -> URL { Self.savesFolder.appendingPathComponent(Self.key(u) + ".srm") }
    /// Ours; or to begin with, another emulator's, beside the ROM.
    private func savedRAM(_ u: URL) -> Data? {
        [ramURL(u), u.deletingPathExtension().appendingPathExtension("srm")].lazy.compactMap { try? Data(contentsOf: $0) }.first { !$0.isEmpty }
    }
    func exportRAM() {
        guard let h = host, let c = cartridge else { return }
        let p = NSSavePanel()
        p.nameFieldStringValue = c.key + ".srm"
        if p.runModal() == .OK, let u = p.url { self.do { try h.ask { $0.ram }.write(to: u) } }
    }
    func importRAM() {
        guard let h = host else { return }
        let p = NSOpenPanel()
        p.message = "Choose a saved game: a .srm file from this or another emulator"
        guard p.runModal() == .OK, let u = p.url else { return }
        self.do {
            let d = try Data(contentsOf: u)
            try h.ask { s in
                guard s.loadRAM(d) else { throw SNESError("This cartridge has nowhere to put it.") }
                try s.command("reset")
            }
            resume()
            say("Loaded, and reset")
        }
    }
    func clearRAM() { self.do { try host?.ask { _ = try $0.command("clear_ram") }; resume(); say("Cleared, and off and on again") } }

    // MARK: Pictures and movies

    private func newFile(_ kind: String, _ ext: String) -> URL {
        let f = Date.now.formatted(.iso8601.year().month().day().time(includingFractionalSeconds: false).timeSeparator(.omitted)).replacingOccurrences(of: "T", with: " at ")
        let folder = AppSettings.isSelfTest ? AppSettings.folder : URL.picturesDirectory.appendingPathComponent("MacSNES")
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        return folder.appendingPathComponent("\(title.replacingOccurrences(of: "/", with: "-")) \(kind) \(f).\(ext)")
    }
    func screenshot() {
        guard let png = host?.published.picture.television?.png else { return }
        let u = newFile("Screenshot", "png")
        self.do { try png.write(to: u); say("Saved to Pictures ▸ MacSNES") }
    }
    func copyScreenshot() {
        guard let i = host?.published.picture.television else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.writeObjects([NSImage(cgImage: i, size: .zero)])
        say("Copied")
    }
    func toggleRecording() {
        if let r = recorder {
            host?.setRecorder(nil)
            (recorder, recording) = (nil, nil)
            Task { do { try await r.finish(); say("Saved to Pictures ▸ MacSNES") } catch { self.error = error.localizedDescription } }
        } else {
            self.do {
                let r = try VideoRecorder(url: newFile("Movie", "mp4"), hz: host?.hz ?? 21_477_272)
                (recorder, recording) = (r, r.url)
                host?.setRecorder(r)
            }
        }
    }
}

/// The app's windows, opened from anywhere.
@MainActor
enum Windows {
    enum ID: String { case welcome, console, library, debugger, video = "video-memory", chips, cartridge, agentSetup = "mcp-setup", agentLog = "mcp-log", whatsNew = "whats-new" }
    static var action: OpenWindowAction?
    static var dismiss: DismissWindowAction?
    static func adopt(_ open: OpenWindowAction, _ dismiss: DismissWindowAction) {
        let first = action == nil
        (action, self.dismiss) = (open, dismiss)
        if first { Task { AppDelegate.ready() } }
    }
    static func open(_ id: ID) {
        action?(id: id.rawValue)
        NSApp.activate()
    }
}
