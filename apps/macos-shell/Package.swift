// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "ExeveryMacShell",
    platforms: [
        .macOS(.v13)
    ],
    products: [
        .library(name: "ExeveryMacShellCore", targets: ["ExeveryMacShellCore"]),
        // The whole app but its entry point, for a program that adds features.
        .library(name: "ExeveryMacShellApp", targets: ["ExeveryMacShellApp"]),
        .executable(name: "ExeveryMacShell", targets: ["ExeveryMacShell"])
    ],
    dependencies: [.package(path: "../drive-support")],
    targets: [
        .target(name: "ExeveryMacShellCore", dependencies: [
            .product(name: "ExeveryDriveSupport", package: "drive-support")
        ], resources: [.embedInCode("installerPolicies.json"), .embedInCode("launcherHelpers.json"), .embedInCode("launcherSettings.json"), .embedInCode("storeSlugs.json"), .embedInCode("libraryRules.json")]),
        .target(
            name: "ExeveryMacShellApp",
            dependencies: ["ExeveryMacShellCore"]
        ),
        .executableTarget(
            name: "ExeveryMacShell",
            dependencies: ["ExeveryMacShellApp"]
        )
    ]
)
