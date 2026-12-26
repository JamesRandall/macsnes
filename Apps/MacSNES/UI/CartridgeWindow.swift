import SNESKit
import SwiftUI

/// What's in the slot: what the cartridge says about itself, and what it's kept.
struct CartridgeWindow: View {
    @State private var machine = Machine.shared
    @State private var clearing = false

    var body: some View {
        Group {
            if let c = machine.cartridge {
                let j = c.json, ram = j["ram"] as? Int ?? 0, battery = j["battery"] as? Bool ?? false
                Form {
                    Section("Cartridge") {
                        LabeledContent("Calls itself", value: words(j["title"]))
                        LabeledContent("Sold in", value: words(j["region"]))
                        if !words(j["code"]).isEmpty { LabeledContent("Code", value: words(j["code"])) }
                        LabeledContent("Version", value: "1.\(j["version"] as? Int ?? 0)")
                        LabeledContent("File") { Button(c.url.lastPathComponent) { NSWorkspace.shared.activateFileViewerSelecting([c.url]) }.buttonStyle(.link).help("Show in Finder") }
                    }
                    Section("Inside") {
                        LabeledContent("ROM", value: "\(size(j["size"] as? Int ?? 0)), \(words(j["layout"]))\(j["fast"] as? Bool == true ? ", fast" : "")")
                        LabeledContent("Memory", value: ram == 0 ? "None" : "\(size(ram))\(battery ? ", with a battery" : "")")
                        LabeledContent("Chip", value: c.chip.isEmpty ? "None" : c.chip)
                        LabeledContent("Checksum") {
                            let ok = j["checksumOK"] as? Bool ?? false
                            Label(String(format: "$%04X", j["checksum"] as? Int ?? 0), systemImage: ok ? "checkmark.circle.fill" : "questionmark.circle").foregroundStyle(ok ? Color.green : .secondary)
                                .help(ok ? "The ROM adds up" : "It doesn’t add up. It’s been changed, or it’s homebrew that never did")
                        }
                    }
                    Section {
                        if ram == 0 {
                            Text("This one hasn’t anywhere to save.").foregroundStyle(.secondary)
                        } else {
                            if battery { LabeledContent("Kept in", value: machine.ramURL(c.url).lastPathComponent) }
                            HStack {
                                Button("Save a Copy…") { machine.exportRAM() }
                                Button("Load…") { machine.importRAM() }
                                Spacer()
                                Button("Clear…", role: .destructive) { clearing = true }
                            }
                        }
                    } header: { Text("Saved Games") } footer: {
                        if ram > 0 { Text("Written as the game does it, and put back when it’s next played. The files are .srm, as other emulators use.").foregroundStyle(.secondary) }
                    }
                }.formStyle(.grouped)
            } else {
                ContentUnavailableView("No cartridge", systemImage: "gamecontroller", description: Text("Put one in, and this is where to see what’s inside it."))
            }
        }
        .frame(minWidth: 460, minHeight: 420)
        .navigationTitle(machine.isOn ? machine.title : "Cartridge")
        .toolbar { Button { NSWorkspace.shared.open(Machine.savesFolder) } label: { Label("Saves Folder", systemImage: "folder") }.help("Show every game’s saves in the Finder") }
        .confirmationDialog("Clear what this cartridge has saved?", isPresented: $clearing) { Button("Clear", role: .destructive) { machine.clearRAM() } } message: { Text("Every saved game in it is lost, and it’s switched off and on. This can’t be undone.") }
    }
    private func words(_ v: Any?) -> String { (v as? String ?? "").trimmingCharacters(in: .whitespaces) }
    private func size(_ n: Int) -> String { Int64(n).formatted(.byteCount(style: .memory)) }
}
