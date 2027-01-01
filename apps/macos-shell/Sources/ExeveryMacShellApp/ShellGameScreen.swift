import AppKit
import ExeveryMacShellCore

/// The display the game in front is on. macOS's main one need not be it.
@MainActor public enum ShellGameScreen {
    /// The Windows program in front.
    public static var program: NSRunningApplication? {
        guard let app = NSWorkspace.shared.frontmostApplication, let path = app.executableURL?.path,
            path.contains("/.exevery-runtime-links/") || path.contains("/runtimes/\(ShellRuntimePaths.hostMetalRuntimeID)/")
        else { return nil }
        return app
    }
    public static var now: NSScreen? {
        guard let program else { return nil }
        // The only one: no need to look for the window.
        if NSScreen.screens.count < 2 { return NSScreen.screens.first }
        return ShellGameDisplay.of(pid: program.processIdentifier).flatMap(ShellGameDisplay.screen)
    }
    /// The screen under a window's bounds as the window server gives them, from the top left.
    public static func under(_ bounds: CGRect) -> NSScreen? {
        let point = NSPoint(x: bounds.midX, y: (NSScreen.screens.first?.frame.maxY ?? 0) - bounds.midY)
        return NSScreen.screens.first { $0.frame.contains(point) }
    }
}
