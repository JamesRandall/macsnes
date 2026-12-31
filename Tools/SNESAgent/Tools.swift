#if canImport(CoreGraphics)
import CoreGraphics
#endif
import Foundation
import SNESKit

public protocol ToolProvider: AnyObject {
    var toolList: [[String: Any]] { get }
    func call(_ name: String, _ arguments: [String: Any]) -> [String: Any]
}

public func textResult(_ s: String) -> [String: Any] { ["content": [["type": "text", "text": s]]] }
public func errorResult(_ s: String) -> [String: Any] { ["content": [["type": "text", "text": s]], "isError": true] }
func imageResult(_ png: Data, _ text: String) -> [String: Any] {
    ["content": [["type": "image", "data": png.base64EncodedString(), "mimeType": "image/png"], ["type": "text", "text": text]]]
}

public let agentInstructions = """
MacSNES is a Super Nintendo with a full debugger. Load a ROM, or 65816 assembly source, with open; let it run with run or press; \
and look at it with screenshot. Buttons: up down left right a b x y l r start select. \
Everything is exact and repeatable: keep and restore take instant snapshots, and rewind, step_back and reverse_continue go back in time. \
Addresses are 24 bits, bank and all, and can be numbers, hex strings ("$7E0010"), symbols, or expressions ("x + 16"). RAM is 128K at $7E0000, \
and its first 8K is also at $0000 in banks $00 to $3F. Video memory, colours, sprites and the sound processor's memory are elsewhere: give read_memory a space. \
In expressions b[a] is a byte of memory, w[a] a word and l[a] three bytes. A stopped console stays stopped until continue, step or run.
"""

/// The tools agents get. Most are the core's own commands, described.
public final class SNESTools: ToolProvider {
    typealias Args = [String: Any]
    struct Tool {
        let name: String
        let about: String
        var properties: [String: [String: Any]] = [:]
        var required: [String] = []
        let run: (SNESTools, Args) throws -> [String: Any]
    }

    let machine: AgentMachine

    public init(machine: AgentMachine) { self.machine = machine }

    public var toolList: [[String: Any]] {
        Self.tools.map { ["name": $0.name, "description": $0.about,
                          "inputSchema": ["type": "object", "properties": $0.properties, "required": $0.required] as [String: Any]] }
    }

    public func call(_ name: String, _ arguments: [String: Any]) -> [String: Any] {
        guard let t = Self.tools.first(where: { $0.name == name }) else { return errorResult("There's no tool called \(name).") }
        if let missing = t.required.first(where: { arguments[$0] == nil || arguments[$0] is NSNull }) { return errorResult("\(name) needs “\(missing)”.") }
        do { return try t.run(self, arguments) } catch { return errorResult(error.localizedDescription) }
    }

    // MARK: Helpers

    static func text(_ d: String) -> [String: Any] { ["type": "string", "description": d] }
    static func number(_ d: String) -> [String: Any] { ["type": "number", "description": d] }
    static func flag(_ d: String) -> [String: Any] { ["type": "boolean", "description": d] }
    static func address(_ d: String) -> [String: Any] { ["type": ["string", "integer"], "description": d + " A number, hex, a symbol or an expression."] }
    static func choice(_ d: String, _ c: [String]) -> [String: Any] { ["type": "string", "enum": c, "description": d] }
    static let buttons: [String: Any] = ["type": "array", "items": ["type": "string", "enum": PadButtons.names], "description": "Buttons to hold, together"]

    static func hex(_ v: Any?) -> String { String(format: "$%06X", UInt32(truncatingIfNeeded: (v as? NSNumber)?.int64Value ?? 0)) }

    /// JSON, with addresses as people write them.
    static func pretty(_ v: Any) -> [String: Any] {
        let keys: Set = ["address", "pc", "value", "function", "target", "register", "map", "tiles", "vramAddress", "echoAddress", "samples", "table"]
        func tidy(_ v: Any, _ key: String?) -> Any {
            if let d = v as? [String: Any] { return Dictionary(uniqueKeysWithValues: d.map { ($0.key, tidy($0.value, $0.key)) }) }
            if let a = v as? [Any] { return a.map { tidy($0, key == "addresses" ? "address" : nil) } }
            if let key, keys.contains(key), let n = v as? NSNumber { return hex(n) }
            return v
        }
        let t = tidy(v, nil)
        guard JSONSerialization.isValidJSONObject(t), let d = try? JSONSerialization.data(withJSONObject: t, options: [.sortedKeys, .withoutEscapingSlashes, .prettyPrinted]) else {
            return textResult(t is NSNull ? "Done." : "\(t)")
        }
        return textResult(String(decoding: d, as: UTF8.self))
    }

    func command(_ name: String, _ a: Args = [:]) throws -> Any { try machine.use { try $0.command(name, a) } }

    /// Where it is now, in a line or two.
    func place(_ why: [String: Any]?) throws -> [String: Any] {
        let s = try machine.use { s -> String in
            let st = s.object("status")
            let d = s.list("disassemble", ["count": 1]).first ?? [:]
            let place = (st["place"] as? String).map { " (\($0))" } ?? ""
            return "\(Self.hex(st["pc"]))\(place): \(d["text"] as? String ?? "")\nframe \(st["frame"] ?? 0), \(String(format: "%.3f", st["seconds"] as? Double ?? 0)) s"
        }
        let head = (why?["text"] as? String).map { $0 + "\n" } ?? ""
        return textResult(head + s)
    }

    func run(_ seconds: Double, buttons: [String]? = nil, port: Int = 1, move: (Int, Int)? = nil) throws -> [String: Any]? {
        let port = max(0, min(1, port - 1))
        var pad: PadState?
        if buttons != nil || move != nil {
            // (A mouse, if that's what's in there.)
            let mouse = try move != nil || machine.use { (($0.object("hardware")["pads"] as? [[String: Any]])?[port]["kind"] as? String) == "mouse" }
            var b: PadButtons = []
            for n in buttons ?? [] {
                guard let x = mouse ? ["left": PadButtons.mouseLeft, "right": .mouseRight][n] : PadButtons(name: n) else {
                    throw SNESError("“\(n)” isn’t a button: \(mouse ? "left, right" : PadButtons.names.joined(separator: ", ")).")
                }
                b.insert(x)
            }
            pad = PadState(kind: mouse ? .mouse : .pad, buttons: b, dx: move?.0 ?? 0, dy: move?.1 ?? 0)
        }
        return try machine.advance(seconds: min(max(seconds, 0), 600), input: pad, port: port)
    }

    /// Sets a step going, and waits for it.
    func step(_ a: Args) throws -> [String: Any] {
        _ = try command("step", a)
        let why = try machine.advance(seconds: a["timeout"] as? Double ?? 10, input: nil, port: 0)
        if why == nil {
            _ = try command("cancel_step")
            return try place(["text": "It hasn’t got there yet, and has been left where it is."])
        }
        return try place(why)
    }

    static func passes(_ name: String, _ about: String, _ properties: [String: [String: Any]] = [:], required: [String] = [], command: String? = nil, alone: Bool = false) -> Tool {
        Tool(name: name, about: about, properties: properties, required: required) { t, a in pretty(alone ? try SNES.command(name, a) : try t.command(command ?? name, a)) }
    }

    // MARK: The tools

    static let tools: [Tool] = [
        passes("status", "What's in the console and what it's doing: the cartridge, where the program is, time, picture size."),
        Tool(name: "open", about: "Put a cartridge in and switch on: a ROM (sfc, smc, fig, swc, or zipped), or 65816 source (s, asm), which is assembled, with its labels and lines known to the debugger.",
             properties: ["path": text("The file"), "region": choice("Which console: auto goes by the cartridge", SNES.regions)], required: ["path"]) { t, a in
            pretty(try t.machine.open(a["path"] as? String ?? "", region: a["region"] as? String ?? "auto"))
        },
        passes("cartridge", "What's in the cartridge: title, layout, chips, memory, checksum."),
        Tool(name: "reset", about: "Press the reset button.") { t, _ in _ = try t.command("reset"); return try t.place(["text": "Reset."]) },
        Tool(name: "power_cycle", about: "Switch the console off and on again.") { t, _ in _ = try t.command("power_cycle"); return try t.place(["text": "Off and on again."]) },
        Tool(name: "run", about: "Let the console run for some emulated seconds. Says so if a breakpoint stops it first.",
             properties: ["seconds": number("How long (1)")]) { t, a in
            try t.place(try t.run((a["seconds"] as? NSNumber)?.doubleValue ?? 1))
        },
        Tool(name: "press", about: "Hold buttons on a controller for a time, let go, then run on for a moment. (A mouse has left and right.)",
             properties: ["buttons": buttons, "seconds": number("How long to hold them (0.1)"), "after": number("How long to run on afterwards (0.25)"), "port": number("Controller 1 or 2 (1)")],
             required: ["buttons"]) { t, a in
            let why = try t.run((a["seconds"] as? NSNumber)?.doubleValue ?? 0.1, buttons: a["buttons"] as? [String] ?? [], port: a["port"] as? Int ?? 1)
            return try t.place(try why ?? t.run((a["after"] as? NSNumber)?.doubleValue ?? 0.25))
        },
        Tool(name: "play", about: "A sequence of button presses in one go, for menus and combos.",
             properties: ["steps": ["type": "array", "items": ["type": "object", "properties": ["buttons": buttons, "seconds": number("How long (0.1)")]] as [String: Any],
                                    "description": "In order; no buttons is a wait"], "port": number("Controller 1 or 2 (1)")], required: ["steps"]) { t, a in
            for s in a["steps"] as? [[String: Any]] ?? [] {
                if let why = try t.run((s["seconds"] as? NSNumber)?.doubleValue ?? 0.1, buttons: s["buttons"] as? [String] ?? [], port: a["port"] as? Int ?? 1) { return try t.place(why) }
            }
            return try t.place(try t.run(0.1))
        },
        Tool(name: "move_mouse", about: "Move a Super NES Mouse, plugging it in if it isn't.",
             properties: ["dx": number("To the right"), "dy": number("Downwards"), "buttons": ["type": "array", "items": ["type": "string", "enum": ["left", "right"]], "description": "Held while it moves"] as [String: Any],
                          "port": number("Port 1 or 2 (1)")], required: ["dx", "dy"]) { t, a in
            let n = { (k: String) in (a[k] as? NSNumber)?.intValue ?? 0 }
            return try t.place(try t.run(0.1, buttons: a["buttons"] as? [String] ?? [], port: a["port"] as? Int ?? 1, move: (n("dx"), n("dy"))))
        },
        Tool(name: "screenshot", about: "The picture on the television now.") { t, _ in
            let p = try t.machine.use { $0.picture() }
            guard let png = p.television?.png else { return errorResult("There’s no picture.") }
            return imageResult(png, "\(p.width) x \(p.height), frame \(p.number)")
        },
        Tool(name: "view_video", about: "Video memory as a picture: a background's whole map, tiles, all 128 sprites (16 to a row), one sprite, or the palette.",
             properties: ["what": choice("Which", ["map", "tiles", "sprites", "sprite", "palette"]), "bg": number("For map: background 1 to 4 (1)"), "address": address("For tiles: the VRAM word they start at (0)."),
                          "depth": number("For tiles: 2, 4 or 8 bits a dot; 7 for mode 7's (4)"), "palette": number("For tiles: which palette (0)"), "rows": number("For tiles: how many rows of 16 (32)"), "number": number("For sprite: which, 0 to 127")],
             required: ["what"]) { t, a in
            var a = a
            let what = a["what"] as? String ?? ""
            if let v = a["address"] as? String { a["address"] = ((try t.command("evaluate", ["expression": v]) as? [String: Any])?["value"]) ?? 0 }
            let r = try t.machine.use { s -> (Int, Int, [UInt32]) in
                if let p = s.picture(of: what, a) { return p }
                // (For why not.)
                _ = try s.command("save_picture", a.merging(["path": "/dev/null"]) { $1 })
                throw SNESError("There’s no picture of that.")
            }
            // Palettes and the like are tiny.
            let n = max(1, min(16, 256 / max(1, r.0)))
            let px = n == 1 ? r.2 : (0..<r.1 * n).flatMap { y in (0..<r.0 * n).map { x in r.2[y / n * r.0 + x / n] } }
            guard let png = CGImage.pixels(px, width: r.0 * n, height: r.1 * n, alpha: true)?.png else { return errorResult("There’s no picture of that.") }
            return imageResult(png, "\(r.0) x \(r.1)" + (n > 1 ? ", \(n) times its size" : ""))
        },
        passes("keep", "Take an instant snapshot of the whole console, under a name.", ["name": text("What to call it")]),
        Tool(name: "restore", about: "Go back to a kept snapshot, exactly.", properties: ["name": text("Which")]) { t, a in
            _ = try t.command("restore", a); return try t.place(["text": "Restored."])
        },
        passes("snapshots", "The snapshots that have been kept."),
        Tool(name: "save_state", about: "Save the console to a file.", properties: ["path": text("Where")], required: ["path"]) { t, a in
            try t.machine.use { $0.saveState() }.write(to: URL(fileURLWithPath: a["path"] as? String ?? ""))
            return textResult("Saved.")
        },
        Tool(name: "load_state", about: "Load a saved console from a file.", properties: ["path": text("Which")], required: ["path"]) { t, a in
            let d = try Data(contentsOf: URL(fileURLWithPath: a["path"] as? String ?? ""))
            try t.machine.use { try $0.loadState(d) }
            return try t.place(["text": "Loaded."])
        },
        passes("set_input", "Hold buttons down until told otherwise (press is easier).",
               ["buttons": buttons, "port": number("1 or 2"), "kind": choice("What's plugged in", ["none", "pad", "mouse"])], command: "input"),
        passes("options", "Things to switch off, to see or hear what's left.", ["mutedVoices": number("A mask of the 8 voices to silence"), "hiddenLayers": number("A mask of layers not to draw: 1, 2, 4 and 8 are the backgrounds, 16 sprites")]),
        Tool(name: "pause", about: "Hold the console still (in the app).") { t, _ in try t.machine.setRunning(false); return try t.place(["text": "Paused."]) },
        Tool(name: "continue", about: "Carry on after a breakpoint. In the app it then runs by itself; without a window, for up to `seconds`.",
             properties: ["seconds": number("How long to wait for the next breakpoint (5)")]) { t, a in
            let why = try t.machine.advance(seconds: a["seconds"] as? Double ?? 5, input: nil, port: 0)
            if why == nil { try? t.machine.setRunning(true) }
            return try t.place(why ?? ["text": "Still running: nothing stopped it."])
        },
        Tool(name: "step", about: "Step the CPU: into (one instruction, or `count`), over calls, out of the subroutine, by source line, or to the next frame, scanline or interrupt.",
             properties: ["kind": choice("What to step", ["into", "over", "out", "line", "line_over", "frame", "scanline", "interrupt"]),
                          "count": number("How many (1)"), "line": number("The scanline to stop at")]) { t, a in try t.step(a) },
        Tool(name: "run_to", about: "Run until the program reaches an address.",
             properties: ["address": address("Where to stop."), "timeout": number("Emulated seconds to wait (10)")], required: ["address"]) { t, a in
            var a = a; a["kind"] = "to"; return try t.step(a)
        },
        Tool(name: "step_back", about: "Undo instructions: the console goes back in time.", properties: ["count": number("How many (1)")]) { t, a in
            _ = try t.command("back", a); return try t.place(nil)
        },
        Tool(name: "reverse_continue", about: "Run backwards to the last time a breakpoint or watchpoint would have stopped it: who wrote this value?") { t, _ in
            let r = try t.command("reverse_continue") as? [String: Any]
            return try t.place(r?["reason"] as? [String: Any])
        },
        Tool(name: "rewind", about: "Go back some seconds (up to about a minute).", properties: ["seconds": number("How far (1)")]) { t, a in
            _ = try t.command("rewind", a); return try t.place(nil)
        },
        Tool(name: "registers", about: "The processor's registers, the sound processor's, and those of a chip in the cartridge.") { t, a in
            let r = try t.command("registers") as? [String: Any] ?? [:]
            let row = { (l: Any?) in (l as? [[String: Any]] ?? []).map { "\($0["name"] ?? "")=" + String(format: "$%0\(($0["bits"] as? Int ?? 16) / 4)X", ($0["value"] as? Int) ?? 0) }.joined(separator: " ") }
            var lines = ["65816: " + row(r["main"]) + " flags=\(r["flags"] ?? "")" + (r["emulation"] as? Bool == true ? " emulation mode" : "")]
            if r["waiting"] as? Bool == true { lines.append("(It's waiting for an interrupt.)") }
            if r["stopped"] as? Bool == true { lines.append("(It's been stopped, by STP.)") }
            lines.append("SPC700: " + row(r["sound"]) + " flags=\(r["soundFlags"] ?? "")")
            if let c = r["coprocessor"] as? [String: Any] { lines.append("\(c["name"] ?? ""): " + row(c["registers"]) + (c["running"] as? Bool == true ? " (running)" : "")) }
            return textResult(lines.joined(separator: "\n"))
        },
        passes("set_register", "Change a register.", ["name": text("Such as a, x, pc, db or p; or spc_a for the sound processor's"), "value": address("Its new value.")], required: ["name", "value"]),
        Tool(name: "read_memory", about: "Memory, as hex and text.", properties: ["address": address("Where."), "length": number("How many bytes (128)"), "space": choice("Which memory (cpu): what the processor sees; or video, colour, sprite or sound memory, the ROM, or the cartridge's RAM", ["cpu", "vram", "cgram", "oam", "sound", "rom", "sram"])], required: ["address"]) { t, a in
            var a = a; a["length"] = min((a["length"] as? NSNumber)?.intValue ?? 128, 16384)
            let r = try t.command("peek", a) as? [String: Any] ?? [:]
            let at = UInt32(truncatingIfNeeded: (r["address"] as? NSNumber)?.int64Value ?? 0)
            let b = Array((r["hex"] as? String ?? "").utf8)
            let bytes = stride(from: 0, to: b.count, by: 2).compactMap { UInt8(String(decoding: b[$0..<$0 + 2], as: UTF8.self), radix: 16) }
            return textResult(stride(from: 0, to: bytes.count, by: 16).map { i in
                let row = bytes[i..<min(i + 16, bytes.count)]
                let h = row.map { String(format: "%02X", $0) }.joined(separator: " ").padding(toLength: 47, withPad: " ", startingAt: 0)
                return String(format: "%06X  ", at &+ UInt32(i)) + h + "  " + String(row.map { (32..<127).contains($0) ? Character(UnicodeScalar($0)) : "." })
            }.joined(separator: "\n"))
        },
        passes("write_memory", "Change memory: hex bytes, text, or a value of a size.",
               ["address": address("Where."), "hex": text("Bytes, such as \"0A 00\""), "text": text("Text"), "value": address("A number."), "size": number("Its size, 1 to 4 bytes: otherwise, as many as it needs"), "space": choice("Which memory (cpu): what the processor sees; or video, colour, sprite or sound memory, the ROM, or the cartridge's RAM", ["cpu", "vram", "cgram", "oam", "sound", "rom", "sram"])],
               required: ["address"], command: "poke"),
        passes("search_memory", "Find bytes, text or a value in RAM. Give an earlier search's addresses as `within` to narrow it down as the value changes.",
               ["hex": text("Bytes"), "text": text("Text"), "value": address("A number."), "size": number("1 to 4 bytes: otherwise, as many as it needs"),
                "within": ["type": "array", "items": ["type": "integer"], "description": "Addresses to look at again"], "max": number("How many to list (100)")], command: "search"),
        Tool(name: "disassemble", about: "The code at an address (or where the program is).",
             properties: ["address": address("Where (PC)."), "count": number("Instructions (24)"), "before": number("Instructions before it to show too"), "cpu": choice("Whose code (main)", ["main", "sound"]), "m8": flag("Read it as if A were 8 bits wide: otherwise as when it last ran, or as it is now"), "x8": flag("The same for X and Y")]) { t, a in
            var a = a; if a["count"] == nil { a["count"] = 24 }
            let l = try t.command("disassemble", a) as? [[String: Any]] ?? []
            return textResult(l.map { d in
                let head = (d["symbol"] as? String).map { "\($0):\n" } ?? ""
                let mark = d["current"] as? Bool == true ? "→" : d["breakpoint"] != nil ? "●" : " "
                let note = (d["note"] as? String).map { "   ; \($0)" } ?? ""
                return "\(head)\(mark) \(hex(d["address"]).dropFirst())  \((d["hex"] as? String ?? "").padding(toLength: 11, withPad: " ", startingAt: 0))  \(d["text"] ?? "")\(note)"
            }.joined(separator: "\n"))
        },
        passes("assemble", "Assemble 65816 code at an address, and write it there with write. A, X and Y are as wide as they are now, unless rep, sep, or a8, a16, i8 and i16 on a line of their own say otherwise.",
               ["address": address("Where it goes."), "source": text("One instruction, label or directive to a line"), "write": flag("Put it in memory")], required: ["address", "source"]),
        passes("add_breakpoint", "Stop when code runs (execute), memory or a hardware register is read or written, by the processor or DMA (read, write, access), an interrupt is taken, a line of the picture is reached (scanline), or the program goes wrong (crash: BRK, COP or STP).",
               ["kind": choice("What sort (execute)", ["execute", "read", "write", "access", "interrupt", "scanline", "crash"]),
                "address": address("Where; for scanline, the line."), "length": number("Bytes to watch (1)"),
                "source": choice("For interrupt", ["any", "nmi", "irq"]), "file": text("Or a source file…"), "line": number("…and line"),
                "condition": text("Only when this is true, such as a == 5 && w[$10] > 100"), "log": text("Don't stop: log this, with {expressions}"),
                "ignore": number("Let it pass this many times first")]),
        passes("breakpoints", "The breakpoints, and how often each has been met."),
        passes("update_breakpoint", "Change a breakpoint.", ["id": number("Which"), "enabled": flag("On or off"), "condition": text("A condition"), "log": text("Text to log"), "ignore": number("Times to ignore")], required: ["id"]),
        passes("delete_breakpoint", "Delete a breakpoint, or all of them.", ["id": number("Which"), "all": flag("All of them")]),
        passes("call_stack", "Who called whom to get here."),
        passes("evaluate", "Work out an expression: registers, symbols, b[…], w[…] and l[…] for memory, and C's operators.", ["expression": text("Such as w[$7E0010 + x] & $FF")], required: ["expression"]),
        passes("hardware", "The hardware's state: the picture and its layers, mode 7, DMA and HDMA, interrupts, sound voices and controllers."),
        passes("sprites", "All 128 sprites: where they are, how large, and their tiles."),
        passes("picture_log", "What was written to the picture's registers in the last frame, with the line and dot: raster effects. The first call turns it on; then run a frame.", ["max": number("How many (2000)")]),
        passes("trace", "Record every instruction. Turn it on, run, then read the last of them with the values they made.", ["on": flag("Start or stop"), "count": number("How many to list (100)")]),
        passes("profile", "Find where the time goes, by function. Turn it on, run, then read it.", ["on": flag("Start or stop"), "clear": flag("Start again from nothing"), "max": number("How many functions (40)")]),
        passes("debug_log", "What log points have written.", ["since": number("Only lines after this number")], command: "log"),
        passes("load_symbols", "Names for addresses, from a ca65 .dbg file, a WLA or Asar .sym file, or lines of \"address name\". The first and some of the second have source lines too.",
               ["path": text("The file"), "replace": flag("Forget the others")], required: ["path"]),
        passes("find_symbols", "Look symbols up by name.", ["text": text("Part of the name"), "max": number("How many (100)")]),
        passes("add_symbol", "Name an address.", ["name": text("Its name"), "address": address("Where.")], required: ["name", "address"]),
        Tool(name: "save_ram", about: "Write the cartridge's battery-backed memory, its saved games, to a file (.srm).", properties: ["path": text("Where")], required: ["path"]) { t, a in
            pretty(try t.command("save_ram", a))
        },
        passes("load_ram", "Put saved games (.srm) back in the cartridge. Best followed by a reset.", ["path": text("Which")], required: ["path"]),
        passes("build", "Assemble a program's source to a ROM file, without running it.", ["path": text("The source"), "to": text("Where the ROM goes")], required: ["path", "to"], alone: true),
    ]
}
