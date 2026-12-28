// swift-tools-version: 6.0

import Foundation
import PackageDescription

let packageDir = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
let nightFfiLibDir = packageDir.appendingPathComponent("../target/release").standardized.path

let package = Package(
    name: "DarkNightMac",
    platforms: [
        .macOS(.v15)
    ],
    products: [
        .library(name: "DarkNightMacKit", targets: ["DarkNightMacKit"]),
        .executable(name: "DarkNightMac", targets: ["DarkNightMac"]),
    ],
    dependencies: [
        .package(path: "../../creo-ui/packages/swift"),
        .package(
            url: "https://github.com/chronista-club/club-unison.git",
            revision: "a0f4e929317c38b82ba52f96b9acffb909c05945"
        ),
        .package(
            url: "https://github.com/chronista-club/lnx.git",
            exact: "0.4.1"
        ),
    ],
    targets: [
        .target(
            name: "CNightFFI",
            path: "Sources/CNightFFI",
            publicHeadersPath: "include",
            linkerSettings: [
                .unsafeFlags(["-L\(nightFfiLibDir)", "-lnight_ffi"]),
                .linkedLibrary("c++"),
            ]
        ),
        .target(
            name: "DarkNightMacKit",
            dependencies: [
                "CNightFFI",
                .product(name: "CreoUI", package: "swift"),
                .product(name: "UnisonClient", package: "club-unison"),
                .product(name: "LnxClient", package: "lnx"),
            ],
            path: "Sources/DarkNightMacKit",
            swiftSettings: [
                .swiftLanguageMode(.v5)
            ]
        ),
        .executableTarget(
            name: "DarkNightMac",
            dependencies: ["DarkNightMacKit"],
            path: "Sources/DarkNightMac",
            swiftSettings: [
                .swiftLanguageMode(.v5)
            ]
        ),
        .testTarget(
            name: "DarkNightMacTests",
            dependencies: [
                "DarkNightMacKit",
                .product(name: "LnxClient", package: "lnx"),
            ],
            path: "Tests/DarkNightMacTests",
            swiftSettings: [
                .swiftLanguageMode(.v5)
            ]
        ),
    ]
)
