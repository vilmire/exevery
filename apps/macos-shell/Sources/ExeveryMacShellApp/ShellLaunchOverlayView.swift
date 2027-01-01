import AppKit
import ExeveryMacShellCore

/// Covers the web view until the web UI's first navigation finishes. It has the same
/// canvas colour as the window and the page, so neither a white flash nor an empty
/// window shows.
@MainActor
final class ShellLaunchOverlayView: NSView {
    private let iconView = NSImageView()
    private let titleLabel = NSTextField(labelWithString: "")
    private let captionLabel = NSTextField(labelWithString: "")
    private let spinner = NSProgressIndicator()
    private(set) var isDismissed = false

    init(productName: String, caption: String, icon: NSImage?) {
        super.init(frame: .zero)
        wantsLayer = true
        layer?.backgroundColor = ShellAppearance.windowBackgroundColor.cgColor
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityLabel("\(productName) — \(caption)")

        iconView.image = icon
        iconView.imageScaling = .scaleProportionallyUpOrDown
        iconView.translatesAutoresizingMaskIntoConstraints = false
        iconView.wantsLayer = true
        iconView.shadow = {
            let shadow = NSShadow()
            shadow.shadowColor = NSColor.black.withAlphaComponent(0.18)
            shadow.shadowOffset = NSSize(width: 0, height: -2)
            shadow.shadowBlurRadius = 10
            return shadow
        }()

        titleLabel.stringValue = productName
        titleLabel.font = .systemFont(ofSize: 15, weight: .semibold)
        titleLabel.textColor = ShellAppearance.primaryTextColor
        titleLabel.alignment = .center

        captionLabel.stringValue = caption
        captionLabel.font = .systemFont(ofSize: 12, weight: .regular)
        captionLabel.textColor = ShellAppearance.tertiaryTextColor
        captionLabel.alignment = .center

        spinner.style = .spinning
        spinner.controlSize = .small
        spinner.isIndeterminate = true
        spinner.isDisplayedWhenStopped = false
        spinner.startAnimation(nil)

        let textStack = NSStackView(views: [titleLabel, captionLabel])
        textStack.orientation = .vertical
        textStack.alignment = .centerX
        textStack.spacing = CGFloat(ShellAppearanceTokens.Spacing.xxs)

        let stack = NSStackView(views: [iconView, textStack, spinner])
        stack.orientation = .vertical
        stack.alignment = .centerX
        stack.spacing = CGFloat(ShellAppearanceTokens.Spacing.md)
        stack.setCustomSpacing(CGFloat(ShellAppearanceTokens.Spacing.lg), after: textStack)
        stack.translatesAutoresizingMaskIntoConstraints = false
        addSubview(stack)

        NSLayoutConstraint.activate([
            iconView.widthAnchor.constraint(equalToConstant: 72),
            iconView.heightAnchor.constraint(equalToConstant: 72),
            stack.centerXAnchor.constraint(equalTo: centerXAnchor),
            // Slightly above the middle, which looks centred.
            stack.centerYAnchor.constraint(equalTo: centerYAnchor, constant: -16),
            stack.leadingAnchor.constraint(greaterThanOrEqualTo: leadingAnchor, constant: CGFloat(ShellAppearanceTokens.Spacing.lg)),
            stack.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor, constant: -CGFloat(ShellAppearanceTokens.Spacing.lg))
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    /// Lets the user drag the window by the overlay while the web UI is still loading.
    override var mouseDownCanMoveWindow: Bool { true }

    override func mouseDown(with event: NSEvent) {
        window?.performDrag(with: event)
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        effectiveAppearance.performAsCurrentDrawingAppearance {
            layer?.backgroundColor = ShellAppearance.windowBackgroundColor.cgColor
        }
    }

    /// Fades the overlay out and removes it. Safe to call more than once.
    func dismiss(animated: Bool = true) {
        guard !isDismissed else { return }
        isDismissed = true
        let reduceMotion = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        guard animated, !reduceMotion else {
            spinner.stopAnimation(nil)
            removeFromSuperview()
            return
        }
        NSAnimationContext.runAnimationGroup({ context in
            context.duration = 0.22
            context.timingFunction = CAMediaTimingFunction(name: .easeOut)
            animator().alphaValue = 0
        }, completionHandler: { [weak self] in
            Task { @MainActor in
                self?.spinner.stopAnimation(nil)
                self?.removeFromSuperview()
            }
        })
    }
}
