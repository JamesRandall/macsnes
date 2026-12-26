// swift-tools-version: 6.2
import PackageDescription

// The core is Rust: scripts/build-core.sh makes build/lib/libsnes.a first
// (scripts/build-app.sh does everything).
let package = Package(
    name: "MacSNES",
    platforms: [.macOS(.v26)],
    products: [
        .executable(name: "macsnes-mcp", targets: ["macsnes-mcp"]),
        .executable(name: "MacSNES", targets: ["MacSNES"]),
    ],
    dependencies: [
        .package(url: "https://github.com/sparkle-project/Sparkle", from: "2.6.0"),
    ],
    targets: [
        .systemLibrary(name: "CSNES", path: "ffi/include"),
        .target(name: "SNESKit", dependencies: ["CSNES"], path: "Apps/SNESKit",
                linkerSettings: [.unsafeFlags(["-L\(Context.packageDirectory)/build/lib"])]),
        .target(name: "SNESAgent", dependencies: ["SNESKit"], path: "Tools/SNESAgent"),
        .executableTarget(name: "macsnes-mcp", dependencies: ["SNESAgent"], path: "Tools/macsnes-mcp"),
        .executableTarget(
            name: "MacSNES",
            dependencies: ["SNESKit", "SNESAgent", .product(name: "Sparkle", package: "Sparkle")],
            path: "Apps/MacSNES",
            exclude: ["Info.plist", "Resources"],
            // Sparkle.framework is embedded in Contents/Frameworks.
            linkerSettings: [.unsafeFlags(["-Xlinker", "-rpath", "-Xlinker", "@executable_path/../Frameworks"])]
        ),
        .testTarget(name: "SNESAgentTests", dependencies: ["SNESAgent"], path: "Tests/SNESAgentTests"),
    ],
    swiftLanguageModes: [.v5]
)
