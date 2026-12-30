// swift-tools-version: 6.0
// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Orlum contributors

import PackageDescription

let package = Package(
    name: "Orlum",
    platforms: [.macOS(.v14)],
    products: [
        .library(name: "OrlumKit", targets: ["OrlumKit"]),
        .library(name: "OrlumAppCore", targets: ["OrlumAppCore"]),
        .executable(name: "Orlum", targets: ["Orlum"]),
    ],
    targets: [
        .target(name: "OrlumKit"),
        .target(name: "OrlumAppCore", dependencies: ["OrlumKit"]),
        .executableTarget(name: "Orlum", dependencies: ["OrlumKit", "OrlumAppCore"]),
        .testTarget(name: "OrlumKitTests", dependencies: ["OrlumKit"], resources: [.copy("Fixtures")]),
        .testTarget(name: "OrlumAppCoreTests", dependencies: ["OrlumKit", "OrlumAppCore"]),
    ],
    swiftLanguageModes: [.v6]
)
