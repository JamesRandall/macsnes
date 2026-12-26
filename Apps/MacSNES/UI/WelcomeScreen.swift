import SwiftUI

/// The first thing MacSNES shows (unless Settings says otherwise): its
/// three parts, the console, the Game Library and the debugger, and things
/// worth trying. (After MacBeeb's and MacArch's.)
struct WelcomeScreen: View {
    static let title = "Welcome to MacSNES"
    @AppStorage(LaunchScreen.key, store: AppSettings.store) private var launch = LaunchScreen.preference
    @State private var library = GameLibrary.shared
    @State private var unseen = WhatsNew.unseen

    var body: some View {
        VStack(alignment: .leading, spacing: 26) {
            hero
            HStack(alignment: .top, spacing: 18) { consoleCard; gamesCard; debugCard }
                .fixedSize(horizontal: false, vertical: true)
            explore
            footer
        }
        .padding(.horizontal, 36).padding(.top, 30).padding(.bottom, 22)
        .frame(width: 1060)
        .background(HomeBackground())
        .preferredColorScheme(.dark)
        .dropDestination(for: URL.self) { urls, _ in
            guard let u = urls.first(where: Machine.canOpen) else { return false }
            go { Machine.shared.open(u) }
            return true
        }
    }

    private func go(_ action: () -> Void) {
        action()
        Windows.dismiss?(id: Windows.ID.welcome.rawValue)
    }

    // MARK: Hero

    private var hero: some View {
        HStack(alignment: .center, spacing: 32) {
            VStack(alignment: .leading, spacing: 12) {
                Text("Welcome to").font(.title2.weight(.medium)).foregroundStyle(.secondary)
                Text("MacSNES")
                    .font(.system(size: 64, weight: .heavy, design: .rounded))
                    .foregroundStyle(LinearGradient(colors: [.white, Color(white: 0.78)], startPoint: .top, endPoint: .bottom))
                Text("The Super Nintendo, on your Mac. Put a cartridge in and play, look through your library, or take the whole machine apart while it runs.")
                    .font(.title3).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: 470, alignment: .leading)
                ButtonStripe().padding(.top, 4)
            }
            Spacer(minLength: 0)
            ModeSevenScreen().frame(width: 400, height: 250)
        }
    }

    // MARK: The three parts

    private var consoleCard: some View {
        WelcomeCard(colour: .purple, symbol: "gamecontroller", title: "The Console",
                    blurb: "SuperFX, SA-1 and DSP cartridges too. Plug in a controller, or play from the keyboard, and use your mouse as the mouse. Rewind when it goes wrong.") {
            CartridgeArt()
        } actions: {
            if let g = library.recent.first {
                Button { go { Machine.shared.open(g.url, resume: Machine.shared.hasResume(g.url)) } } label: {
                    Label("Continue \(g.title)", systemImage: "play.fill").lineLimit(1).frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered).controlSize(.large)
                .help("Pick up where you left off")
            }
            Button { if let u = Included.all[0].url { go { Machine.shared.open(u) } } } label: { Label("Try a Demo", systemImage: "sparkles.tv").frame(maxWidth: .infinity) }
                .buttonStyle(.bordered).controlSize(.large)
                .help("One of the programs that come with MacSNES")
            Button { let m = Machine.shared; m.openCartridge(); if m.isOn { go {} } } label: { Label("Open a Cartridge…", systemImage: "square.and.arrow.down").frame(maxWidth: .infinity) }
                .buttonStyle(.borderedProminent).tint(.purple).controlSize(.large)
                .help("A ROM: SFC, SMC, FIG or SWC, zipped or not. Or 65816 source")
        }
    }

    private var gamesCard: some View {
        WelcomeCard(colour: .pink, symbol: "books.vertical", title: "Game Library",
                    blurb: "Drag in your ROMs, or a whole folder of them, and they’re sorted, named and ready. With the SNES Classics, a Top 25 to look out on your shelves.") {
            CoverFan()
        } actions: {
            Button { go { Windows.open(.library) } } label: { Label("Browse Games", systemImage: "gamecontroller").frame(maxWidth: .infinity) }
                .buttonStyle(.borderedProminent).tint(.pink).controlSize(.large)
        }
    }

    private var debugCard: some View {
        WelcomeCard(colour: .teal, symbol: "ladybug", title: "The Debugger",
                    blurb: "Step forwards, or backwards. Watch memory, look inside video memory, silence a voice, hide a background, patch code as it runs, and see which routine is eating the frame.") {
            CodeArt()
        } actions: {
            Button { go { Windows.open(.console); Windows.open(.video) } } label: { Label("Look at Video Memory", systemImage: "square.grid.3x3.square").frame(maxWidth: .infinity) }
                .buttonStyle(.bordered).controlSize(.large)
            Button { go { Windows.open(.console); Windows.open(.debugger) } } label: { Label("Open the Debugger", systemImage: "hammer").frame(maxWidth: .infinity) }
                .buttonStyle(.borderedProminent).tint(.teal).controlSize(.large)
        }
    }

    // MARK: Explore

    private var explore: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Things to Try").font(.headline).foregroundStyle(.secondary)
            HStack(spacing: 12) {
                ExploreTile(symbol: "brain", colour: .purple, title: "Let an AI drive", detail: "Connect an agent with MCP") { Windows.open(.agentSetup) }
                ExploreTile(symbol: "airplane", colour: .green, title: "Fly over mode 7", detail: "The console’s party piece") { if let u = Included.all[1].url { go { Machine.shared.open(u) } } }
                ExploreTile(symbol: "hammer", colour: .orange, title: "Write something", detail: "Open 65816 source, and it runs") {
                    if let u = Included.all[2].url { go { Machine.shared.open(u); Windows.open(.debugger) } }
                }
                ExploreTile(symbol: "gift", colour: .blue, title: "What’s new in \(WhatsNew.version)", detail: "Everything in this version", badge: unseen ? "New" : nil) {
                    unseen = false
                    Windows.open(.whatsNew)
                }
            }
        }
    }

    private var footer: some View {
        HStack(spacing: 10) {
            Text("When MacSNES opens, show").foregroundStyle(.secondary)
            Picker("When MacSNES opens, show", selection: $launch) { ForEach(LaunchScreen.allCases) { Text($0.title).tag($0) } }.labelsHidden().fixedSize()
            Spacer()
            Text("Window ▸ Welcome to MacSNES brings this back.").font(.callout).foregroundStyle(.tertiary)
        }
    }
}

// MARK: - Pieces

private struct WelcomeCard<Art: View, Actions: View>: View {
    let colour: Color
    let symbol: String
    var fallback: String?
    let title: String
    let blurb: String
    @ViewBuilder var art: Art
    @ViewBuilder var actions: Actions
    @State private var hovering = false

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            art.frame(height: 132).frame(maxWidth: .infinity).clipShape(RoundedRectangle(cornerRadius: 12))
            HStack(spacing: 8) {
                Image(systemName: NSImage(systemSymbolName: symbol, accessibilityDescription: nil) == nil ? fallback ?? "square" : symbol).foregroundStyle(colour)
                Text(title).font(.title2.weight(.bold))
            }
            Text(blurb).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
            VStack(spacing: 8) { actions }
        }
        .padding(16)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background { RoundedRectangle(cornerRadius: 18).fill(.white.opacity(hovering ? 0.085 : 0.055)) }
        .overlay {
            RoundedRectangle(cornerRadius: 18)
                .strokeBorder(LinearGradient(colors: [colour.opacity(hovering ? 0.9 : 0.45), .white.opacity(0.06)], startPoint: .top, endPoint: .bottom), lineWidth: 1.5)
        }
        .shadow(color: colour.opacity(hovering ? 0.35 : 0), radius: 22)
        .scaleEffect(hovering ? 1.012 : 1)
        .animation(.snappy(duration: 0.2), value: hovering)
        .onHover { hovering = $0 }
    }
}

private struct ExploreTile: View {
    let symbol: String, colour: Color, title: String, detail: String
    var badge: String?
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 12) {
                Image(systemName: symbol).font(.title2).foregroundStyle(colour).frame(width: 30)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(.callout.weight(.semibold)).lineLimit(1)
                    Text(detail).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                }
                Spacer(minLength: 0)
                if let badge { Text(badge).font(.caption.weight(.bold)).padding(.horizontal, 7).padding(.vertical, 3).background(colour, in: Capsule()) }
            }
            .padding(12)
            .frame(maxWidth: .infinity)
            .background(.white.opacity(hovering ? 0.09 : 0.05), in: RoundedRectangle(cornerRadius: 12))
            .overlay { RoundedRectangle(cornerRadius: 12).strokeBorder(colour.opacity(hovering ? 0.7 : 0), lineWidth: 1.5) }
            .contentShape(RoundedRectangle(cornerRadius: 12))
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .animation(.snappy(duration: 0.15), value: hovering)
    }
}

private struct HomeBackground: View {
    var body: some View {
        ZStack {
            Color(red: 0.05, green: 0.055, blue: 0.08)
            RadialGradient(colors: [Color.purple.opacity(0.26), .clear], center: UnitPoint(x: 0.05, y: 0), startRadius: 0, endRadius: 520)
            RadialGradient(colors: [Color.pink.opacity(0.13), .clear], center: UnitPoint(x: 1, y: 0.15), startRadius: 0, endRadius: 560)
            RadialGradient(colors: [Color.teal.opacity(0.1), .clear], center: UnitPoint(x: 0.5, y: 1.1), startRadius: 0, endRadius: 600)
        }
        .ignoresSafeArea()
    }
}

/// Four buttons, in the colours they were here and in Japan.
struct ButtonStripe: View {
    var size = 20.0
    static let colours = [Color(red: 0.9, green: 0.25, blue: 0.3), Color(red: 0.95, green: 0.78, blue: 0.2), Color(red: 0.3, green: 0.45, blue: 0.9), Color(red: 0.2, green: 0.65, blue: 0.4)]
    var body: some View {
        HStack(spacing: size * 0.55) {
            ForEach(Array(zip(["A", "B", "X", "Y"], Self.colours)), id: \.0) { l, c in
                Circle().fill(RadialGradient(colors: [c, c.opacity(0.7)], center: UnitPoint(x: 0.35, y: 0.3), startRadius: 0, endRadius: size))
                    .frame(width: size * 1.35, height: size * 1.35)
                    .overlay { Text(l).font(.system(size: size * 0.7, weight: .heavy, design: .rounded)).foregroundStyle(.white.opacity(0.85)) }
            }
        }
        .accessibilityHidden(true)
    }
}

/// A cartridge, going in.
private struct CartridgeArt: View {
    var body: some View {
        TimelineView(.animation(minimumInterval: 1 / 30)) { c in
            let t = c.date.timeIntervalSinceReferenceDate
            ZStack(alignment: .bottom) {
                LinearGradient(colors: [Color.purple.opacity(0.42), Color.indigo.opacity(0.08)], startPoint: .topLeading, endPoint: .bottomTrailing)
                ZStack(alignment: .top) {
                    UnevenRoundedRectangle(topLeadingRadius: 12, topTrailingRadius: 12).fill(LinearGradient(colors: [Color(white: 0.72), Color(white: 0.5)], startPoint: .top, endPoint: .bottom))
                    HStack { ForEach(0..<2) { _ in VStack(spacing: 4) { ForEach(0..<9) { _ in Capsule().fill(.black.opacity(0.22)).frame(width: 15, height: 3) } }.padding(.top, 14); Spacer() }.scaleEffect(x: 1) }.padding(.leading, 9).frame(width: 178)
                    RoundedRectangle(cornerRadius: 5)
                        .fill(LinearGradient(colors: [Color(hue: 0.75, saturation: 0.7, brightness: 0.55), Color(hue: 0.62, saturation: 0.8, brightness: 0.25)], startPoint: .topTrailing, endPoint: .bottomLeading))
                        .overlay { ButtonStripe(size: 13) }
                        .frame(width: 112, height: 62).padding(.top, 12)
                }
                .frame(width: 178, height: 112)
                .shadow(color: .black.opacity(0.5), radius: 10, y: 4)
                .offset(y: 4 + 5 * sin(t * 1.3))
                Rectangle().fill(Color(white: 0.24)).frame(height: 20).overlay(alignment: .top) { Rectangle().fill(.black.opacity(0.7)).frame(width: 196, height: 5) }
            }
        }
        .accessibilityHidden(true)
    }
}

/// Some covers, fanned out: the user's own, or the Classics'.
private struct CoverFan: View {
    @State private var library = GameLibrary.shared
    var body: some View {
        ZStack {
            LinearGradient(colors: [Color.pink.opacity(0.32), Color.orange.opacity(0.05)], startPoint: .topLeading, endPoint: .bottomTrailing)
            let mine = library.games.filter { library.cover($0) != nil }.prefix(5)
            ForEach(0..<5) { i in
                let place = Double(i) - 2
                Group {
                    if mine.count >= 5 { CoverView(game: mine[i]) } else { DrawnCover(classic: Classic.all[[5, 2, 0, 1, 12][i]]) }
                }
                .frame(width: 84, height: 84)
                .clipShape(RoundedRectangle(cornerRadius: 5))
                .shadow(color: .black.opacity(0.5), radius: 6, y: 3)
                .rotationEffect(.degrees(place * 9), anchor: .bottom)
                .offset(x: place * 42, y: abs(place) * 7 + 6)
                .zIndex(-abs(place))
            }
        }
        .accessibilityHidden(true)
    }
}

/// Code scrolling past a breakpoint.
private struct CodeArt: View {
    static let code = ["rep   #$30", "lda   PlayerX", "clc", "adc   Speed", "sta   PlayerX", "jsl   DrawSprites", "sep   #$20", "lda   #$0F", "sta   INIDISP", "ldx   #$0200", "wai", "bra   Loop"]
    var body: some View {
        TimelineView(.periodic(from: .now, by: 0.8)) { c in
            let n = Int(c.date.timeIntervalSinceReferenceDate / 0.8)
            ZStack(alignment: .leading) {
                LinearGradient(colors: [Color.teal.opacity(0.32), Color.green.opacity(0.04)], startPoint: .topLeading, endPoint: .bottomTrailing)
                VStack(alignment: .leading, spacing: 2) {
                    ForEach(0..<7) { row in
                        let i = (n + row) % Self.code.count
                        HStack(spacing: 8) {
                            Circle().fill(i == 5 ? Color.red : .clear).frame(width: 8, height: 8)
                            Text(String(format: "%06X", 0x80_9A40 + i * 3)).foregroundStyle(.white.opacity(0.35))
                            Text(Self.code[i]).foregroundStyle(row == 3 ? Color.black : .white.opacity(0.85))
                            Spacer(minLength: 0)
                        }
                        .padding(.horizontal, 12)
                        .background(row == 3 ? Color.teal : .clear)
                    }
                }
                .font(.system(size: 11.5, weight: .medium, design: .monospaced))
            }
        }
        .accessibilityHidden(true)
    }
}

/// What the console was for: a flat picture, tipped over and turned.
struct ModeSevenScreen: View {
    private static func ground(_ x: Double, _ y: Double) -> Color {
        let far = (x * x + y * y).squareRoot(), road = 9 + 2.2 * sin(3 * atan2(y, x))
        let even = (Int(x.rounded(.down)) + Int(y.rounded(.down))) & 1 == 0
        if abs(far - road) < 1.3 { return abs(far - road) > 1.05 ? .white : Color(white: even ? 0.42 : 0.46) }
        if far < 3.6 { return Color(red: 0.2, green: 0.4, blue: even ? 0.9 : 0.82) }
        if far < 4.2 { return Color(red: 0.88, green: 0.78, blue: 0.45) }
        return Color(red: 0.24, green: even ? 0.66 : 0.58, blue: 0.24)
    }

    var body: some View {
        TimelineView(.animation(minimumInterval: 1 / 30)) { c in
            let t = c.date.timeIntervalSinceReferenceDate
            Canvas { g, size in
                let across = 100, px = size.width / Double(across), down = Int(size.height / px) + 1, horizon = Double(down) * 0.38
                // The sky, a few lines to a colour.
                for i in 0..<Int(horizon / 2) + 1 {
                    let f = Double(i) * 2 / horizon
                    g.fill(Path(CGRect(x: 0, y: Double(i) * px * 2, width: size.width, height: px * 2 + 0.5)), with: .color(Color(red: 0.12 + f * 0.65, green: 0.22 + f * 0.6, blue: 0.62 + f * 0.36)))
                }
                // Round the track: every line's its own distance away.
                let at = t * 0.22, road = 9 + 2.2 * sin(3 * at), (ox, oy) = (cos(at) * road, sin(at) * road), turn = at + .pi / 2 + 0.12
                for row in Int(horizon.rounded(.up))..<down {
                    let z = 46 / (Double(row) - horizon + 1.2)
                    for col in 0..<across {
                        let side = (Double(col) - Double(across) / 2) / Double(across) * z * 1.5
                        let (x, y) = (ox + cos(turn) * (z - 1.6) - sin(turn) * side, oy + sin(turn) * (z - 1.6) + cos(turn) * side)
                        g.fill(Path(CGRect(x: Double(col) * px, y: Double(row) * px, width: px + 0.5, height: px + 0.5)), with: .color(Self.ground(x, y)))
                    }
                }
                // Somebody to follow.
                let mid = CGPoint(x: size.width / 2, y: size.height * 0.76 + (sin(t * 9) * 0.5).rounded() * px)
                for (w, h, dy, colour) in [(15.0, 3.0, 5.0, Color.black.opacity(0.4)), (13, 4, 1, Color(red: 0.85, green: 0.2, blue: 0.25)), (7, 3, -2, Color(red: 0.95, green: 0.8, blue: 0.3)), (3, 2, -2, Color(red: 0.3, green: 0.5, blue: 0.95))] {
                    g.fill(Path(CGRect(x: mid.x - w / 2 * px, y: mid.y + dy * px, width: w * px, height: h * px)), with: .color(colour))
                }
                var y = 0.0
                while y < size.height { g.fill(Path(CGRect(x: 0, y: y, width: size.width, height: 1)), with: .color(.black.opacity(0.18))); y += 3 }
            }
        }
        .clipShape(RoundedRectangle(cornerRadius: 14))
        .overlay { RoundedRectangle(cornerRadius: 14).strokeBorder(.white.opacity(0.14), lineWidth: 1) }
        .padding(10)
        .background(RoundedRectangle(cornerRadius: 20).fill(Color(white: 0.2)).shadow(color: .black.opacity(0.6), radius: 18, y: 8))
        .shadow(color: .purple.opacity(0.3), radius: 30)
        .accessibilityElement()
        .accessibilityLabel("A race track going past, in the console’s mode 7")
    }
}

/// What MacSNES shows when it opens.
enum LaunchScreen: String, CaseIterable, Identifiable {
    case welcome, console, library
    var id: String { rawValue }
    static let key = "launchScreen"
    var title: String {
        switch self {
        case .welcome: "The Welcome Screen"
        case .console: "The Console"
        case .library: "The Game Library"
        }
    }
    static var preference: LaunchScreen { AppSettings.store.string(forKey: key).flatMap(LaunchScreen.init) ?? .welcome }
    nonisolated static let atLaunch: LaunchScreen = AppSettings.store.string(forKey: key).flatMap(LaunchScreen.init) ?? .welcome
}

/// With the welcome screen as the opening screen, MacSNES's a place to
/// come back to: closing the last other window brings it back, and closing
/// that quits.
@MainActor
enum WelcomeReturn {
    static func start() {
        NotificationCenter.default.addObserver(forName: NSWindow.willCloseNotification, object: nil, queue: .main) { note in
            let title = (note.object as? NSWindow)?.title
            MainActor.assumeIsolated {
                guard LaunchScreen.preference == .welcome, !AppSettings.isSelfTest else { return }
                Task { @MainActor in
                    try? await Task.sleep(for: .milliseconds(400))
                    guard !NSApp.windows.contains(where: { $0.isVisible && !($0 is NSPanel) && $0.styleMask.contains(.titled) }) else { return }
                    if title == WelcomeScreen.title { NSApp.terminate(nil) } else { Windows.open(.welcome) }
                }
            }
        }
    }
}
