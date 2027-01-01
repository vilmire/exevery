import CoreGraphics

/// Whether low-latency full screen can work on the displays in use: the Mac's own,
/// at up to 60 Hz, with no other one connected. The runtime's Mac driver decides by
/// the same rule, so change both together.
public enum CanvasDisplay {
    static let maxHz = 60.0

    public static func supported(displays: Int, builtIn: Bool, hz: Double) -> Bool {
        // A display that names no rate (0) has a fixed one.
        displays == 1 && builtIn && hz <= maxHz + 0.5
    }

    /// `display` is the one the game is on.
    public static func supported(on display: CGDirectDisplayID) -> Bool {
        var count: UInt32 = 0
        guard CGGetOnlineDisplayList(0, nil, &count) == .success, let mode = CGDisplayCopyDisplayMode(display) else { return true }
        return supported(displays: Int(count), builtIn: CGDisplayIsBuiltin(display) != 0, hz: mode.refreshRate)
    }
}
