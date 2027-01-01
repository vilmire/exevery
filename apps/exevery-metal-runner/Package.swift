// swift-tools-version: 5.9

import PackageDescription

let package = Package(
    name: "ExeveryMetalRunner",
    platforms: [
        .macOS(.v13)
    ],
    products: [
        .executable(name: "exevery-metal-runner", targets: ["ExeveryMetalRunner"]),
        .executable(name: "exevery-dxmt-pipeline", targets: ["ExeveryDxmtPipeline"]),
        .library(name: "ExeveryMetalRunnerCore", targets: ["ExeveryMetalRunnerCore"])
    ],
    dependencies: [.package(path: "../drive-support")],
    targets: [
        .target(name: "SpawnBoundary"),
        .target(
            name: "ExeveryMetalRunnerCore",
            dependencies: ["SpawnBoundary", .product(name: "ExeveryDriveSupport", package: "drive-support")]
        ),
        .executableTarget(
            name: "ExeveryMetalRunner",
            dependencies: ["ExeveryMetalRunnerCore"]
        ),
        .executableTarget(name: "ExeveryDxmtPipeline")
    ]
)
