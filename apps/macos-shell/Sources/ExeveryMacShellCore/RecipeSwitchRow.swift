import AppKit

/// Shared by setup consent and recipe fields. The host supplies the initial
/// state and reads the value when the user confirms the enclosing panel.
@MainActor public final class RecipeSwitchRow: NSStackView {
    public let control = NSSwitch()

    public init(_ name: String, enabled: Bool = false, width: CGFloat) {
        super.init(frame: .zero)
        orientation = .horizontal
        alignment = .centerY
        spacing = 12
        widthAnchor.constraint(equalToConstant:width).isActive = true
        let label = NSTextField(wrappingLabelWithString:name)
        label.preferredMaxLayoutWidth = width - 54
        label.setContentHuggingPriority(.defaultLow, for:.horizontal)
        label.setContentCompressionResistancePriority(.required, for:.vertical)
        label.setAccessibilityElement(false)
        label.addGestureRecognizer(NSClickGestureRecognizer(target:self, action:#selector(toggle)))
        control.state = enabled ? .on : .off
        control.setAccessibilityLabel(name)
        control.setContentHuggingPriority(.required, for:.horizontal)
        control.setContentCompressionResistancePriority(.required, for:.horizontal)
        addArrangedSubview(label)
        addArrangedSubview(control)
    }

    @objc private func toggle() { control.performClick(nil) }
    @available(*, unavailable) public required init?(coder: NSCoder) { fatalError() }
}
