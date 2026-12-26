import SNESKit
import SwiftUI

/// The console's window: the television, and the toolbar.
struct ConsoleWindow: View {
    @State private var machine = Machine.shared
    @State private var settings = AppSettings.shared

    var body: some View {
        ZStack {
            Color.black
            ConsoleView(machine: machine)
                .opacity(machine.isOn ? 1 : 0)
            if !machine.isOn { EmptySlot(machine: machine) }
            if machine.stopReason != nil || machine.paused { pausedBadge }
            if let n = machine.notice {
                Text(n)
                    .font(.headline)
                    .padding(.horizontal, 16).padding(.vertical, 9)
                    .glassEffect()
                    .frame(maxHeight: .infinity, alignment: .bottom)
                    .padding(.bottom, 24)
                    .transition(.opacity)
            }
        }
        .animation(.easeOut(duration: 0.2), value: machine.notice)
        .frame(minWidth: 480, minHeight: 368)
        .navigationTitle(machine.title)
        .navigationSubtitle(subtitle)
        .toolbar(id: "console") { ConsoleToolbar(machine: machine) }
        .sheet(isPresented: $machine.showingTimeline) { RewindSheet(machine: machine) }
        .alert("MacSNES", isPresented: Binding(get: { machine.error != nil }, set: { if !$0 { machine.error = nil } })) { Button("OK") {} } message: { Text(machine.error ?? "") }
        .onDisappear { machine.switchOff() }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didResignActiveNotification)) { _ in machine.background(true) }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in machine.background(false) }
    }

    private var subtitle: String {
        guard let c = machine.cartridge else { return "No cartridge" }
        var s = [c.isSource ? "Assembled from source" : "", ["", "NTSC", "PAL"][machine.host?.published.picture.isPAL == true ? 2 : 1], c.chip].filter { !$0.isEmpty }
        if machine.crashed { s.append("it’s stopped itself: it’s crashed") }
        if machine.fullSpeed { s.append("\(machine.speed.formatted(.number.precision(.fractionLength(1))))× speed") }
        return s.joined(separator: " · ")
    }

    private var pausedBadge: some View {
        Button { machine.stopReason == nil ? machine.resume() : Windows.open(.debugger) } label: {
            Label(machine.stopReason ?? "Paused", systemImage: machine.stopReason == nil ? "pause.fill" : "ladybug.fill")
                .font(.callout.weight(.semibold)).lineLimit(1)
                .padding(.horizontal, 14).padding(.vertical, 8)
        }
        .buttonStyle(.plain)
        .glassEffect(.regular.interactive())
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .padding(14)
    }
}

struct ConsoleToolbar: CustomizableToolbarContent {
    let machine: Machine

    var body: some CustomizableToolbarContent {
        ToolbarItem(id: "library", placement: .navigation) {
            Button { Windows.open(.library) } label: { Label("Library", systemImage: "books.vertical") }.help("The Game Library")
        }
        ToolbarItem(id: "cartridge") {
            Menu { CartridgeItems(machine: machine) } label: { Label("Cartridge", systemImage: "rectangle.portrait.on.rectangle.portrait") } primaryAction: { machine.openCartridge() }
                .help("Open a cartridge; hold for more")
        }
        ToolbarItem(id: "reset") {
            Button { machine.reset() } label: { Label("Reset", systemImage: "arrow.counterclockwise") }.help("Press the reset button")
        }
        ToolbarItem(id: "power", showsByDefault: false) {
            Button { machine.powerCycle() } label: { Label("Power Cycle", systemImage: "power") }.help("Switch off and on again")
        }
        ToolbarItem(id: "rewind") {
            Menu {
                ForEach([1.0, 5, 30], id: \.self) { s in Button("Back \(Int(s)) Second\(s == 1 ? "" : "s")") { machine.rewind(s) } }
                Divider()
                Button("Timeline…") { machine.showingTimeline = true }
            } label: { Label("Rewind", systemImage: "backward.fill") } primaryAction: { machine.rewind(5) }
                .disabled(!AppSettings.shared.rewindEnabled)
                .help("Go back 5 seconds; hold for more")
        }
        ToolbarItem(id: "pause") {
            Button { machine.togglePause() } label: { Label(machine.paused ? "Resume" : "Pause", systemImage: machine.paused ? "play.fill" : "pause.fill") }
                .help(machine.paused ? "Resume" : "Pause")
        }
        ToolbarItem(id: "speed") {
            Toggle(isOn: Binding(get: { machine.fullSpeed }, set: { _ in machine.toggleSpeed() })) { Label("Full Speed", systemImage: "hare") }.help("Run as fast as possible")
        }
        ToolbarItem(id: "mute", showsByDefault: false) {
            Toggle(isOn: Binding(get: { AppSettings.shared.muted }, set: { AppSettings.shared.muted = $0; machine.applyVolume() })) {
                Label("Mute", systemImage: AppSettings.shared.muted ? "speaker.slash" : "speaker.wave.2")
            }.help("Mute the sound")
        }
        ToolbarItem(id: "screenshot") {
            Button { machine.screenshot() } label: { Label("Screenshot", systemImage: "camera") }.help("Save a screenshot")
        }
        ToolbarItem(id: "record") {
            Button { machine.toggleRecording() } label: {
                Label(machine.recording == nil ? "Record" : "Stop Recording", systemImage: machine.recording == nil ? "record.circle" : "stop.circle.fill")
                    .foregroundStyle(machine.recording == nil ? Color.primary : Color.red)
            }.help(machine.recording == nil ? "Record a movie" : "Stop recording")
        }
        ToolbarItem(id: "state") {
            Menu { StateItems(machine: machine) } label: { Label("Save State", systemImage: "square.and.arrow.down.on.square") } primaryAction: { machine.quickSave() }
                .help("Save where you are; hold for more")
        }
        ToolbarItem(id: "display", showsByDefault: false) {
            Menu { DisplayItems() } label: { Label("Display", systemImage: "tv") }.help("Display style")
        }
        ToolbarItem(id: "debugger", showsByDefault: false) {
            Button { Windows.open(.debugger) } label: { Label("Debugger", systemImage: "ladybug") }.help("Open the debugger")
        }
        ToolbarItem(id: "video", showsByDefault: false) {
            Button { Windows.open(.video) } label: { Label("Video Memory", systemImage: "square.grid.3x3.square") }.help("Look inside video memory")
        }
        ToolbarItem(id: "lights", placement: .primaryAction) {
            HStack(spacing: 10) {
                AgentLight()
                Light(label: "POWER", on: machine.isOn, colour: .red)
                Light(label: "SAVE", on: machine.saving, colour: .orange)
            }
            .padding(.horizontal, 8)
        }
    }
}

struct Light: View {
    let label: String, on: Bool, colour: Color
    var body: some View {
        VStack(spacing: 2) {
            Circle().fill(on ? colour : Color.secondary.opacity(0.25)).shadow(color: on ? colour.opacity(0.8) : .clear, radius: 3).frame(width: 7, height: 7)
            Text(label).font(.system(size: 8, weight: .medium)).foregroundStyle(.secondary)
        }
        .accessibilityElement()
        .accessibilityLabel("\(label) light \(on ? "on" : "off")")
    }
}

struct CartridgeItems: View {
    let machine: Machine
    var body: some View {
        Button("Open Cartridge…") { machine.openCartridge() }
        Menu("Included") { IncludedItems(machine: machine) }
        Button(machine.cartridge?.isSource == true ? "Assemble Again" : "Start Again") { machine.reload() }.disabled(!machine.isOn)
        Button("Eject") { machine.eject() }.disabled(!machine.isOn)
        Divider()
        RecentItems(machine: machine)
        Divider()
        Button("About This Cartridge") { Windows.open(.cartridge) }.disabled(!machine.isOn)
    }
}

struct IncludedItems: View {
    let machine: Machine
    var body: some View { ForEach(Included.all) { p in Button(p.title) { if let u = p.url { machine.open(u) } } } }
}

/// The window, with nothing in the console.
private struct EmptySlot: View {
    let machine: Machine
    var body: some View {
        VStack(spacing: 18) {
            ButtonStripe(size: 26)
            Text("Put a cartridge in").font(.largeTitle.bold())
            Text("Drop a ROM here, or open one. Or try something that comes with MacSNES.").foregroundStyle(.secondary)
            HStack {
                Button("Game Library") { Windows.open(.library) }
                Button("Open…") { machine.openCartridge() }.buttonStyle(.borderedProminent)
            }.controlSize(.large)
            HStack(spacing: 14) {
                ForEach(Included.all) { p in
                    Button { if let u = p.url { machine.open(u) } } label: {
                        DrawnCover(title: p.title, detail: p.detail, hue: p.hue).frame(width: 116, height: 116).clipShape(RoundedRectangle(cornerRadius: 9))
                    }.buttonStyle(.plain).help(p.about)
                }
            }.padding(.top, 10)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(RadialGradient(colors: [Color.purple.opacity(0.28), .black], center: .center, startRadius: 0, endRadius: 520))
        .environment(\.colorScheme, .dark)
        .dropDestination(for: URL.self) { u, _ in
            guard let f = u.first(where: Machine.canOpen) else { return false }
            machine.open(f)
            return true
        }
    }
}

struct RecentItems: View {
    let machine: Machine
    var body: some View {
        ForEach(AppSettings.shared.recentGames.prefix(10), id: \.self) { p in
            Button(GameLibrary.tidy(((p as NSString).lastPathComponent as NSString).deletingPathExtension)) { machine.open(URL(fileURLWithPath: p)) }
        }
    }
}

struct StateItems: View {
    let machine: Machine
    var body: some View {
        ForEach(1..<5) { i in Button("Save to Slot \(i)") { machine.quickSave(i) } }
        Divider()
        ForEach(1..<5) { i in
            let there = FileManager.default.fileExists(atPath: machine.quickURL(i).path)
            Button("Load Slot \(i)") { machine.quickLoad(i) }.disabled(!there)
        }
        Divider()
        Button("Save State As…") { machine.saveStateAs() }
        Button("Load State…") { machine.loadStateFrom() }
    }
}

struct DisplayItems: View {
    @State private var settings = AppSettings.shared
    var body: some View {
        Picker("Display", selection: $settings.displayStyle) { ForEach(DisplayStyle.allCases) { Text($0.name).tag($0) } }.pickerStyle(.inline)
        Toggle("Square Pixels", isOn: $settings.squarePixels)
    }
}

/// The last minute, as pictures to go back to.
struct RewindSheet: View {
    let machine: Machine
    @Environment(\.dismiss) private var dismiss
    @State private var shots: [(at: UInt64, image: CGImage)] = []
    @State private var now: UInt64 = 0
    @State private var chosen = 0.0
    @State private var hz = 21_477_272.0
    @State private var wasPaused = false

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Rewind").font(.title2.bold())
            if shots.isEmpty {
                ContentUnavailableView("Nothing to go back to yet", systemImage: "backward.fill", description: Text("Play for a moment first."))
            } else {
                let i = min(Int(chosen), shots.count - 1)
                Image(decorative: shots[i].image, scale: 1).resizable().interpolation(.medium).aspectRatio(4 / 3, contentMode: .fit)
                    .clipShape(RoundedRectangle(cornerRadius: 10))
                HStack(spacing: 2) {
                    ForEach(Array(stride(from: 0, to: shots.count, by: max(1, shots.count / 12))), id: \.self) { n in
                        Image(decorative: shots[n].image, scale: 1).resizable().aspectRatio(4 / 3, contentMode: .fit)
                            .overlay { if abs(n - i) < max(1, shots.count / 12) / 2 + 1 { Rectangle().strokeBorder(.tint, lineWidth: 2) } }
                            .onTapGesture { chosen = Double(n) }
                    }
                }
                Slider(value: $chosen, in: 0...Double(max(1, shots.count - 1)), step: 1) { Text("When") }.labelsHidden()
                Text("\((Double(now - shots[i].at) / hz).formatted(.number.precision(.fractionLength(1)))) seconds ago").foregroundStyle(.secondary).monospacedDigit()
            }
            HStack {
                Spacer()
                Button("Cancel", role: .cancel) { if !wasPaused { machine.resume() }; dismiss() }.keyboardShortcut(.cancelAction)
                Button("Go Back Here") {
                    let at = shots[min(Int(chosen), shots.count - 1)].at
                    machine.host?.send { _ = try? $0.command("go_to", ["at": at]) }
                    machine.resume()
                    dismiss()
                }.keyboardShortcut(.defaultAction).disabled(shots.isEmpty)
            }
        }
        .padding(22)
        .frame(width: 620)
        .task {
            wasPaused = machine.paused
            machine.pause()
            let size = SNES.thumbnailSize
            guard let r = try? await machine.host?.answer({ s -> (UInt64, [(UInt64, [UInt32])]) in
                let n = (s.object("timeline")["snapshots"] as? [Any])?.count ?? 0
                return (s.now, (0..<n).map { let t = s.thumbnail($0); return (t.at, t.pixels) })
            }) else { return }
            now = r.0
            hz = machine.host?.hz ?? hz
            shots = r.1.compactMap { s in CGImage.pixels(s.1, width: size.width, height: size.height).map { (s.0, $0) } }
            chosen = Double(max(0, shots.count - 1))
        }
    }
}
