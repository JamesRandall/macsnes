import Foundation

/// MacSNES's Top 25: what to look out on your shelves. It's a guide, not
/// a shop: each lights up when your own copy of it is in the library.
struct Classic: Identifiable, Hashable {
    let rank: Int
    let title: String
    let year: Int
    let developer: String
    let genre: String
    let blurb: String
    /// What else it's been called: elsewhere, or by its own cartridge.
    var also: [String] = []
    let hue: Double
    var pad = "a controller"
    var id: Int { rank }

    private static func plain(_ s: String) -> String { s.lowercased().replacingOccurrences(of: "&", with: "and").filter { $0.isLetter || $0.isNumber } }
    private static let byName: [String: Classic] = Dictionary(all.flatMap { c in ([c.title] + c.also).map { (plain($0), c) } }, uniquingKeysWith: { a, _ in a })

    /// By a file's name, or by what the cartridge calls itself.
    static func matching(title: String, header: String?) -> Classic? {
        byName[plain(title)] ?? header.flatMap { byName[plain($0)] }
    }

    static let all: [Classic] = [
        .init(rank: 1, title: "The Legend of Zelda: A Link to the Past", year: 1991, developer: "Nintendo", genre: "Action adventure", blurb: "Two worlds, one laid over the other, and a sword in the rain. Nearly everything Zelda has done since was done here first.", also: ["Legend of Zelda, The - A Link to the Past", "The Legend of Zelda", "Zelda no Densetsu"], hue: 0.36),
        .init(rank: 2, title: "Super Metroid", year: 1994, developer: "Nintendo", genre: "Exploration", blurb: "Alone on Zebes, with a map to fill in and hardly a word said. It trusts you to find the way, and you do.", hue: 0.06),
        .init(rank: 3, title: "Chrono Trigger", year: 1995, developer: "Square", genre: "Role-playing", blurb: "From the end of the world to the start of it, and back by breakfast. Quick, warm, and with more endings than you’ll see in one go.", hue: 0.58),
        .init(rank: 4, title: "Super Mario World", year: 1990, developer: "Nintendo", genre: "Platform", blurb: "The one that came in the box. A cape, a dinosaur and ninety-six exits, a good few of them where you’d never think to look.", also: ["SUPER MARIOWORLD"], hue: 0.13),
        .init(rank: 5, title: "Final Fantasy VI", year: 1994, developer: "Square", genre: "Role-playing", blurb: "Fourteen heroes, one very bad clown, and a night at the opera. It was Final Fantasy III in America.", also: ["Final Fantasy III", "Final Fantasy 3", "Final Fantasy 6"], hue: 0.72),
        .init(rank: 6, title: "Yoshi’s Island", year: 1995, developer: "Nintendo", genre: "Platform", blurb: "Told to make it look like Donkey Kong Country, they reached for the crayons. There’s a SuperFX 2 in the cartridge, stretching and squashing.", also: ["Super Mario World 2 - Yoshi's Island", "Super Mario World 2: Yoshi’s Island", "YOSHI'S ISLAND"], hue: 0.28),
        .init(rank: 7, title: "Super Mario Kart", year: 1992, developer: "Nintendo", genre: "Racing", blurb: "Mode 7, a DSP in the cartridge, and friendships ended by a red shell. Best with somebody in port 2.", hue: 0.02, pad: "two controllers"),
        .init(rank: 8, title: "Donkey Kong Country 2", year: 1995, developer: "Rare", genre: "Platform", blurb: "Pirates, brambles and the best music on the console. Diddy’s Kong Quest is the one the others are measured by.", also: ["Donkey Kong Country 2 - Diddy's Kong Quest", "DIDDY'S KONG QUEST"], hue: 0.09),
        .init(rank: 9, title: "Street Fighter II Turbo", year: 1993, developer: "Capcom", genre: "Fighting", blurb: "The arcade came home, and this is why the pad has six buttons.", also: ["Street Fighter II Turbo - Hyper Fighting", "STREET FIGHTER2 TURBO"], hue: 0.0, pad: "two controllers"),
        .init(rank: 10, title: "EarthBound", year: 1994, developer: "Ape and HAL Laboratory", genre: "Role-playing", blurb: "A boy, a baseball bat and a suburb gone wrong. Mother 2, if you’re in Japan; funny and strange wherever you are.", also: ["EARTH BOUND", "Mother 2"], hue: 0.5),
        .init(rank: 11, title: "Super Mario RPG", year: 1996, developer: "Square", genre: "Role-playing", blurb: "Square and Nintendo, together just the once. An SA-1 in the cartridge does the heavy lifting.", also: ["Super Mario RPG - Legend of the Seven Stars", "Super Mario RPG: Legend of the Seven Stars"], hue: 0.95),
        .init(rank: 12, title: "Mega Man X", year: 1993, developer: "Capcom", genre: "Action", blurb: "The opening stage teaches you the whole game, and never tells you it’s doing it.", also: ["MEGAMAN X", "Rockman X"], hue: 0.6),
        .init(rank: 13, title: "Star Fox", year: 1993, developer: "Nintendo and Argonaut", genre: "Shooter", blurb: "Polygons, on this? A processor in the cartridge drew them: the first SuperFX. It was Starwing in Europe.", also: ["Starwing", "Star Wing", "STARFOX"], hue: 0.66),
        .init(rank: 14, title: "F-Zero", year: 1990, developer: "Nintendo", genre: "Racing", blurb: "There on the first day, to show what mode 7 was for. Still very fast.", hue: 0.62),
        .init(rank: 15, title: "Secret of Mana", year: 1993, developer: "Square", genre: "Action role-playing", blurb: "A role-playing game to share, with a menu that goes round in rings and a score to leave running.", also: ["Seiken Densetsu 2"], hue: 0.42),
        .init(rank: 16, title: "Contra III: The Alien Wars", year: 1992, developer: "Konami", genre: "Run and gun", blurb: "It hangs you from a missile, and that’s not the end of the level. Super Probotector in Europe, where everyone’s a robot.", also: ["CONTRA3 THE ALIEN WARS", "Contra III", "Super Probotector", "Super Probotector - Alien Rebels", "Contra Spirits"], hue: 0.03, pad: "two controllers"),
        .init(rank: 17, title: "Super Castlevania IV", year: 1991, developer: "Konami", genre: "Action", blurb: "A whip that goes every way there is, rooms that turn right round, and an organ in the dark.", also: ["SUPER CASTLEVANIA 4", "Akumajou Dracula"], hue: 0.78),
        .init(rank: 18, title: "Kirby Super Star", year: 1996, developer: "HAL Laboratory", genre: "Platform", blurb: "Eight games, it says on the box, and a friend for all of them. Kirby’s Fun Pak in Europe. This one’s got an SA-1.", also: ["Kirby's Fun Pak", "Hoshi no Kirby Super Deluxe"], hue: 0.91, pad: "two controllers"),
        .init(rank: 19, title: "Donkey Kong Country", year: 1994, developer: "Rare", genre: "Platform", blurb: "Drawn on workstations and squeezed into a cartridge. People thought it was the next console.", hue: 0.1),
        .init(rank: 20, title: "Terranigma", year: 1995, developer: "Quintet", genre: "Action role-playing", blurb: "Bring back the continents, then the birds, then us. It never came out in America, so Europe’s cartridges are the English ones.", also: ["TERRANIGMA P", "Tenchi Souzou"], hue: 0.55),
        .init(rank: 21, title: "Pilotwings", year: 1990, developer: "Nintendo", genre: "Flying", blurb: "A light aeroplane, a parachute, a rocket belt and a patient instructor. The first cartridge with a DSP in.", also: ["PILOT WINGS"], hue: 0.54),
        .init(rank: 22, title: "ActRaiser", year: 1990, developer: "Quintet", genre: "Action and building", blurb: "Clear out the monsters, then look after the town that moves in. The music was a shock in 1990, and it still is.", hue: 0.12),
        .init(rank: 23, title: "Harvest Moon", year: 1996, developer: "Pack-In-Video", genre: "Farming", blurb: "Turnips, a cow and a dance in the village square. A whole kind of game started on this little farm.", also: ["Bokujou Monogatari"], hue: 0.25),
        .init(rank: 24, title: "SimCity", year: 1991, developer: "Nintendo", genre: "Building", blurb: "Will Wright’s city, with Nintendo’s touches: the seasons, the presents, and Dr Wright himself.", also: ["Sim City"], hue: 0.33),
        .init(rank: 25, title: "Mario Paint", year: 1992, developer: "Nintendo", genre: "Drawing", blurb: "Draw, animate, compose, and swat flies. It came with a mouse, and yours will do: set port 1 to Mouse.", also: ["MARIOPAINT"], hue: 0.97, pad: "a mouse, in port 1"),
    ]
}

/// A program that comes with MacSNES.
struct Included: Identifiable {
    let file: String, title: String, detail: String, about: String, hue: Double
    var id: String { file }
    var url: URL? { AppSettings.resource("programs/\(file)") }
    static let all: [Included] = [
        .init(file: "Hello.asm", title: "Hello", detail: "Demo · 65816", about: "Three backgrounds, a sky made of HDMA, water that moves, and a tune on the sound processor.", hue: 0.57),
        .init(file: "Flying.asm", title: "Flying", detail: "Demo · Mode 7", about: "The console’s party piece: one big picture, laid flat and flown over. B goes, Y stops, and the D-pad turns.", hue: 0.33),
        .init(file: "Bricks.asm", title: "Bricks", detail: "Game · 65816", about: "A bat, a ball and a wall. START to play, B lets the ball go. The best score’s kept in the cartridge.", hue: 0.02),
    ]
}
