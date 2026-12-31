import SNESKit
import CGtk
import Foundation

/// What's in the slot: what the cartridge says about itself, and what it's kept.
@MainActor
enum CartridgeWindow {
    private static var m: Machine { .shared }

    static func make() -> Window {
        let bin = Bin()
        let bar = HeaderBar().end(Button(icon: "folder-symbolic") { Platform.open(Machine.savesFolder) }.tooltip("Show every game’s saves"))
        let w = toolWindow("Cartridge", 560, 660, header: bar, bin.expand())
        w.track {
            w.title = m.isOn ? m.title : "Cartridge"
            bin.child = m.cartridge.map(page) ?? StatusPage(icon: "applications-games-symbolic", title: "No cartridge", description: "Put one in, and this is where to see what’s inside it.")
        }
        return w
    }

    private static func fact(_ n: String, _ v: String) -> ActionRow { ActionRow(n, subtitle: v).property().subtitleSelectable() }

    private static func page(_ c: Machine.Cartridge) -> Widget {
        let j = c.json, ram = j["ram"] as? Int ?? 0, battery = j["battery"] as? Bool ?? false, ok = j["checksumOK"] as? Bool ?? false
        return PreferencesPage {
            PreferencesGroup(title: "Cartridge") {
                fact("Calls itself", words(j["title"]))
                fact("Sold in", words(j["region"]))
                if !words(j["code"]).isEmpty { fact("Code", words(j["code"])) }
                fact("Version", "1.\(j["version"] as? Int ?? 0)")
                fact("File", c.url.lastPathComponent).suffix(Button(icon: "folder-open-symbolic") { Platform.reveal(c.url) }.style("flat").align(vertical: GTK_ALIGN_CENTER).tooltip("Show in Files"))
            }
            PreferencesGroup(title: "Inside") {
                fact("ROM", "\(size(j["size"] as? Int ?? 0)), \(words(j["layout"]))\(j["fast"] as? Bool == true ? ", fast" : "")")
                fact("Memory", ram == 0 ? "None" : "\(size(ram))\(battery ? ", with a battery" : "")")
                fact("Chip", c.chip.isEmpty ? "None" : c.chip)
                fact("Checksum", String(format: "$%04X", j["checksum"] as? Int ?? 0) + (ok ? ", and the ROM adds up" : ", which doesn’t add up. It’s been changed, or it’s homebrew that never did"))
            }
            if ram > 0 {
                PreferencesGroup(title: "Saved Games", description: "Written as the game does it, and put back when it’s next played. The files are .srm, as other emulators use.") {
                    if battery { fact("Kept in", m.ramURL(c.url).lastPathComponent) }
                    ButtonRow("Save a Copy…") { m.exportRAM() }
                    ButtonRow("Load…") { m.importRAM() }
                    ButtonRow("Clear…") {
                        Ask.confirm("Clear what this cartridge has saved?", "Every saved game in it is lost, and it’s switched off and on. This can’t be undone.", "_Clear") { m.clearRAM() }
                    }.style("destructive-action")
                }
            } else { PreferencesGroup(title: "Saved Games", description: "This one hasn’t anywhere to save.") }
        }
    }
    private static func words(_ v: Any?) -> String { (v as? String ?? "").trimmingCharacters(in: .whitespaces) }
    static func size(_ n: Int) -> String { n >= 1 << 20 ? "\((Double(n) / Double(1 << 20)).formatted(.number.precision(.fractionLength(0...1)))) MB" : n >= 1024 ? "\(n / 1024) KB" : "\(n) bytes" }
}
