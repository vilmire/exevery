import CoreGraphics
import Foundation

public enum ShellWindowPresentation {
    // Sized for a handful of apps; the top bar's layout fits down to the minimum.
    public static let defaultWidth: Double = 980
    public static let defaultHeight: Double = 660
    public static let minimumWidth: Double = 760
    public static let minimumHeight: Double = 520
}

public enum ShellWindowDragRegionPolicy {
    public static let headerDragHeightPoints: CGFloat = 56
    public static let trafficLightExclusionRightX: CGFloat = 76
    public static let trafficLightExclusionBottomY = headerDragHeightPoints

    // Measure from the content edge, not from an assumed AppKit title height.
    public static func buttonRowOffset(centerFromTop: CGFloat, flipped: Bool) -> CGFloat {
        let delta = headerDragHeightPoints / 2 - centerFromTop
        guard centerFromTop >= 8, centerFromTop <= headerDragHeightPoints,
              abs(delta) >= 0.5 else { return 0 }
        return flipped ? delta : -delta
    }

    /// Whether a mouse-down at `(x, yFromTop)` in the window's content should drag
    /// the window.
    ///
    /// - Parameters:
    ///   - isInteractiveElementHit: the pointer is over a control in the header.
    ///   - interactiveHeaderRightInsetWidth: width kept free for controls at the right
    ///     end of the header while the page has not reported where they are.
    public static func shouldPerformWindowDrag(
        x: CGFloat,
        yFromTop: CGFloat,
        windowWidth: CGFloat = CGFloat(ShellWindowPresentation.defaultWidth),
        isInteractiveElementHit: Bool = false,
        interactiveHeaderRightInsetWidth: CGFloat = 0
    ) -> Bool {
        guard yFromTop >= 0, x >= 0 else {
            return false
        }
        // Never take clicks from the traffic lights.
        if x < trafficLightExclusionRightX && yFromTop < trafficLightExclusionBottomY {
            return false
        }
        if isInteractiveElementHit {
            return false
        }
        if yFromTop < headerDragHeightPoints {
            if interactiveHeaderRightInsetWidth > 0 && x > (windowWidth - interactiveHeaderRightInsetWidth) {
                return false
            }
            return true
        }
        return false
    }
}

