import AppKit
import Foundation

/// The launch or install progress the web UI shows, on the Dock icon too, so it
/// can be followed while the window is behind the game or launcher being
/// opened. The page posts `{ percent: <0...100 | null> }` to the
/// `exeveryDockProgress` message handler when the value changes (see
/// `apps/web-ui/src/app/dockProgress.ts`); null means nothing is in progress.
public enum ShellDockProgress {
    public static let handlerName = "exeveryDockProgress"

    /// The percent in a message body: 0...100, or nil to clear. A body that is
    /// not a progress message is also nil, so a malformed one clears rather than
    /// leaving a stale bar.
    public static func percent(fromMessageBody body: Any) -> Int? {
        guard let dict = body as? [String: Any], let raw = dict["percent"] as? NSNumber else {
            return nil
        }
        let value = raw.doubleValue
        guard value.isFinite else { return nil }
        return Int(max(0, min(100, value.rounded())))
    }

    /// The app icon with a progress bar along its bottom, as Finder draws a
    /// download's. `icon` is drawn to fill `size`.
    public static func image(icon: NSImage, percent: Int, size: NSSize = NSSize(width: 128, height: 128)) -> NSImage {
        let clamped = CGFloat(max(0, min(100, percent))) / 100
        return NSImage(size: size, flipped: false) { rect in
            icon.draw(in: rect)
            let inset = rect.width * 0.12
            let height = rect.height * 0.11
            let track = NSRect(x: rect.minX + inset, y: rect.minY + rect.height * 0.06,
                               width: rect.width - inset * 2, height: height)
            let radius = height / 2
            NSColor(white: 0, alpha: 0.55).setFill()
            NSBezierPath(roundedRect: track, xRadius: radius, yRadius: radius).fill()
            let inner = track.insetBy(dx: height * 0.18, dy: height * 0.18)
            if clamped > 0 {
                var fill = inner
                fill.size.width = max(inner.height, inner.width * clamped)
                ReviewStyle.primary.setFill()
                NSBezierPath(roundedRect: fill, xRadius: inner.height / 2, yRadius: inner.height / 2).fill()
            }
            return true
        }
    }
}

/// Shows `ShellDockProgress` on the app's Dock tile and restores the plain icon
/// when progress ends.
@MainActor
public final class ShellDockProgressPresenter {
    private var shown: Int?
    private let tile: NSDockTile
    private let icon: () -> NSImage?

    public init(tile: NSDockTile = NSApp.dockTile, icon: @escaping () -> NSImage? = { NSApp.applicationIconImage }) {
        self.tile = tile
        self.icon = icon
    }

    public func show(_ percent: Int?) {
        guard percent != shown else { return }
        shown = percent
        if let percent, let icon = icon() {
            let view = NSImageView(frame: NSRect(origin: .zero, size: tile.size))
            view.imageScaling = .scaleProportionallyUpOrDown
            view.image = ShellDockProgress.image(icon: icon, percent: percent)
            tile.contentView = view
        } else {
            tile.contentView = nil
        }
        tile.display()
    }
}
