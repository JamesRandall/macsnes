import GameController
import SNESKit
import SwiftUI
import UniformTypeIdentifiers

struct SettingsView: View {
    var body: some View {
        TabView {
            Tab("General", systemImage: "gearshape") { GeneralSettings() }
            Tab("Picture & Sound", systemImage: "tv") { PictureSettings() }
            Tab("Controllers", systemImage: "gamecontroller") { ControllerSettings() }
        }
        .frame(width: 580)
    }
}

private struct GeneralSettings: View {
    @State private var s = AppSettings.shared
    @AppStorage(LaunchScreen.key, store: AppSettings.store) private var launch = LaunchScreen.preference
    var body: some View {
        Form {
            Picker("When MacSNES opens, show", selection: $launch) { ForEach(LaunchScreen.allCases) { Text($0.title).tag($0) } }
            Section("Console") {
                Picker(selection: $s.region) { Text("Whichever the cartridge is for").tag("auto"); Text("American and Japanese (NTSC, 60 Hz)").tag("ntsc"); Text("European (PAL, 50 Hz)").tag("pal") } label: { Text("Region"); Text("Changing it starts the game again.") }
                    .onChange(of: s.region) { Machine.shared.regionChanged() }
            }
            Section("Running") {
                Toggle(isOn: $s.rewindEnabled) { Text("Rewind"); Text("Keeps the last minute, to go back to and for the debugger’s backwards steps.") }.onChange(of: s.rewindEnabled) { Machine.shared.optionsChanged() }
                Toggle("Pause when MacSNES’s in the background", isOn: $s.pauseInBackground)
            }
            Section("AI Agents") {
                Toggle(isOn: $s.servesAgents) { Text("Let agents attach"); Text("Programs on this Mac, run by you, can work the console with MCP. Changes when MacSNES next opens.") }
            }
        }.formStyle(.grouped).fixedSize(horizontal: false, vertical: true)
    }
}

private struct PictureSettings: View {
    @State private var s = AppSettings.shared
    var body: some View {
        Form {
            Section("Picture") {
                Picker("Style", selection: $s.displayStyle) { ForEach(DisplayStyle.allCases) { Text($0.name).tag($0) } }.pickerStyle(.segmented)
                Toggle(isOn: $s.squarePixels) { Text("Square pixels"); Text("Otherwise they’re a little wide, as they were on a television.") }
            }
            Section("Sound") {
                Slider(value: $s.volume, in: 0...1) { Text("Volume") } minimumValueLabel: { Image(systemName: "speaker") } maximumValueLabel: { Image(systemName: "speaker.wave.3") }
                    .onChange(of: s.volume) { Machine.shared.applyVolume() }
                Toggle("Mute", isOn: $s.muted).onChange(of: s.muted) { Machine.shared.applyVolume() }
            }
        }.formStyle(.grouped).fixedSize(horizontal: false, vertical: true)
    }
}

private struct ControllerSettings: View {
    @State private var s = AppSettings.shared
    @State private var waiting: KeyAction?
    @State private var monitor: Any?
    @State private var connected: [String] = []
    private let columns = [GridItem(.flexible(), spacing: 20), GridItem(.flexible())]

    var body: some View {
        Form {
            Section {
                ForEach(0..<2) { i in
                    Picker("Port \(i + 1)", selection: $s.ports[i]) { ForEach(PortDevice.allCases) { Text($0.name).tag($0) } }
                        .onChange(of: s.ports[i]) { InputCenter.shared.update() }
                }
                if s.ports.contains(.mouse) { Slider(value: $s.mouseSpeed, in: 0.25...3) { Text("Mouse speed"); Text("Click the picture to use your mouse in the game; Esc gets it back.") } }
                LabeledContent("Connected", value: connected.isEmpty ? "None: the keyboard is player 1" : connected.joined(separator: ", "))
            } header: { Text("Controllers") } footer: { Text("Any controller that works with your Mac works here: the first is player 1, the second player 2.").foregroundStyle(.secondary) }
            Section {
                LazyVGrid(columns: columns, spacing: 6) {
                    ForEach(KeyAction.allCases) { a in
                        HStack {
                            Text(a.name)
                            Spacer()
                            Button(waiting == a ? "Press a key…" : keys(a)) { wait(a) }.frame(minWidth: 90).foregroundStyle(waiting == a ? Color.accentColor : .primary)
                        }.font(.callout)
                    }
                }
            } header: { HStack { Text("Keyboard"); Spacer(); Button("Restore Defaults") { s.keyMap = KeyAction.standard } } } footer: { Text("Delete clears a key.").foregroundStyle(.secondary) }
        }
        .formStyle(.grouped).frame(height: 520)
        .onAppear { list() }
        .onReceive(NotificationCenter.default.publisher(for: .GCControllerDidConnect)) { _ in list() }
        .onReceive(NotificationCenter.default.publisher(for: .GCControllerDidDisconnect)) { _ in list() }
        .onDisappear { stop() }
    }
    private func list() { connected = GCController.controllers().map { $0.vendorName ?? "Controller" } }
    private func keys(_ a: KeyAction) -> String {
        let k = s.keyMap.filter { $0.value == a }.keys.sorted().map(KeyAction.keyName)
        return k.isEmpty ? "—" : k.joined(separator: ", ")
    }
    private func wait(_ a: KeyAction) {
        stop()
        waiting = a
        monitor = NSEvent.addLocalMonitorForEvents(matching: [.keyDown, .flagsChanged]) { e in
            if e.type == .flagsChanged, e.modifierFlags.isDisjoint(with: [.shift, .control, .option]) { return e }
            var m = s.keyMap.filter { $0.value != a }
            if e.keyCode != 51 { m[e.keyCode] = a }
            if e.keyCode != 53 { s.keyMap = m }
            stop()
            return nil
        }
    }
    private func stop() { if let monitor { NSEvent.removeMonitor(monitor) }; monitor = nil; waiting = nil }
}
