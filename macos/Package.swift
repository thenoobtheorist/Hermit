// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "Hermit",
    platforms: [
        .macOS(.v14)
    ],
    products: [
        .executable(name: "Hermit", targets: ["Hermit"])
    ],
    dependencies: [
        .package(url: "https://github.com/stasel/WebRTC.git", from: "125.0.0")
    ],
    targets: [
        .systemLibrary(
            name: "HermitCoreFFI",
            path: "Sources/HermitCoreFFI"
        ),
        .executableTarget(
            name: "Hermit",
            dependencies: [
                "HermitCoreFFI",
                .product(name: "WebRTC", package: "WebRTC")
            ],
            path: "Sources/Hermit",
            resources: [
                .process("Resources")
            ],
            linkerSettings: [
                .unsafeFlags(["-LHermit/Libs", "-lhermit_core"]),
                .linkedLibrary("sqlite3"),
                .linkedFramework("Security"),
                .linkedFramework("SystemConfiguration")
            ]
        )
    ]
)
