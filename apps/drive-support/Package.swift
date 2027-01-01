// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "ExeveryDriveSupport",
    platforms: [.macOS(.v13)],
    products: [.library(name: "ExeveryDriveSupport", targets: ["ExeveryDriveSupport"])],
    targets: [.target(name: "ExeveryDriveSupport")]
)
