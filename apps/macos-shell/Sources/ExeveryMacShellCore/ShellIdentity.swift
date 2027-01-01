import CoreGraphics
import Foundation

/// Which app this is: its name, its icon and where it keeps its things. An app
/// built on this shell sets its own before anything else runs, so that two of
/// them on one Mac share no name, settings or data.
public struct ShellIdentity: Sendable {
    public var name: String
    /// What the About panel adds below the version.
    public var about: String?
    public var bundleIdentifier: String
    /// In `~/Library/Application Support`, for environments, runtimes and settings.
    /// The core of the same app names the same one (`Edition::data_folder`).
    public var dataFolder: String
    /// The start of the bundle identifiers of the Mac shortcuts it makes.
    public var shortcutIdentifier: String
    /// Settings of older versions, by the bundle identifiers they had.
    public var earlierBundleIdentifiers: [String]
    /// Brings what older versions kept elsewhere: Application Support, then the data folder.
    public var prepareDataFolder: @Sendable (URL, URL) -> Void
    public var iconBody: (top: CGColor, bottom: CGColor)
    /// Draws the icon over its body, on a canvas of 1024 with the origin at the top left.
    public var drawIcon: @Sendable (CGContext) -> Void
    /// Draws the menu bar icon on a canvas of 64, in black: only the alpha counts.
    public var drawMenuBarIcon: @Sendable (CGContext) -> Void

    public init(
        name: String, about: String? = nil, bundleIdentifier: String, dataFolder: String,
        shortcutIdentifier: String, earlierBundleIdentifiers: [String] = [],
        prepareDataFolder: @escaping @Sendable (URL, URL) -> Void = { _, _ in },
        iconBody: (top: CGColor, bottom: CGColor),
        drawIcon: @escaping @Sendable (CGContext) -> Void,
        drawMenuBarIcon: @escaping @Sendable (CGContext) -> Void
    ) {
        self.name = name
        self.about = about
        self.bundleIdentifier = bundleIdentifier
        self.dataFolder = dataFolder
        self.shortcutIdentifier = shortcutIdentifier
        self.earlierBundleIdentifiers = earlierBundleIdentifiers
        self.prepareDataFolder = prepareDataFolder
        self.iconBody = iconBody
        self.drawIcon = drawIcon
        self.drawMenuBarIcon = drawMenuBarIcon
    }

    /// Set once, before the app starts; only read after that.
    nonisolated(unsafe) public static var current = community

    /// The app as this repository builds it.
    public static let community = ShellIdentity(
        name: "Exevery Community",
        about: "Community Edition, built from source.",
        bundleIdentifier: "com.exevery.community",
        dataFolder: "Exevery Community",
        shortcutIdentifier: "com.exevery.community.shortcut",
        iconBody: (ShellBrandIcon.srgb(0x5B, 0x6B, 0x7A), ShellBrandIcon.srgb(0x3E, 0x4C, 0x59)),
        drawIcon: { window($0, scale: 1, color: ShellBrandIcon.srgb(0xFF, 0xFF, 0xFF)) },
        drawMenuBarIcon: { context in
            context.translateBy(x: 32, y: 32)
            context.scaleBy(x: 0.1, y: 0.1)
            context.translateBy(x: -512, y: -512)
            window(context, scale: 1.2, color: ShellBrandIcon.srgb(0, 0, 0))
        }
    )

    /// A window with a title bar, and a triangle in it.
    private static func window(_ context: CGContext, scale: CGFloat, color: CGColor) {
        let line = 40 * scale
        context.setStrokeColor(color)
        context.setFillColor(color)
        context.setLineWidth(line)
        context.addPath(CGPath(
            roundedRect: CGRect(x: 262, y: 292, width: 500, height: 440), cornerWidth: 56, cornerHeight: 56, transform: nil))
        context.strokePath()
        context.fill(CGRect(x: 262, y: 396 - line / 2, width: 500, height: line))
        context.move(to: CGPoint(x: 446, y: 478))
        context.addLine(to: CGPoint(x: 612, y: 566))
        context.addLine(to: CGPoint(x: 446, y: 654))
        context.closePath()
        context.fillPath()
    }
}
