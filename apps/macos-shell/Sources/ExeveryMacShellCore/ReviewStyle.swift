import AppKit
import QuartzCore

/// Native dialogs may run in a separate process from the web view.
public enum ReviewStyle {
    private static let key = "exevery.appearance"

    public static func sync(_ choice: String) {
        guard ["light", "dark", "system"].contains(choice) else { return }
        if UserDefaults.standard.string(forKey: key) != choice {
            UserDefaults.standard.set(choice, forKey: key)
        }
    }

    static var appearance: NSAppearance? {
        switch UserDefaults.standard.string(forKey: key) {
        case "light": NSAppearance(named: .aqua)
        case "dark": NSAppearance(named: .darkAqua)
        default: nil
        }
    }

    // Match the app's surface, text and primary action tokens.
    private static func color(_ light: Int, _ dark: Int) -> NSColor {
        NSColor(name: nil) { appearance in
            let rgb = appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? dark : light
            return NSColor(srgbRed: CGFloat(rgb >> 16) / 255, green: CGFloat(rgb >> 8 & 255) / 255,
                           blue: CGFloat(rgb & 255) / 255, alpha: 1)
        }
    }

    static let surface = color(0xffffff, 0x22232c)
    static let inset = color(0xf7f7f9, 0x16171d)
    static let secondary = color(0xf0f1f5, 0x30313b)
    static let text = color(0x20222e, 0xf4f4f7)
    static let muted = color(0x606474, 0xb0b3c1)
    static let primary = color(0xd94321, 0xff926e)
    static let pressed = color(0xbd341a, 0xffa483)
    static let onPrimary = color(0xffffff, 0x241916)
}

@MainActor final class ReviewButton: NSButton {
    override var intrinsicContentSize: NSSize {
        let size = (title as NSString).size(withAttributes: [.font: labelFont])
        return NSSize(width: max(80, ceil(size.width) + 28), height: 36)
    }

    private var labelFont: NSFont { .systemFont(ofSize: 13, weight: .medium) }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    override func draw(_ dirtyRect: NSRect) {
        let primary = tag == 1
        let fill = primary ? (isHighlighted ? ReviewStyle.pressed : ReviewStyle.primary)
                           : (isHighlighted ? ReviewStyle.muted.withAlphaComponent(0.25) : ReviewStyle.secondary)
        fill.setFill()
        NSBezierPath(roundedRect: bounds, xRadius: 10, yRadius: 10).fill()
        let style = NSMutableParagraphStyle()
        style.alignment = .center
        let color = isEnabled ? (primary ? ReviewStyle.onPrimary : ReviewStyle.text) : ReviewStyle.muted
        let label = NSAttributedString(string: title, attributes: [
            .font: labelFont, .foregroundColor: color, .paragraphStyle: style
        ])
        let height = ceil(label.size().height)
        label.draw(in: NSRect(x: 0, y: floor((bounds.height - height) / 2), width: bounds.width, height: height))
    }

    override func drawFocusRingMask() {
        NSBezierPath(roundedRect: bounds, xRadius: 10, yRadius: 10).fill()
    }
}

/// A lengthless transfer has no meaningful percentage. Let Core Animation
/// move the indicator independently of the file-size sampling interval.
@MainActor final class ReviewProgress: NSView {
    private let fill = CALayer()
    var fraction: Double? {
        didSet {
            if fraction != oldValue { needsLayout = true }
        }
    }
    override var intrinsicContentSize: NSSize { NSSize(width: NSView.noIntrinsicMetric, height: 7) }

    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        layer?.addSublayer(fill)
        layer?.masksToBounds = true
        setAccessibilityElement(true)
        setAccessibilityRole(.progressIndicator)
    }

    required init?(coder: NSCoder) { nil }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        needsLayout = true
    }

    override func layout() {
        super.layout()
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        defer { CATransaction.commit() }
        effectiveAppearance.performAsCurrentDrawingAppearance {
            layer?.backgroundColor = ReviewStyle.secondary.cgColor
            fill.backgroundColor = ReviewStyle.primary.cgColor
        }
        layer?.cornerRadius = bounds.height / 2
        fill.cornerRadius = bounds.height / 2
        let width = bounds.width * min(1, max(0, fraction ?? 0.28))
        fill.frame = CGRect(x: fraction == nil ? (bounds.width - width) / 2 : 0, y: 0,
                            width: width, height: bounds.height)
        guard fraction == nil, !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion else {
            fill.removeAnimation(forKey: "pending")
            return
        }
        let sweep = CABasicAnimation(keyPath: "position.x")
        sweep.fromValue = width / 2
        sweep.toValue = bounds.width - width / 2
        sweep.duration = 1.2
        sweep.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
        sweep.autoreverses = true
        sweep.repeatCount = .infinity
        fill.add(sweep, forKey: "pending")
    }
}
