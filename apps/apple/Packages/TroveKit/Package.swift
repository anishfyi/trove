// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "TroveKit",
    platforms: [
        .macOS(.v14),
        .iOS(.v17),
    ],
    products: [
        .library(
            name: "TroveKit",
            targets: ["TroveKit"]
        ),
    ],
    targets: [
        .target(
            name: "TroveKit",
            path: "Sources/TroveKit",
            swiftSettings: [
                .enableUpcomingFeature("StrictConcurrency"),
            ]
        ),
        .testTarget(
            name: "TroveKitTests",
            dependencies: ["TroveKit"],
            path: "Tests/TroveKitTests"
        ),
    ]
)
